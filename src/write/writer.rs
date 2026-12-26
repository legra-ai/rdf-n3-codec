//! The public writer.

use iri_namespace::PrefixLabel;
use iri_rfc3987::Iri;
use tokio::io::{AsyncWrite, AsyncWriteExt as _};

use super::{
    WriteError,
    level::{Level, Place},
    spelling::Spelling,
    statement::Operands,
};
use crate::{
    item::{Item, Quantifier, StatementOrigin},
    options::{ReadOptions, WriteLimits},
    term::FormulaId,
};

/// Writes an N3 document item by item to an [`AsyncWrite`].
///
/// It takes the items of [`N3Reader`](crate::N3Reader) in the order in which
/// the reader returns them, or items that the caller makes:
///
/// - The contents of a formula come before the statement that uses it, between
///   [`Item::FormulaStart`] and [`Item::FormulaEnd`]. Numbers of formulas
///   increase.
/// - A formula is used once, as a term cannot refer to it a second time.
///   Statements that follow one another may share it as their subject. One that
///   no statement uses becomes a statement of its own, `{ … } .`.
/// - A list is written as `( … )` if its statements have
///   [`StatementOrigin::List`]: `rdf:first` and `rdf:rest` of each node in
///   turn, with a nested list before the member that it is. This promises that
///   its nodes are used like a formula. Other statements with `rdf:first` and
///   `rdf:rest` are written like any other.
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use iri_namespace::PrefixLabel;
/// use iri_rfc3987::Iri;
/// use rdf_n3_codec::{
///     FormulaId, Item, N3Writer, Statement, Term, VariableKind, VariableView, WriteLimits,
/// };
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let limits = WriteLimits {
///     held_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
///     prefixes: 100,
/// };
/// let mut writer = N3Writer::new(Vec::new(), limits);
/// let namespace = Iri::parse_owned("http://example.org/".to_owned()).map_err(|(e, _)| e)?;
/// writer.write_prefix(&PrefixLabel::try_new("ex")?, &namespace).await?;
///
/// let formula = FormulaId::new(1);
/// let x = Term::Variable(VariableView::new(VariableKind::Quick, "x", FormulaId::DOCUMENT));
/// let (knows, ann) = (Iri::parse("http://example.org/knows")?, Iri::parse("http://example.org/ann")?);
/// let (knows, ann) = (Term::Iri((&knows).into()), Term::Iri((&ann).into()));
/// writer
///     .write_item(&Item::FormulaStart { formula, parent: FormulaId::DOCUMENT })
///     .await?;
/// writer
///     .write_item(&Item::Statement(Statement::new(x, knows, ann).in_formula(formula)))
///     .await?;
/// writer.write_item(&Item::FormulaEnd { formula }).await?;
/// writer
///     .write_item(&Item::Statement(Statement::new(ann, knows, Term::Formula(formula))))
///     .await?;
/// assert_eq!(
///     String::from_utf8(writer.finish().await?)?,
///     "@prefix ex: <http://example.org/> .\nex:ann ex:knows { ?x ex:knows ex:ann . } .\n",
/// );
/// # Ok(())
/// # }
/// ```
///
/// Each call returns once the sink has accepted the text that is ready, so a
/// slow sink slows the caller. The text of open formulas, and of formulas and
/// lists that no statement has used yet, waits in memory, up to
/// [`WriteLimits::held_bytes`]. The last statement stays open until the next
/// item or [`Self::finish`]. The writer makes many small writes and flushes
/// only when asked, so put a buffer in front of a sink whose writes are
/// expensive.
///
/// An error, or a call that is dropped before it returns, stops the writer: the
/// output may end in the middle of a statement.
pub struct N3Writer<W> {
    sink: W,
    spelling: Spelling,
    /// The document and the open formulas in it.
    levels: Vec<Level>,
    last_formula: FormulaId,
    operands: Operands,
    scratch: String,
    held: usize,
    held_limit: usize,
    nesting: usize,
    stopped: bool,
}

impl<W: AsyncWrite + Unpin> N3Writer<W> {
    /// How deep formulas may nest by default: as deep as the reader accepts.
    pub const DEFAULT_NESTING_LIMIT: usize = ReadOptions::NESTING;

    /// A writer of one document to `sink`.
    pub fn new(sink: W, limits: WriteLimits) -> Self {
        Self {
            sink,
            spelling: Spelling::new(limits, ReadOptions::QUANTIFIERS),
            levels: vec![Level::new(FormulaId::DOCUMENT)],
            last_formula: FormulaId::DOCUMENT,
            operands: Operands::default(),
            scratch: String::new(),
            held: 0,
            held_limit: limits.held_bytes.get(),
            nesting: Self::DEFAULT_NESTING_LIMIT,
            stopped: false,
        }
    }

    /// How deep formulas may nest. Each level takes heap memory, never stack.
    #[must_use]
    pub const fn with_nesting_limit(mut self, levels: usize) -> Self {
        self.nesting = levels;
        self
    }

    /// How many names of `@forAll` and `@forSome` may be in scope at once.
    #[must_use]
    pub const fn with_quantifier_limit(mut self, names: usize) -> Self {
        self.spelling.quantifiers.limit(names);
        self
    }

    /// Declares a prefix for the IRIs of later items. An empty label is the
    /// empty prefix, and a label that is declared again gets the new namespace.
    ///
    /// # Errors
    ///
    /// [`WriteError::Incomplete`] while a formula is open or waits for its use:
    /// its text has the prefixes of before.
    pub async fn write_prefix<T: AsRef<str>>(
        &mut self,
        label: &PrefixLabel<T>,
        namespace: &Iri<String>,
    ) -> Result<(), WriteError> {
        self.start()?;
        let [document] = &mut *self.levels else {
            return Err(WriteError::Incomplete);
        };
        if !document.pending.is_empty() {
            return Err(WriteError::Incomplete);
        }
        document.finish()?;
        self.scratch.clear();
        self.spelling
            .declare_prefix(label, namespace, &mut self.scratch)?;
        self.scratch.push('\n');
        document.put(Place::Open(0), &self.scratch);
        self.emit().await
    }

    /// Writes one item.
    ///
    /// # Errors
    ///
    /// The sink failed, N3 cannot write the item, or it exceeds a limit.
    pub async fn write_item(&mut self, item: &Item<'_>) -> Result<(), WriteError> {
        self.start()?;
        self.stage(item)?;
        self.emit().await
    }

    /// Flushes the sink. The last statement stays open, and formulas and lists
    /// that wait stay in memory.
    ///
    /// # Errors
    ///
    /// The sink failed.
    pub async fn flush(&mut self) -> Result<(), WriteError> {
        self.start()?;
        self.sink.flush().await.map_err(WriteError::Io)?;
        self.stopped = false;
        Ok(())
    }

    /// Ends the document, flushes the sink and gives it back.
    ///
    /// # Errors
    ///
    /// [`WriteError::Incomplete`] if a formula or list is open; the sink failed.
    pub async fn finish(mut self) -> Result<W, WriteError> {
        self.start()?;
        let [document] = &mut *self.levels else {
            return Err(WriteError::Incomplete);
        };
        document.finish()?;
        self.emit().await?;
        self.sink.flush().await.map_err(WriteError::Io)?;
        Ok(self.sink)
    }

    /// Until [`Self::emit`] is through, the writer counts as stopped.
    const fn start(&mut self) -> Result<(), WriteError> {
        if self.stopped {
            return Err(WriteError::Stopped);
        }
        self.stopped = true;
        Ok(())
    }

    /// Turns the item into text.
    fn stage(&mut self, item: &Item<'_>) -> Result<(), WriteError> {
        match item {
            Item::FormulaStart { formula, parent } => self.open_formula(*formula, *parent),
            Item::FormulaEnd { formula } => self.close_formula(*formula),
            Item::Quantifier(quantifier) => self.quantifier(quantifier),
            Item::Statement(statement) => {
                let level = Self::level(&mut self.levels, statement.formula)?;
                if statement.origin == StatementOrigin::List {
                    level.link(statement, &self.spelling, &mut self.operands)
                } else {
                    level.statement(statement, &self.spelling, &mut self.operands)
                }
            }
        }
    }

    /// The innermost level, which must be that of `formula`.
    fn level(levels: &mut [Level], formula: FormulaId) -> Result<&mut Level, WriteError> {
        levels
            .last_mut()
            .filter(|level| level.formula == formula)
            .ok_or(WriteError::OtherFormula(formula))
    }

    fn open_formula(&mut self, formula: FormulaId, parent: FormulaId) -> Result<(), WriteError> {
        Self::level(&mut self.levels, parent)?;
        if formula <= self.last_formula {
            return Err(WriteError::FormulaOrder(formula));
        }
        if self.levels.len() > self.nesting {
            return Err(WriteError::NestingLimit {
                limit: self.nesting,
            });
        }
        self.last_formula = formula;
        self.levels.push(Level::new(formula));
        Ok(())
    }

    fn close_formula(&mut self, formula: FormulaId) -> Result<(), WriteError> {
        Self::level(&mut self.levels, formula)?.finish()?;
        if formula.is_document() {
            return Err(WriteError::OtherFormula(formula));
        }
        if let Some(mut level) = self.levels.pop() {
            self.held += level.take_added() + "{ }".len();
            self.spelling.quantifiers.close(formula);
            if let Some(parent) = self.levels.last_mut() {
                parent.pending.push(level.into_fragment());
            }
        }
        Ok(())
    }

    fn quantifier(&mut self, quantifier: &Quantifier<'_>) -> Result<(), WriteError> {
        let level = Self::level(&mut self.levels, quantifier.variable.scope())?;
        level.finish()?;
        self.scratch.clear();
        self.spelling
            .declare_variable(quantifier, &mut self.scratch)?;
        level.begin(Place::Open(0));
        level.put(Place::Open(0), &self.scratch);
        level.end(Place::Open(0));
        Ok(())
    }

    /// Hands the text of the document to the sink, and checks the rest.
    async fn emit(&mut self) -> Result<(), WriteError> {
        if let Some(level) = self.levels.last_mut() {
            self.held += level.take_added();
        }
        if let Some(document) = self.levels.first_mut() {
            for piece in document.text.pieces() {
                self.sink
                    .write_all(piece.as_bytes())
                    .await
                    .map_err(WriteError::Io)?;
                self.held -= piece.len();
            }
            document.text.clear();
        }
        if self.held > self.held_limit {
            return Err(WriteError::HeldTextLimit {
                limit: self.held_limit,
            });
        }
        self.stopped = false;
        Ok(())
    }
}
