//! The public writer.

use iri_namespace::{PrefixLabel, PrefixMap};
use iri_rfc3987::Iri;
use tokio::io::{AsyncWrite, AsyncWriteExt as _};

use super::{WriteError, encoder::N3Encoder};
use crate::{
    item::Item,
    options::{Dialect, WriteLimits},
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
///   [`StatementOrigin::List`](crate::StatementOrigin::List): `rdf:first` and
///   `rdf:rest` of each node in turn, with a nested list before the member that
///   it is. This promises that its nodes are used like a formula. Other
///   statements with `rdf:first` and `rdf:rest` are written like any other.
/// - A triple term is written as `<<( … )>>`. N3 has no formula or list in it,
///   so a triple that has one can only be the object of `rdf:reifies` right
///   after the statement of that triple. It becomes `~ :r` there.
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
/// To collect a document in memory, use [`N3Encoder`], which needs no `async`.
///
/// An error, or a call that is dropped before it returns, stops the writer: the
/// output may end in the middle of a statement.
pub struct N3Writer<W> {
    sink: W,
    encoder: N3Encoder,
    /// Whether the sink failed, or a call was dropped.
    stopped: bool,
}

impl<W: AsyncWrite + Unpin> N3Writer<W> {
    /// How deep formulas may nest by default: as deep as the reader accepts.
    pub const DEFAULT_NESTING_LIMIT: usize = N3Encoder::DEFAULT_NESTING_LIMIT;

    /// A writer of one document to `sink`.
    pub fn new(sink: W, limits: WriteLimits) -> Self {
        Self::with_encoder(sink, N3Encoder::new(limits))
    }

    /// Writes the text of `encoder` to `sink`.
    pub const fn with_encoder(sink: W, encoder: N3Encoder) -> Self {
        Self {
            sink,
            encoder,
            stopped: false,
        }
    }

    /// Which syntax the document may have. An item that needs other syntax is
    /// [`WriteError::Unsupported`]. By default RDF 1.2 and quantifiers are
    /// written.
    #[must_use]
    pub fn with_dialect(mut self, dialect: Dialect) -> Self {
        self.encoder = self.encoder.with_dialect(dialect);
        self
    }

    /// How deep formulas may nest. Each level takes heap memory, never stack.
    #[must_use]
    pub fn with_nesting_limit(mut self, levels: usize) -> Self {
        self.encoder = self.encoder.with_nesting_limit(levels);
        self
    }

    /// How many names of `@forAll` and `@forSome` may be in scope at once.
    #[must_use]
    pub fn with_quantifier_limit(mut self, names: usize) -> Self {
        self.encoder = self.encoder.with_quantifier_limit(names);
        self
    }

    /// Uses `prefixes` without declaring them, for a sink that has the
    /// declarations already: see [`N3Encoder::with_declared_prefixes`].
    #[must_use]
    pub fn with_declared_prefixes(mut self, prefixes: &PrefixMap) -> Self {
        self.encoder = self.encoder.with_declared_prefixes(prefixes);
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
        self.encoder.stage_prefix(label, namespace)?;
        self.emit().await
    }

    /// Writes one item.
    ///
    /// # Errors
    ///
    /// The sink failed, N3 cannot write the item, or it exceeds a limit.
    pub async fn write_item(&mut self, item: &Item<'_>) -> Result<(), WriteError> {
        self.start()?;
        self.encoder.stage_item(item)?;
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
        self.encoder.stage_end()?;
        self.emit().await?;
        self.sink.flush().await.map_err(WriteError::Io)?;
        Ok(self.sink)
    }

    /// Until [`Self::emit`] is through, the writer counts as stopped.
    #[inline(always)]
    const fn start(&mut self) -> Result<(), WriteError> {
        if self.stopped {
            return Err(WriteError::Stopped);
        }
        self.stopped = true;
        Ok(())
    }

    /// Hands the text that is ready to the sink.
    #[inline(always)]
    async fn emit(&mut self) -> Result<(), WriteError> {
        for piece in self.encoder.ready() {
            self.sink.write_all(piece).await.map_err(WriteError::Io)?;
        }
        self.encoder.clear_ready();
        self.stopped = false;
        Ok(())
    }
}
