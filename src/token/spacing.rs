//! Where tokens must stand apart.

use super::{Keyword, Token, TokenKind};

/// What must come between two tokens for a reader to find the same two.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Spacing {
    /// Nothing.
    Optional,
    /// White space.
    Required,
    /// A line break, as the first token is a comment.
    LineBreak,
}

/// The end of a token, as far as it matters to the token after it. It borrows
/// nothing, so it can outlive the token.
///
/// A program that writes the tokens of a document again may choose all white
/// space, as long as it keeps to [`Self::spacing`].
///
/// ```
/// use std::num::NonZeroUsize;
///
/// use rdf_n3_codec::{N3TokenReader, ReadLimits, Spacing, TokenEnd};
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let document = "@prefix : <urn:e:> .  :a  :b  ( 1  \"x\" @en ) .  # done\n :c a :d .";
/// let limits = ReadLimits {
///     token_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
///     prefixes: 1_000,
/// };
/// let mut reader = N3TokenReader::new(document.as_bytes(), limits);
/// let mut compact = String::new();
/// let mut last: Option<TokenEnd> = None;
/// while let Some(token) = reader.lend_token().await? {
///     match last.map(|last| last.spacing(&token)) {
///         None | Some(Spacing::Optional) => {}
///         Some(Spacing::Required) => compact.push(' '),
///         Some(Spacing::LineBreak) => compact.push('\n'),
///     }
///     compact.push_str(token.text());
///     last = Some(token.end());
/// }
/// assert_eq!(compact, "@prefix:<urn:e:>. :a :b(1\"x\"@en).# done\n:c a :d.");
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TokenEnd(End);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum End {
    /// Nothing can continue it.
    Closed,
    /// A name, a word, a label or a variable.
    Name,
    /// `@` and a word or a language tag.
    AtWord,
    Number,
    /// `""` or `''`, which a third quote makes the start of a long string.
    EmptyString(u8),
    /// `<=` or `<-`, which can start an IRI: `<=x>`.
    Angle,
    /// A period, which is a part of a name if one goes on after it.
    Dot,
    Comment,
}

impl TokenEnd {
    pub(super) fn of(token: &Token<'_>) -> Self {
        let bytes = token.text.as_bytes();
        Self(match token.kind {
            TokenKind::Comment { .. } => End::Comment,
            TokenKind::Dot => End::Dot,
            TokenKind::Number(_) => End::Number,
            TokenKind::Keyword(Keyword::ImpliedBy | Keyword::Inverse) => End::Angle,
            TokenKind::Keyword(Keyword::SameAs | Keyword::Implies) => End::Closed,
            TokenKind::String if bytes.len() == 2 => End::EmptyString(bytes[0]),
            TokenKind::LanguageTag { .. } => End::AtWord,
            TokenKind::Keyword(_) | TokenKind::Boolean if bytes.starts_with(b"@") => End::AtWord,
            TokenKind::Keyword(_)
            | TokenKind::Boolean
            | TokenKind::PrefixedName { .. }
            | TokenKind::BareName { .. }
            | TokenKind::PrefixLabel { .. }
            | TokenKind::ListedWord
            | TokenKind::BlankNode { .. }
            | TokenKind::Variable { .. } => End::Name,
            _ => End::Closed,
        })
    }

    /// What must come between this token and `next`.
    ///
    /// White space is required
    ///
    /// - between a name, word, label or variable and a token that starts with
    ///   a character that a name may have: `:a :b`, `a :b`, `:a -1`, `:a .5`;
    /// - between a period and such a token, as `:a.:b` is one name, and no
    ///   digit may follow a period: `. :b`, `. 5`;
    /// - between `@en` or `@prefix` and a letter, digit or `-`;
    /// - between a number and a digit, `e`, `E` or `.5`;
    /// - between `""` and `"`, and between `''` and `'`;
    /// - after `<=` and `<-`, unless `<`, `"` or `{` follows, as `<=:b>` is an
    ///   IRI.
    ///
    /// In a few cases more input would show that the white space is not needed;
    /// this never says that it is not when it is.
    #[must_use]
    pub fn spacing(self, next: &Token<'_>) -> Spacing {
        let first = next.text.as_bytes().first().copied().unwrap_or(b' ');
        // A period that ends a statement is no part of what comes before it.
        let ends = next.kind == TokenKind::Dot;
        let required = match self.0 {
            End::Closed => false,
            End::Comment => return Spacing::LineBreak,
            End::Name => !ends && Self::may_be_in_name(first),
            End::Dot => Self::may_be_in_name(first),
            End::AtWord => first.is_ascii_alphanumeric() || first == b'-',
            End::Number => !ends && matches!(first, b'0'..=b'9' | b'e' | b'E' | b'.'),
            End::EmptyString(quote) => first == quote,
            End::Angle => !matches!(first, b'<' | b'"' | b'{'),
        };
        if required {
            Spacing::Required
        } else {
            Spacing::Optional
        }
    }

    /// Whether a name may go on with a character that starts with `byte`.
    const fn may_be_in_name(byte: u8) -> bool {
        byte.is_ascii_alphanumeric()
            || !byte.is_ascii()
            || matches!(byte, b'_' | b':' | b'-' | b'.' | b'%' | b'\\')
    }
}
