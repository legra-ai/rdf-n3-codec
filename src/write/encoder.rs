//! The encoder: items become text in the caller's memory.

use iri_namespace::{PrefixLabel, PrefixMap};
use iri_rfc3987::Iri;

use super::{
    WriteError,
    level::{Level, Place},
    spelling::Spelling,
    statement::Operands,
};
use crate::{
    item::{Item, Quantifier},
    options::{Dialect, ReadOptions, WriteLimits},
    term::FormulaId,
};

/// Encodes N3 items as text, appended to the caller's buffer.
///
/// This is the encoder inside [`N3Writer`](crate::N3Writer), without a sink:
/// use it where a document is collected in memory. It takes the same items in
/// the same order, and appends the same text.
///
/// The last statement stays open, because the next one may go on with its
/// subject and predicate. [`Self::finish`] ends it, and the encoder can then
/// start another piece of text.
///
/// # A document in pieces
///
/// Several encoders, for example one for each task, can write one document. The
/// first piece declares the prefixes, and [`Self::with_declared_prefixes`]
/// tells the other encoders about them. A finished piece is complete, so the
/// pieces make a valid document one after another, in any order behind the
/// first. Statements share their subject and predicate within a piece.
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use iri_namespace::{PrefixLabel, PrefixMap};
/// use iri_rfc3987::Iri;
/// use rdf_n3_codec::{IriView, Item, N3Encoder, Statement, Term, WriteError, WriteLimits};
///
/// const LIMITS: WriteLimits = WriteLimits {
///     held_bytes: NonZeroUsize::new(1 << 20).unwrap(),
///     prefixes: 100,
/// };
///
/// /// What each task does with its part of the data.
/// fn piece(prefixes: &PrefixMap, subject: &str) -> Result<Vec<u8>, WriteError> {
///     let iri = |text| Term::Iri(IriView::new_unchecked(text));
///     let mut encoder = N3Encoder::new(LIMITS).with_declared_prefixes(prefixes);
///     let mut text = Vec::new();
///     for object in ["http://example.org/x", "http://example.org/y"] {
///         let statement = Statement::new(iri(subject), iri("http://example.org/p"), iri(object));
///         encoder.encode_item(&Item::Statement(statement), &mut text)?;
///     }
///     encoder.finish(&mut text)?;
///     Ok(text)
/// }
///
/// let label = PrefixLabel::try_new("ex".to_owned())?;
/// let namespace = Iri::<String>::known("http://example.org/");
///
/// // The header, once.
/// let mut document = Vec::new();
/// N3Encoder::new(LIMITS).encode_prefix(&label, &namespace, &mut document)?;
///
/// let mut prefixes = PrefixMap::default();
/// prefixes.declare(label, namespace)?;
/// let pieces = std::thread::scope(|scope| {
///     ["http://example.org/a", "http://example.org/b"]
///         .map(|subject| scope.spawn(|| piece(&prefixes, subject)))
///         .map(|task| task.join().expect("the task does not panic"))
/// });
/// for piece in pieces {
///     document.extend(piece?);
/// }
/// assert_eq!(
///     String::from_utf8(document)?,
///     "@prefix ex: <http://example.org/> .\n\
///      ex:a ex:p ex:x , ex:y .\n\
///      ex:b ex:p ex:x , ex:y .\n",
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Blank node labels and `?x` mean the same in all pieces, as in one document.
/// Names of `@forAll` and `@forSome` are known only to the encoder that
/// declared them.
///
/// An error leaves the caller's buffer as it was before the call, and stops the
/// encoder.
#[derive(Debug)]
pub struct N3Encoder {
    spelling: Spelling,
    /// The document. Its text is what is ready, and empty between two calls.
    document: Level,
    /// The open formulas in it.
    // bounded: `nesting`.
    formulas: Vec<Level>,
    last_formula: FormulaId,
    operands: Operands,
    /// How much of the text of `document` was the caller's before the call.
    lent: usize,
    /// Bytes of text that wait for their place.
    held: usize,
    held_limit: usize,
    nesting: usize,
    stopped: bool,
}

impl N3Encoder {
    /// How deep formulas may nest by default: as deep as the reader accepts.
    pub const DEFAULT_NESTING_LIMIT: usize = ReadOptions::NESTING;

    /// An encoder of one document.
    #[must_use]
    pub fn new(limits: WriteLimits) -> Self {
        Self {
            spelling: Spelling::new(limits, ReadOptions::QUANTIFIERS),
            document: Level::new(FormulaId::DOCUMENT),
            formulas: Vec::new(),
            last_formula: FormulaId::DOCUMENT,
            operands: Operands::default(),
            lent: 0,
            held: 0,
            held_limit: limits.held_bytes.get(),
            nesting: Self::DEFAULT_NESTING_LIMIT,
            stopped: false,
        }
    }

    /// Which syntax the text may have. An item that needs other syntax is
    /// [`WriteError::Unsupported`]. By default RDF 1.2 and quantifiers are
    /// written.
    #[must_use]
    pub const fn with_dialect(mut self, dialect: Dialect) -> Self {
        self.spelling.set_dialect(dialect);
        self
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

    /// Uses `prefixes` without declaring them: an earlier piece of the document
    /// does.
    ///
    /// The caller vouches for that. A prefix that the document does not declare
    /// with the same namespace makes a wrong document.
    ///
    /// Those beyond [`WriteLimits::prefixes`], or with a label that N3 does not
    /// accept, are left out, and their IRIs written in full.
    #[must_use]
    pub fn with_declared_prefixes(mut self, prefixes: &PrefixMap) -> Self {
        self.spelling.know_prefixes(prefixes);
        self
    }

    /// Appends the declaration of a prefix for the IRIs of later items. An
    /// empty label is the empty prefix, and a label that is declared again gets
    /// the new namespace.
    ///
    /// # Errors
    ///
    /// [`WriteError::Incomplete`] while a formula is open or waits for its use:
    /// its text has the prefixes of before.
    pub fn encode_prefix<T: AsRef<str>>(
        &mut self,
        label: &PrefixLabel<T>,
        namespace: &Iri<String>,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        self.append(text, |encoder| encoder.stage_prefix(label, namespace))
    }

    /// Appends the text of `item` that is ready. That of open formulas, and of
    /// formulas and lists that no statement has used yet, waits in the encoder,
    /// up to [`WriteLimits::held_bytes`].
    ///
    /// # Errors
    ///
    /// N3 cannot write the item, or it exceeds a limit.
    pub fn encode_item(&mut self, item: &Item<'_>, text: &mut Vec<u8>) -> Result<(), WriteError> {
        self.append(text, |encoder| encoder.stage_item(item))
    }

    /// Ends the last statement, so that the text is complete. The encoder can
    /// then start another piece, with the same prefixes.
    ///
    /// # Errors
    ///
    /// [`WriteError::Incomplete`] if a formula or list is open.
    pub fn finish(&mut self, text: &mut Vec<u8>) -> Result<(), WriteError> {
        self.append(text, Self::stage_end)
    }

    /// Has `stage` put its text right behind `text`.
    #[inline(always)]
    fn append(
        &mut self,
        text: &mut Vec<u8>,
        stage: impl FnOnce(&mut Self) -> Result<(), WriteError>,
    ) -> Result<(), WriteError> {
        self.lent = text.len();
        self.document.text.borrow_front(text);
        let staged = stage(self);
        self.document.text.return_front(text);
        if staged.is_err() {
            text.truncate(self.lent);
        }
        staged
    }

    /// The text of the document that no sink has yet, in pieces.
    #[inline(always)]
    pub(super) fn ready(&self) -> impl Iterator<Item = &[u8]> {
        self.document.text.pieces()
    }

    /// Forgets the text that [`Self::ready`] gave.
    #[inline(always)]
    pub(super) fn clear_ready(&mut self) {
        self.document.text.clear();
    }

    pub(super) fn stage_prefix<T: AsRef<str>>(
        &mut self,
        label: &PrefixLabel<T>,
        namespace: &Iri<String>,
    ) -> Result<(), WriteError> {
        self.start()?;
        if !self.formulas.is_empty() || !self.document.pending.is_empty() {
            return Err(WriteError::Incomplete);
        }
        self.document.finish()?;
        let spelling = &mut self.spelling;
        self.document
            .fill(|text| spelling.declare_prefix(label, namespace, text))?;
        self.settle()
    }

    /// Turns the item into text.
    pub(super) fn stage_item(&mut self, item: &Item<'_>) -> Result<(), WriteError> {
        self.start()?;
        match item {
            Item::Statement(statement) => {
                let level = Self::level(&mut self.document, &mut self.formulas, statement.formula)?;
                match level.plain(statement) {
                    Some(plain) => level.write_plain(&plain, &mut self.spelling),
                    None => level.place(statement, &mut self.spelling, &mut self.operands),
                }?;
            }
            Item::FormulaStart { formula, parent } => self.open_formula(*formula, *parent)?,
            Item::FormulaEnd { formula } => self.close_formula(*formula)?,
            Item::Quantifier(quantifier) => self.quantifier(quantifier)?,
        }
        self.settle()
    }

    /// Ends the document.
    pub(super) fn stage_end(&mut self) -> Result<(), WriteError> {
        self.start()?;
        if !self.formulas.is_empty() {
            return Err(WriteError::Incomplete);
        }
        self.document.finish()?;
        self.settle()
    }

    /// Until [`Self::settle`] is through, the encoder counts as stopped.
    #[inline(always)]
    const fn start(&mut self) -> Result<(), WriteError> {
        if self.stopped {
            return Err(WriteError::Stopped);
        }
        self.stopped = true;
        Ok(())
    }

    /// Checks how much text waits.
    #[inline(always)]
    fn settle(&mut self) -> Result<(), WriteError> {
        let innermost = self.formulas.last_mut().unwrap_or(&mut self.document);
        self.held += innermost.take_added();
        // The text of the document is ready, and waits no longer.
        self.held -= self.document.text.len() - self.lent;
        if self.held > self.held_limit {
            return Err(WriteError::HeldTextLimit {
                limit: self.held_limit,
            });
        }
        self.stopped = false;
        Ok(())
    }

    /// The innermost level, which must be that of `formula`.
    #[inline(always)]
    fn level<'a>(
        document: &'a mut Level,
        formulas: &'a mut [Level],
        formula: FormulaId,
    ) -> Result<&'a mut Level, WriteError> {
        let level = formulas.last_mut().unwrap_or(document);
        if level.formula == formula {
            Ok(level)
        } else {
            Err(WriteError::OtherFormula(formula))
        }
    }

    fn open_formula(&mut self, formula: FormulaId, parent: FormulaId) -> Result<(), WriteError> {
        Self::level(&mut self.document, &mut self.formulas, parent)?;
        if formula <= self.last_formula {
            return Err(WriteError::FormulaOrder(formula));
        }
        if self.formulas.len() >= self.nesting {
            return Err(WriteError::NestingLimit {
                limit: self.nesting,
            });
        }
        self.last_formula = formula;
        self.formulas.push(Level::new(formula));
        Ok(())
    }

    fn close_formula(&mut self, formula: FormulaId) -> Result<(), WriteError> {
        Self::level(&mut self.document, &mut self.formulas, formula)?.finish()?;
        let Some(mut level) = self.formulas.pop() else {
            return Err(WriteError::OtherFormula(formula));
        };
        self.held += level.take_added() + "{ }".len();
        self.spelling.quantifiers.close(formula);
        let parent = self.formulas.last_mut().unwrap_or(&mut self.document);
        parent.pending.push(level.into_fragment());
        Ok(())
    }

    fn quantifier(&mut self, quantifier: &Quantifier<'_>) -> Result<(), WriteError> {
        let scope = quantifier.variable.scope();
        let level = Self::level(&mut self.document, &mut self.formulas, scope)?;
        level.finish()?;
        level.begin(Place::Open(0));
        level.fill(|text| self.spelling.declare_variable(quantifier, text))?;
        level.end(Place::Open(0));
        Ok(())
    }
}
