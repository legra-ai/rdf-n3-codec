//! Which bare words are keywords.

use crate::ReadError;

/// A word with a meaning in the syntax.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Keyword {
    A,
    Is,
    Of,
    Has,
    True,
    False,
    Id,
    Prefix,
    Base,
    Version,
    Keywords,
    ForAll,
    ForSome,
}

impl Keyword {
    /// The keyword that `word` spells, after `@` or bare.
    pub(super) fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "a" => Self::A,
            "is" => Self::Is,
            "of" => Self::Of,
            "has" => Self::Has,
            "true" => Self::True,
            "false" => Self::False,
            "id" => Self::Id,
            "prefix" => Self::Prefix,
            "base" => Self::Base,
            "version" => Self::Version,
            "keywords" => Self::Keywords,
            "forAll" => Self::ForAll,
            "forSome" => Self::ForSome,
            _ => return None,
        })
    }

    /// Bare `PREFIX`, `BASE` and `VERSION` are written in any case.
    fn parse_bare(word: &str) -> Option<Self> {
        Self::parse(word).or_else(|| {
            if word.eq_ignore_ascii_case("prefix") {
                Some(Self::Prefix)
            } else if word.eq_ignore_ascii_case("base") {
                Some(Self::Base)
            } else if word.eq_ignore_ascii_case("version") {
                Some(Self::Version)
            } else {
                None
            }
        })
    }
}

/// What a bare word means.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Word {
    Keyword(Keyword),
    /// A name in the empty prefix's namespace.
    Name,
    /// Neither.
    Unknown,
}

/// The effect of `@keywords`: without it all keywords may be written bare and
/// other words mean nothing. With it only the listed words are keywords, and
/// all others are names.
#[derive(Debug, Default)]
pub(super) struct Keywords {
    listed: Option<Vec<Box<str>>>,
}

impl Keywords {
    /// The most words that a document may list.
    const LIMIT: usize = 64;

    /// A new list begins; the one before no longer counts.
    pub(super) fn begin(&mut self) {
        self.listed = Some(Vec::new());
    }

    pub(super) fn add(&mut self, word: &str) -> Result<(), ReadError> {
        let listed = self.listed.get_or_insert_default();
        if listed.iter().any(|known| **known == *word) {
            return Ok(());
        }
        if listed.len() == Self::LIMIT {
            return Err(ReadError::KeywordLimit { limit: Self::LIMIT });
        }
        listed.push(word.into());
        Ok(())
    }

    /// Whether `@keywords` lists `word`. Then it means the same as with `@`.
    pub(super) fn lists(&self, word: &str) -> bool {
        self.listed
            .as_ref()
            .is_some_and(|listed| listed.iter().any(|known| **known == *word))
    }

    pub(super) fn meaning(&self, word: &str) -> Word {
        let keyword = Keyword::parse_bare(word).map_or(Word::Unknown, Word::Keyword);
        if self.listed.is_some() && !self.lists(word) {
            Word::Name
        } else {
            keyword
        }
    }
}
