//! Strings, with their language tags and datatypes.

use rdf_structural_model::LanguageTag;

use super::{Parser, core::Step, state::State};
use crate::{
    ReadError,
    read::{escapes::Escapes, lexeme::Kind, terms::Shape},
    vocabulary::Vocabulary,
};

impl Parser {
    pub(super) fn push_string(&mut self, kind: Kind, bytes: &[u8]) -> Result<(), ReadError> {
        let quotes = if kind == Kind::LongString { 3 } else { 1 };
        let text = Self::text(&bytes[quotes..bytes.len() - quotes])?;
        Escapes::String.decode_into(text, self.terms.text_mut())?;
        self.terms.push(Shape::Literal(Vocabulary::String))
    }

    pub(super) fn after_string(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        match kind {
            Kind::Datatype => {
                self.state = State::Datatype;
                Ok(Step::NEXT)
            }
            Kind::Language => {
                let tag = Self::text(&bytes[1..])?;
                self.check_language(tag)?;
                let lexical = self.terms.top_length();
                self.terms.text_mut().push_str(tag);
                self.terms.retype(Shape::Tagged { lexical })?;
                self.state = State::ItemComplete;
                Ok(Step::NEXT)
            }
            _ => {
                self.state = State::ItemComplete;
                Ok(Step::AGAIN)
            }
        }
    }

    pub(super) fn datatype(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        let lexical = self.terms.top_length();
        self.append_iri(kind, bytes)?;
        self.terms.retype(Shape::Typed { lexical })?;
        let iri = self.terms.top_text().get(lexical..).unwrap_or_default();
        if [Vocabulary::LangString, Vocabulary::DirLangString]
            .iter()
            .any(|tagged| tagged.as_str() == iri)
        {
            return Err(ReadError::Syntax("a datatype that needs no language tag"));
        }
        self.state = State::ItemComplete;
        Ok(Step::NEXT)
    }

    fn check_language(&mut self, tag: &str) -> Result<(), ReadError> {
        if self.language != tag {
            LanguageTag::try_new(tag.to_owned()).map_err(ReadError::Language)?;
            tag.clone_into(&mut self.language);
        }
        Ok(())
    }
}
