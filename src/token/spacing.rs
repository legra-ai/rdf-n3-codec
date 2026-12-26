//! Where tokens must stand apart.

use super::Token;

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
/// space, as long as it keeps to [`Self::spacing`]. If it changes the text of a
/// token too, [`Self::of`] and [`Self::spacing_before`] apply the same rule to
/// the new text.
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
    /// `<<`, which a parenthesis makes the start of a triple term.
    Reified,
    /// `)`, which `>>` makes the end of one.
    List,
    /// A period, which is a part of a name if one goes on after it.
    Dot,
    Comment,
}

impl TokenEnd {
    /// The end of the token that `text` is. For a token whose text the caller
    /// changed or made; [`Token::end`] is the same for one of a document.
    ///
    /// The text alone shows what counts, so no [`TokenKind`](super::TokenKind)
    /// is needed.
    ///
    /// ```
    /// use rdf_n3_codec::{Spacing, TokenEnd};
    ///
    /// assert_eq!(TokenEnd::of("ex:a").spacing_before("ex:b"), Spacing::Required);
    /// assert_eq!(TokenEnd::of("<urn:a>").spacing_before("ex:b"), Spacing::Optional);
    /// assert_eq!(TokenEnd::of("''").spacing_before("'x'"), Spacing::Required);
    /// assert_eq!(TokenEnd::of("''").spacing_before("\"x\""), Spacing::Optional);
    /// ```
    #[must_use]
    pub fn of(text: &str) -> Self {
        Self(match text.as_bytes() {
            [b'#', ..] => End::Comment,
            b"." => End::Dot,
            b"<=" | b"<-" => End::Angle,
            b"<<" => End::Reified,
            b")" => End::List,
            [quote @ (b'"' | b'\''), last] if quote == last => End::EmptyString(*quote),
            [b'@', ..] => End::AtWord,
            [b'0'..=b'9' | b'+' | b'-' | b'.', ..] => End::Number,
            [b'?' | b'\\', ..] => End::Name,
            [first, ..] if Self::may_be_in_name(*first) => End::Name,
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
    ///   IRI;
    /// - between `<<` and `(`, and between `)` and `>>`, as `<<(` and `)>>`
    ///   belong to triple terms.
    ///
    /// In a few cases more input would show that the white space is not needed;
    /// this never says that it is not when it is.
    #[must_use]
    pub fn spacing(self, next: &Token<'_>) -> Spacing {
        self.spacing_before(next.text)
    }

    /// The same for the token that `next` is, whose text the caller changed or
    /// made.
    #[must_use]
    pub fn spacing_before(self, next: &str) -> Spacing {
        let first = next.as_bytes().first().copied().unwrap_or(b' ');
        // A period that ends a statement is no part of what comes before it.
        let ends = next == ".";
        let required = match self.0 {
            End::Closed => false,
            End::Reified => first == b'(',
            End::List => first == b'>',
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
