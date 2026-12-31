//! The public reader.

use std::num::NonZeroUsize;

use iri_namespace::PrefixMap;
use iri_rfc3987::Iri;
use memory_budget::reader::{MemoryBudget, MemoryBudgetError};
use rdf_structural_model::DocumentPosition;
use tokio::io::AsyncRead;

use super::{
    comments::{Comment, Comments},
    names::Names,
    parser::Parser,
    source::{Phase, Source},
};
use crate::{
    ReadError,
    item::Item,
    options::{Dialect, ImpliedBy, ReadLimits, ReadOptions},
    ordinal::StatementOrdinal,
};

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
    source: Source<R>,
}

impl<R: AsyncRead + Unpin> N3Reader<R> {
    /// The default size of the input buffer. It grows only to hold a token
    /// that does not fit.
    pub const DEFAULT_MEMORY_BUDGET: MemoryBudget = Source::<R>::DEFAULT_MEMORY_BUDGET;
    /// The least input buffer.
    pub const MINIMUM_MEMORY_BUDGET: MemoryBudget = Source::<R>::MINIMUM_MEMORY_BUDGET;
    /// How deep formulas, lists and property lists may nest by default.
    pub const DEFAULT_NESTING_LIMIT: usize = ReadOptions::NESTING;
    /// How many names of `@forAll` and `@forSome` may be in scope by default.
    pub const DEFAULT_QUANTIFIER_LIMIT: usize = ReadOptions::QUANTIFIERS;

    /// How many bytes the prefixes and their namespaces may have together by
    /// default: 4 MiB.
    pub const DEFAULT_NAMESPACE_LIMIT: usize = Names::NAMESPACE_BYTES;

    /// A reader of the document that `input` delivers.
    pub fn new(input: R, limits: ReadLimits) -> Self {
        Self {
            source: Source::new(input, limits),
        }
    }

    /// Resolves relative IRIs against `base` until the document sets its own.
    /// Call it before the first pull.
    #[must_use]
    pub fn with_base(mut self, base: Iri<String>) -> Self {
        self.source.parser.names_mut().set_base(base);
        self
    }

    /// Accepts or refuses the syntax that the current grammar dropped.
    #[must_use]
    pub const fn with_dialect(mut self, dialect: Dialect) -> Self {
        self.source.parser.options_mut().dialect = dialect;
        self
    }

    /// Chooses what `<=` states.
    #[must_use]
    pub const fn with_implied_by(mut self, implied_by: ImpliedBy) -> Self {
        self.source.parser.options_mut().implied_by = implied_by;
        self
    }

    /// Whether `:x` without a declared empty prefix is `<#x>` at the same
    /// place. It follows the base: the one given to [`Self::with_base`], and
    /// from each `@base` or `BASE` on, that one, also if a formula declares
    /// it. The same holds for names without a colon after `@keywords`.
    ///
    /// On by default: the test suite, cwm and RDFLib expect it. Where no base
    /// is in force, or without this, the name is an error, as for any other
    /// prefix.
    #[must_use]
    pub const fn with_implied_default_prefix(mut self, implied: bool) -> Self {
        self.source.parser.options_mut().implied_default_prefix = implied;
        self
    }

    /// How many bytes the prefixes in force and their namespaces may have
    /// together. More is [`ReadError::NamespaceLimit`]. A namespace counts as
    /// it is resolved, and a prefix that is declared again counts once.
    /// Without this the limit is [`Self::DEFAULT_NAMESPACE_LIMIT`].
    #[must_use]
    pub const fn with_namespace_limit(mut self, bytes: usize) -> Self {
        self.source.parser.names_mut().limit_namespaces(bytes);
        self
    }

    /// How long an IRI may be that a prefix or the base makes longer than it
    /// is written. More is [`ReadError::TokenLimit`] with this limit. An IRI
    /// that is written in full may always have [`ReadLimits::token_bytes`],
    /// and without this so may any other. A higher value than that has no
    /// effect. With a longer base than this, every relative reference is
    /// [`ReadError::BaseLimit`], however short its IRI, and also one that is
    /// not valid.
    #[must_use]
    pub const fn with_resolved_iri_limit(mut self, bytes: usize) -> Self {
        self.source.parser.names_mut().limit_resolved(bytes);
        self
    }

    /// How deep formulas, lists and property lists may nest. Each level takes
    /// heap memory, never stack.
    #[must_use]
    pub const fn with_nesting_limit(mut self, levels: usize) -> Self {
        self.source.parser.options_mut().nesting = levels;
        self
    }

    /// How many names of `@forAll` and `@forSome` may be in scope at once.
    #[must_use]
    pub const fn with_quantifier_limit(mut self, names: usize) -> Self {
        self.source.parser.options_mut().quantifiers = names;
        self
    }

    /// How many bytes the text of the terms that open structures hold may take
    /// together. More is [`ReadError::HeldTextLimit`].
    ///
    /// These are the subject and the verb of each statement that is still
    /// open, in each other, and triple terms; names of `@forAll` and
    /// `@forSome` may take as much again. The size of the document does not
    /// matter, only how much of it is open at once. Without this the limit is
    /// 32 times [`ReadLimits::token_bytes`], and at least 4 MiB. Set it before
    /// the first pull; later it has no effect.
    #[must_use]
    pub const fn with_held_text_limit(mut self, bytes: NonZeroUsize) -> Self {
        self.source.parser.options_mut().held = Some(bytes);
        self
    }

    /// Keeps track of where items are written, for [`Self::item_position`].
    /// That takes 32 bytes for each open formula, list and property list. Set
    /// it before the first pull; later it has no effect.
    #[must_use]
    pub const fn with_item_positions(mut self) -> Self {
        self.source.parser.options_mut().positions = true;
        self
    }

    /// Keeps the comments, for [`Self::take_comments`]. Those that are not
    /// taken may hold `limit` bytes, each its text and the size of a
    /// [`Comment`]; more is [`ReadError::CommentLimit`]. Set it before the
    /// first pull.
    #[must_use]
    pub fn with_comments(mut self, limit: NonZeroUsize) -> Self {
        self.source.window.keep_comments(Comments::new(limit));
        self
    }

    /// The size of the input buffer. Set it before the first pull; later it
    /// has no effect.
    ///
    /// # Errors
    ///
    /// The budget is below [`Self::MINIMUM_MEMORY_BUDGET`].
    pub fn with_memory_budget(mut self, budget: MemoryBudget) -> Result<Self, MemoryBudgetError> {
        self.source.set_memory_budget(budget)?;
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
        match self.source.pull(Parser::run).await {
            Ok(Some(emit)) => Ok(self.source.parser.lend(emit)),
            Ok(None) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The prefixes that the document has declared so far, and the base in
    /// force. N3 prefixes hold for the rest of the document, also when a
    /// formula declares them.
    #[must_use]
    pub const fn prefixes(&self) -> &PrefixMap {
        self.source.parser.names().prefixes()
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
        self.source
            .window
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
        match self.source.phase {
            Phase::Reading => self.source.parser.item_position(),
            Phase::Ready | Phase::Complete | Phase::Failed => None,
        }
    }

    /// Which statement of the document the item is written in that
    /// [`Self::lend_item`] returned last. When it changes, the statement before
    /// has ended.
    ///
    /// `None` for a name that `@forAll` or `@forSome` declares for the whole
    /// document, before the first item, after the last, and after an error.
    ///
    /// ```
    /// use std::num::NonZeroUsize;
    ///
    /// use rdf_n3_codec::{N3Reader, ReadLimits, StatementOrdinal};
    ///
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let document = "<urn:a> <urn:p> [ <urn:q> 1 ] , 2 . <urn:b> <urn:p> 3 .";
    /// let limits = ReadLimits {
    ///     token_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
    ///     prefixes: 1_000,
    /// };
    /// let mut reader = N3Reader::new(document.as_bytes(), limits);
    /// let mut ordinals = Vec::new();
    /// while reader.lend_item().await?.is_some() {
    ///     ordinals.extend(reader.statement_ordinal().map(StatementOrdinal::get));
    /// }
    /// assert_eq!(ordinals, [0, 0, 0, 1]);
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub const fn statement_ordinal(&self) -> Option<StatementOrdinal> {
        match self.source.phase {
            Phase::Reading => self.source.parser.statement_ordinal(),
            Phase::Ready | Phase::Complete | Phase::Failed => None,
        }
    }

    /// Where reading failed: the start of the token that could not be read, or
    /// the place in a comment.
    #[must_use]
    pub const fn error_position(&self) -> Option<DocumentPosition> {
        self.source.error_position
    }

    /// Gives the input back. Bytes that the reader has buffered are lost.
    pub fn into_input(self) -> R {
        self.source.input
    }
}
