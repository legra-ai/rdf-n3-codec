//! The public reader of tokens.

use std::num::NonZeroUsize;

use iri_namespace::PrefixMap;
use iri_rfc3987::Iri;
use memory_budget::reader::{MemoryBudget, MemoryBudgetError};
use rdf_structural_model::DocumentPosition;
use tokio::io::AsyncRead;

use super::{
    names::Names,
    parser::{Parser, Trail},
    source::Source,
};
use crate::{
    ReadError,
    options::{Dialect, ReadLimits, ReadOptions, RelativeIris},
    token::Token,
};

/// Reads an N3 document token by token from an [`AsyncRead`], for programs
/// that keep how it is written, such as formatters.
///
/// Comments are tokens too. The texts of the tokens, and the white space
/// between them, are the document. A byte order mark at its start is left out,
/// as is a form feed that ends a comment.
///
/// The grammar is that of [`N3Reader`](crate::N3Reader): both accept the same
/// documents, and refuse the others with the same error at the same place.
/// Only the token limit goes further here, because this reader holds what that
/// one passes over. It also counts for
///
/// - a comment;
/// - the white space after a comment, up to the end of the first empty line;
/// - the white space and comments after a `[`, up to the next token, which
///   shows whether that is `id`;
/// - the white space and comments after the label in a prefix declaration, up
///   to the IRI, which shows what the prefix stands for.
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use rdf_n3_codec::{Keyword, N3TokenReader, ReadLimits, StatementPart, TokenKind, TokenRole};
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let document = "# Children\n{ ?x <urn:parent> ?y } => { ?y <urn:child> ?x } .";
/// let limits = ReadLimits {
///     token_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
///     prefixes: 1_000,
/// };
/// let mut reader = N3TokenReader::new(document.as_bytes(), limits);
/// let mut outer = Vec::new();
/// while let Some(token) = reader.lend_token().await? {
///     if token.kind() == TokenKind::Keyword(Keyword::Implies) {
///         assert_eq!(token.role(), TokenRole::Verb);
///     }
///     if token.depth() == 0 {
///         outer.push((token.text().to_owned(), token.statement()));
///     }
/// }
/// let expected = [
///     ("# Children", StatementPart::Between),
///     ("{", StatementPart::First),
///     ("}", StatementPart::Within),
///     ("=>", StatementPart::Within),
///     ("{", StatementPart::Within),
///     ("}", StatementPart::Within),
///     (".", StatementPart::Last),
/// ];
/// assert_eq!(outer, expected.map(|(text, part)| (text.to_owned(), part)));
/// # Ok(())
/// # }
/// ```
pub struct N3TokenReader<R> {
    source: Source<R>,
    trail: Trail,
    /// The place of the token lent last. Lines are counted on from here.
    place: DocumentPosition,
}

impl<R: AsyncRead + Unpin> N3TokenReader<R> {
    /// The default size of the input buffer. It grows only to hold what does
    /// not fit.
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
            trail: Trail::default(),
            place: DocumentPosition::START,
        }
    }

    /// The same as [`N3Reader::with_base`](crate::N3Reader::with_base). See
    /// [`Self::with_relative_iris`] for documents whose base is not known.
    #[must_use]
    pub fn with_base(mut self, base: Iri<String>) -> Self {
        self.source.parser.names_mut().set_base(base);
        self
    }

    /// What to do with relative IRIs where no base is in force. The default is
    /// to refuse them, as [`N3Reader`](crate::N3Reader) does.
    ///
    /// ```
    /// use std::num::NonZeroUsize;
    ///
    /// use rdf_n3_codec::{N3TokenReader, Namespace, ReadLimits, RelativeIris};
    ///
    /// # #[tokio::main(flavor = "current_thread")]
    /// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let document = "@prefix : <#> . :a <b> <../c> .";
    /// let limits = ReadLimits {
    ///     token_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
    ///     prefixes: 1_000,
    /// };
    /// let mut reader = N3TokenReader::new(document.as_bytes(), limits)
    ///     .with_relative_iris(RelativeIris::Kept);
    /// let mut names = 0;
    /// while let Some(token) = reader.lend_token().await? {
    ///     if let Some(namespace) = token.namespace() {
    ///         assert!(matches!(namespace, Namespace::Relative(_)));
    ///         assert_eq!(namespace.as_str(), "#");
    ///         names += 1;
    ///     }
    /// }
    /// assert_eq!(names, 2);
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn with_relative_iris(mut self, relative: RelativeIris) -> Self {
        let keep = relative == RelativeIris::Kept;
        self.source.parser.names_mut().keep_relative(keep);
        self
    }

    /// The same as [`N3Reader::with_dialect`](crate::N3Reader::with_dialect).
    #[must_use]
    pub const fn with_dialect(mut self, dialect: Dialect) -> Self {
        self.source.parser.options_mut().dialect = dialect;
        self
    }

    /// The same as
    /// [`N3Reader::with_implied_default_prefix`](crate::N3Reader::with_implied_default_prefix).
    #[must_use]
    pub const fn with_implied_default_prefix(mut self, implied: bool) -> Self {
        self.source.parser.options_mut().implied_default_prefix = implied;
        self
    }

    /// The same as
    /// [`N3Reader::with_namespace_limit`](crate::N3Reader::with_namespace_limit).
    #[must_use]
    pub const fn with_namespace_limit(mut self, bytes: usize) -> Self {
        self.source.parser.names_mut().limit_namespaces(bytes);
        self
    }

    /// The same as
    /// [`N3Reader::with_resolved_iri_limit`](crate::N3Reader::with_resolved_iri_limit).
    #[must_use]
    pub const fn with_resolved_iri_limit(mut self, bytes: usize) -> Self {
        self.source.parser.names_mut().limit_resolved(bytes);
        self
    }

    /// How deep formulas, lists and property lists may nest.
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

    /// The same as
    /// [`N3Reader::with_held_text_limit`](crate::N3Reader::with_held_text_limit).
    #[must_use]
    pub const fn with_held_text_limit(mut self, bytes: NonZeroUsize) -> Self {
        self.source.parser.options_mut().held = Some(bytes);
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

    /// The next token, or `None` at the end of the document. The token borrows
    /// from the reader until the next pull.
    ///
    /// Dropping the future loses nothing: the next pull goes on from there.
    ///
    /// # Errors
    ///
    /// The input failed, the document is not valid, or it exceeds a limit.
    /// [`Self::error_position`] says where. Every later pull then fails with
    /// [`ReadError::Stopped`].
    pub async fn lend_token(&mut self) -> Result<Option<Token<'_>>, ReadError> {
        let trail = &mut self.trail;
        let Some(seen) = self
            .source
            .pull(|parser, window| parser.run_tokens(trail, window))
            .await?
        else {
            return Ok(None);
        };
        let Source { window, parser, .. } = &self.source;
        self.place = window.position_after(self.place);
        let text = Parser::text(window.bytes(seen.lexeme))?;
        Ok(Some(Token {
            text,
            position: self.place,
            kind: Parser::kind(seen, text)?,
            names: parser.names(),
            declared: self.trail.declared.as_ref(),
            facts: seen.facts,
        }))
    }

    /// The prefixes that the document has declared so far, and the base in
    /// force. The namespace of a prefix can be a relative reference with
    /// [`RelativeIris::Kept`]; a base that is relative is not told.
    #[must_use]
    pub const fn prefixes(&self) -> &PrefixMap {
        self.source.parser.names().prefixes()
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
