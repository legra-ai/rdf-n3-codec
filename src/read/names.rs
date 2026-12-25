//! Prefixes, the base, and the IRIs that names and references stand for.

use iri_namespace::{ExpansionError, LocalGrammar, PrefixLabel, PrefixMap, RedeclarationPolicy};
use iri_rfc3987::{Iri, IriRef};

use super::escapes::Escapes;
use crate::ReadError;

/// The declarations in force. N3 has the prefixed names of Turtle.
#[derive(Debug)]
pub(super) struct Names {
    prefixes: PrefixMap,
    /// The namespace of the empty prefix while the document declares none.
    implied: Option<Iri<String>>,
    prefix_limit: usize,
    iri_limit: usize,
    /// A buffer for one IRI.
    scratch: String,
}

impl Names {
    pub(super) fn new(prefix_limit: usize, iri_limit: usize) -> Self {
        Self {
            prefixes: PrefixMap::new(RedeclarationPolicy::Replace),
            implied: None,
            prefix_limit,
            iri_limit,
            scratch: String::new(),
        }
    }

    pub(super) const fn prefixes(&self) -> &PrefixMap {
        &self.prefixes
    }

    pub(super) fn set_base(&mut self, base: Iri<String>) {
        self.prefixes.set_base(Some(base));
    }

    /// Gives the empty prefix the namespace that the base and `#` make.
    pub(super) fn imply_default_prefix(&mut self) -> Result<(), ReadError> {
        if self.prefixes.base().is_some() {
            self.implied = Some(self.prefixes.resolve("#")?);
        }
        Ok(())
    }

    /// Declares `label` for the reference `text`, which is between angle
    /// brackets.
    pub(super) fn declare(&mut self, label: &str, text: &str) -> Result<(), ReadError> {
        if self.prefixes.get(label).is_none() && self.prefixes.len() >= self.prefix_limit {
            return Err(ReadError::PrefixLimit {
                limit: self.prefix_limit,
            });
        }
        let namespace = self.resolved(text)?;
        let label = PrefixLabel::try_new(label.to_owned())
            .map_err(|_| ReadError::Syntax("a prefix label"))?;
        self.prefixes
            .declare(label, namespace)
            .map_err(|_| ReadError::Syntax("a new prefix"))?;
        Ok(())
    }

    /// Makes the reference `text` the base.
    pub(super) fn rebase(&mut self, text: &str) -> Result<(), ReadError> {
        let base = self.resolved(text)?;
        self.set_base(base);
        Ok(())
    }

    fn resolved(&mut self, text: &str) -> Result<Iri<String>, ReadError> {
        let mut iri = String::new();
        self.reference(text, &mut iri)?;
        Iri::parse_owned(iri).map_err(|(_, text)| ExpansionError::InvalidIri { text }.into())
    }

    /// Appends the IRI for the reference `text`, which may have escapes.
    pub(super) fn reference(&mut self, text: &str, iri: &mut String) -> Result<(), ReadError> {
        let from = iri.len();
        if memchr::memchr(b'\\', text.as_bytes()).is_some() {
            self.scratch.clear();
            Escapes::Iri.decode_into(text, &mut self.scratch)?;
            Self::absolute(&self.prefixes, &self.scratch, iri)?;
        } else {
            Self::absolute(&self.prefixes, text, iri)?;
        }
        self.check(iri.len() - from)
    }

    fn absolute(prefixes: &PrefixMap, text: &str, iri: &mut String) -> Result<(), ReadError> {
        if Iri::parse(text).is_ok() {
            iri.push_str(text);
        } else if prefixes.base().is_none() && IriRef::parse(text).is_ok() {
            return Err(ReadError::RelativeIri {
                reference: text.into(),
            });
        } else {
            iri.push_str(prefixes.resolve(text)?.as_str());
        }
        Ok(())
    }

    /// Appends the IRI for `prefix:local`, a name that the scanner accepted.
    pub(super) fn expand(
        &mut self,
        prefix: &str,
        local: &str,
        iri: &mut String,
    ) -> Result<(), ReadError> {
        let Some(namespace) = self
            .prefixes
            .get(prefix)
            .and_then(|binding| binding.namespace().as_iri())
            .or_else(|| {
                self.implied
                    .as_ref()
                    .filter(|_| prefix.is_empty())
                    .map(Iri::borrow)
            })
        else {
            return Err(ExpansionError::UnknownPrefix {
                prefix: prefix.to_owned(),
            }
            .into());
        };
        let buffer = std::mem::take(&mut self.scratch);
        let expanded = if memchr::memchr(b'\\', local.as_bytes()).is_some() {
            let suffix = LocalGrammar::PnLocal
                .unescape(local)
                .map_err(ExpansionError::from)?;
            namespace.with_suffix_in(suffix.as_str(), buffer)
        } else {
            namespace.with_suffix_in(local, buffer)
        };
        match expanded {
            Ok(expanded) => {
                iri.push_str(expanded.as_str());
                let length = expanded.as_str().len();
                self.scratch = expanded.into_string();
                self.check(length)
            }
            Err(_) => Err(ExpansionError::InvalidIri {
                text: format!("{}{local}", namespace.as_str()),
            }
            .into()),
        }
    }

    /// Appends `name`, which the scanner accepted, without its escapes.
    pub(super) fn append_local(&self, name: &str, text: &mut String) -> Result<(), ReadError> {
        if memchr::memchr(b'\\', name.as_bytes()).is_some() {
            let name = LocalGrammar::PnLocal
                .unescape(name)
                .map_err(ExpansionError::from)?;
            text.push_str(name.as_str());
        } else {
            text.push_str(name);
        }
        Ok(())
    }

    const fn check(&self, length: usize) -> Result<(), ReadError> {
        if length > self.iri_limit {
            return Err(ReadError::TokenLimit {
                limit: self.iri_limit,
            });
        }
        Ok(())
    }
}
