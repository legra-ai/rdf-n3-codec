//! Strings, with their language tags and datatypes.

use std::sync::Arc;

use rdf_structural_model::{BaseDirection, LanguageTag, RDF_DIR_LANG_STRING, RDF_LANG_STRING};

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

    #[inline(always)]
    pub(super) fn after_string(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        match kind {
            Kind::Datatype => {
                self.state = State::Datatype;
                Ok(Step::NEXT)
            }
            Kind::Language => {
                let tag = self.tag(Self::text(&bytes[1..])?)?;
                self.terms.set_language(tag, None);
                self.state = State::ItemComplete;
                Ok(Step::NEXT)
            }
            Kind::DirectedLanguage { dashes } => {
                self.extended("RDF 1.2 base directions")?;
                let direction = match &bytes[dashes + 2..] {
                    b"ltr" => BaseDirection::Ltr,
                    b"rtl" => BaseDirection::Rtl,
                    _ => return Err(ReadError::Syntax("'ltr' or 'rtl' after '--'")),
                };
                let tag = self.tag(Self::text(&bytes[1..dashes])?)?;
                self.terms.set_language(tag, Some(direction));
                self.state = State::ItemComplete;
                Ok(Step::NEXT)
            }
            _ => {
                self.state = State::ItemComplete;
                Ok(Step::AGAIN)
            }
        }
    }

    #[inline(always)]
    pub(super) fn datatype(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        let datatype = self.iri(kind, bytes)?;
        if [RDF_LANG_STRING, RDF_DIR_LANG_STRING].contains(&datatype.as_str()) {
            return Err(ReadError::Syntax("a datatype that needs no language tag"));
        }
        self.terms.set_datatype(datatype)?;
        self.state = State::ItemComplete;
        Ok(Step::NEXT)
    }

    /// The tag that `text` spells, shared if it is the one before.
    fn tag(&mut self, text: &str) -> Result<Arc<LanguageTag>, ReadError> {
        match &self.language {
            Some(last) if last.as_str() == text => Ok(Arc::clone(last)),
            _ => {
                let tag = LanguageTag::try_new(text.to_owned()).map_err(ReadError::Language)?;
                Ok(Arc::clone(self.language.insert(Arc::new(tag))))
            }
        }
    }
}
