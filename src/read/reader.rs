//! The public reader.

use std::num::NonZeroUsize;

use iri_namespace::PrefixMap;
use iri_rfc3987::Iri;
use memory_budget::reader::{MemoryBudget, MemoryBudgetError};
use rdf_structural_model::DocumentPosition;
use tokio::io::{AsyncRead, AsyncReadExt as _};

use super::{
    comments::{Comment, Comments},
    parser::{Emit, Parser, Progress},
    window::Window,
};
use crate::{
    ReadError,
    item::Item,
    options::{Dialect, ImpliedBy, ReadLimits, ReadOptions},
};

/// How far reading has come.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    /// Nothing is read.
    Ready,
    Reading,
    /// The document is complete.
    Complete,
    /// Reading failed.
    Failed,
}

/// Reads an N3 document item by item from an [`AsyncRead`].
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use rdf_n3_codec::{Item, N3Reader, ReadLimits};
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let document = "@prefix : <http://example.org/> . { ?x :parent ?y } => { ?y :child ?x } .";
/// let limits = ReadLimits {
///     token_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
///     prefixes: 1_000,
/// };
/// let mut reader = N3Reader::new(document.as_bytes(), limits);
/// let mut statements = Vec::new();
/// while let Some(item) = reader.lend_item().await? {
///     if let Item::Statement(statement) = item {
///         statements.push((statement.formula.get(), statement.predicate.to_string()));
///     }
/// }
/// assert_eq!(statements, [
///     (1, "<http://example.org/parent>".to_owned()),
///     (2, "<http://example.org/child>".to_owned()),
///     (0, "<http://www.w3.org/2000/10/swap/log#implies>".to_owned()),
/// ]);
/// # Ok(())
/// # }
/// ```
pub struct N3Reader<R> {
    input: R,
    window: Window,
    parser: Parser,
    phase: Phase,
    error_position: Option<DocumentPosition>,
}

impl<R: AsyncRead + Unpin> N3Reader<R> {
    /// The default size of the input buffer. It grows only to hold a token
    /// that does not fit.
    pub const DEFAULT_MEMORY_BUDGET: MemoryBudget = MemoryBudget::new(Window::DEFAULT_BYTES);
    /// The least input buffer.
    pub const MINIMUM_MEMORY_BUDGET: MemoryBudget = MemoryBudget::new(Window::MINIMUM_BYTES);
    /// How deep formulas, lists and property lists may nest by default.
    pub const DEFAULT_NESTING_LIMIT: usize = ReadOptions::NESTING;
    /// How many names of `@forAll` and `@forSome` may be in scope by default.
    pub const DEFAULT_QUANTIFIER_LIMIT: usize = ReadOptions::QUANTIFIERS;

    /// A reader of the document that `input` delivers.
    pub fn new(input: R, limits: ReadLimits) -> Self {
        Self {
            input,
            window: Window::new(limits.token_bytes.get()),
            parser: Parser::new(ReadOptions::new(limits)),
            phase: Phase::Ready,
            error_position: None,
        }
    }

    /// Resolves relative IRIs against `base` until the document sets its own.
    #[must_use]
    pub fn with_base(mut self, base: Iri<String>) -> Self {
        self.parser.names_mut().set_base(base);
        self
    }

    /// Accepts or refuses the syntax that the current grammar dropped.
    #[must_use]
    pub const fn with_dialect(mut self, dialect: Dialect) -> Self {
        self.parser.options_mut().dialect = dialect;
        self
    }

    /// Chooses what `<=` states.
    #[must_use]
    pub const fn with_implied_by(mut self, implied_by: ImpliedBy) -> Self {
        self.parser.options_mut().implied_by = implied_by;
        self
    }

    /// Whether `:x` without a declared empty prefix is the IRI made of the
    /// base given to [`Self::with_base`], `#` and `x`. On by default: the test
    /// suite, cwm and RDFLib expect it. Without it, and without a base, the
    /// name is an error, as for any other prefix.
    #[must_use]
    pub const fn with_implied_default_prefix(mut self, implied: bool) -> Self {
        self.parser.options_mut().implied_default_prefix = implied;
        self
    }

    /// How deep formulas, lists and property lists may nest. Each level takes
    /// heap memory, never stack.
    #[must_use]
    pub const fn with_nesting_limit(mut self, levels: usize) -> Self {
        self.parser.options_mut().nesting = levels;
        self
    }

    /// How many names of `@forAll` and `@forSome` may be in scope at once.
    #[must_use]
    pub const fn with_quantifier_limit(mut self, names: usize) -> Self {
        self.parser.options_mut().quantifiers = names;
        self
    }

    /// Keeps track of where items are written, for [`Self::item_position`].
    /// That takes 32 bytes for each open formula, list and property list. Set
    /// it before the first pull; later it has no effect.
    #[must_use]
    pub const fn with_item_positions(mut self) -> Self {
        self.parser.options_mut().positions = true;
        self
    }

    /// Keeps the comments, for [`Self::take_comments`]. Those that are not
    /// taken may hold `limit` bytes, each its text and the size of a
    /// [`Comment`]; more is [`ReadError::CommentLimit`]. Set it before the
    /// first pull.
    #[must_use]
    pub fn with_comments(mut self, limit: NonZeroUsize) -> Self {
        self.window.keep_comments(Comments::new(limit));
        self
    }

    /// The size of the input buffer. Set it before the first pull; later it
    /// has no effect.
    ///
    /// # Errors
    ///
    /// The budget is below [`Self::MINIMUM_MEMORY_BUDGET`].
    pub fn with_memory_budget(mut self, budget: MemoryBudget) -> Result<Self, MemoryBudgetError> {
        let budget = budget.at_least(Self::MINIMUM_MEMORY_BUDGET)?;
        if self.phase == Phase::Ready {
            self.window.resize(budget.bytes());
        }
        Ok(self)
    }

    /// The next item, or `None` at the end of the document. The item borrows
    /// from the reader until the next pull.
    ///
    /// Dropping the future loses nothing: the next pull goes on from there.
    ///
    /// # Errors
    ///
    /// The input failed, the document is not valid, or it exceeds a limit.
    /// [`Self::error_position`] says where. Every later pull then fails with
    /// [`ReadError::Stopped`].
    pub async fn lend_item(&mut self) -> Result<Option<Item<'_>>, ReadError> {
        match self.advance().await {
            Ok(Some(emit)) => Ok(self.parser.lend(emit)),
            Ok(None) => Ok(None),
            Err(error) => {
                if self.phase != Phase::Failed {
                    self.phase = Phase::Failed;
                    self.error_position = Some(self.window.position());
                }
                Err(error)
            }
        }
    }

    async fn advance(&mut self) -> Result<Option<Emit>, ReadError> {
        match self.phase {
            Phase::Complete => return Ok(None),
            Phase::Failed => return Err(ReadError::Stopped),
            Phase::Ready => {
                self.parser.begin()?;
                self.phase = Phase::Reading;
            }
            Phase::Reading => {}
        }
        loop {
            match self.parser.run(&mut self.window)? {
                Progress::Item(emit) => return Ok(Some(emit)),
                Progress::Input => {
                    let count = self
                        .input
                        .read(self.window.room())
                        .await
                        .map_err(ReadError::Io)?;
                    self.window.filled(count);
                }
                Progress::End => {
                    self.phase = Phase::Complete;
                    return Ok(None);
                }
            }
        }
    }

    /// The prefixes that the document has declared so far, and the base in
    /// force. N3 prefixes hold for the rest of the document, also when a
    /// formula declares them.
    #[must_use]
    pub const fn prefixes(&self) -> &PrefixMap {
        self.parser.names().prefixes()
    }

    /// Takes the comments that were read since the last call, in the order of
    /// the document. There are none without [`Self::with_comments`].
    ///
    /// After each item these are all comments up to the token that completed
    /// it. A comment behind the period of a statement comes with the next
    /// item, or after the last one; [`Comment::is_beside`] tells it apart.
    ///
    /// ```
    /// use std::num::NonZeroUsize;
    ///
    /// use rdf_n3_codec::{N3Reader, ReadLimits};
    ///
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let document = "# Parents\n{ ?x <urn:parent> ?y } => { ?y <urn:child> ?x } . # a rule";
    /// let limit = NonZeroUsize::new(1 << 16).ok_or("zero")?;
    /// let limits = ReadLimits { token_bytes: limit, prefixes: 1_000 };
    /// let mut reader = N3Reader::new(document.as_bytes(), limits).with_comments(limit);
    /// let mut comments = Vec::new();
    /// while reader.lend_item().await?.is_some() {
    ///     comments.append(&mut reader.take_comments());
    /// }
    /// comments.append(&mut reader.take_comments());
    /// assert_eq!(comments[0].text(), " Parents");
    /// assert!(!comments[0].is_beside() && comments[1].is_beside());
    /// # Ok(())
    /// # }
    /// ```
    pub fn take_comments(&mut self) -> Vec<Comment> {
        self.window
            .comments_mut()
            .map(Comments::take)
            .unwrap_or_default()
    }

    /// Where the item is written that [`Self::lend_item`] returned last, if
    /// [`Self::with_item_positions`] asked for it:
    ///
    /// - a statement: the start of its verb, which `;` and `,` may put on a
    ///   later or an earlier line than the subject or the object;
    /// - a statement that a list implies: the `(` of the list;
    /// - a statement that a path implies: the `!` or `^`;
    /// - the start and the end of a formula: its `{` and its `}`;
    /// - a quantified name: the name.
    ///
    /// `None` before the first item, after the last, and after an error, for
    /// which there is [`Self::error_position`].
    #[must_use]
    pub fn item_position(&self) -> Option<DocumentPosition> {
        match self.phase {
            Phase::Reading => self.parser.item_position(),
            Phase::Ready | Phase::Complete | Phase::Failed => None,
        }
    }

    /// Where reading failed: the start of the token that could not be read, or
    /// the place in a comment.
    #[must_use]
    pub const fn error_position(&self) -> Option<DocumentPosition> {
        self.error_position
    }

    /// Gives the input back. Bytes that the reader has buffered are lost.
    pub fn into_input(self) -> R {
        self.input
    }
}
