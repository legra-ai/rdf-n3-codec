//! Prefixes, the base, and the IRIs that names and references stand for.

use std::sync::OnceLock;

use iri_namespace::{ExpansionError, LocalGrammar, PrefixLabel, PrefixMap, RedeclarationPolicy};
use iri_rfc3987::{Iri, IriRef};

use super::{escapes::Escapes, unbased::Unbased};
use crate::{ReadError, term::IriView, token::Namespace};

/// The declarations in force. N3 has the prefixed names of Turtle.
#[derive(Debug)]
pub(crate) struct Names {
    prefixes: PrefixMap,
    /// Whether the empty prefix needs no declaration.
    implies: bool,
    /// What it then stands for: [`Self::IMPLIED`] at the base in force. Found
    /// when a name first needs it, because most documents have none.
    implied: OnceLock<Option<Iri<String>>>,
    /// Set if relative IRIs without a base are kept.
    unbased: Option<Box<Unbased>>,
    prefix_limit: usize,
    /// The longest IRI, and the longest that a prefix or the base made longer
    /// than it is written. Without the latter there is only the former.
    iri_limit: usize,
    resolved_limit: Option<usize>,
    /// The bytes of the labels and namespaces of `prefixes`, and the most
    /// there may be. A short relative reference stands for a namespace as long
    /// as the base, so they count as they are resolved.
    namespace_bytes: usize,
    namespace_limit: usize,
}

impl Names {
    /// The reference that the empty prefix stands for while the document
    /// declares none.
    const IMPLIED: &'static str = "#";
    /// Room for 16,000 namespaces of 250 bytes.
    pub(super) const NAMESPACE_BYTES: usize = 4 << 20;

    pub(super) fn new(prefix_limit: usize, iri_limit: usize) -> Self {
        Self {
            prefixes: PrefixMap::new(RedeclarationPolicy::Replace),
            implies: false,
            implied: OnceLock::new(),
            unbased: None,
            prefix_limit,
            iri_limit,
            resolved_limit: None,
            namespace_bytes: 0,
            namespace_limit: Self::NAMESPACE_BYTES,
        }
    }

    /// Lets the labels and namespaces of all prefixes have `bytes` together.
    pub(super) const fn limit_namespaces(&mut self, bytes: usize) {
        self.namespace_limit = bytes;
    }

    /// Lets an IRI that a prefix or the base makes longer have `bytes`.
    pub(super) const fn limit_resolved(&mut self, bytes: usize) {
        self.resolved_limit = Some(bytes);
    }

    pub(super) const fn prefixes(&self) -> &PrefixMap {
        &self.prefixes
    }

    pub(super) fn set_base(&mut self, base: Iri<String>) {
        self.implied = OnceLock::new();
        self.prefixes.set_base(Some(base));
    }

    /// Keeps relative IRIs where no base is in force, or refuses them.
    pub(super) fn keep_relative(&mut self, keep: bool) {
        self.unbased = keep.then(|| Box::new(Unbased::new()));
    }

    /// Gives the empty prefix a namespace without a declaration: `:x` is then
    /// `<#x>` at the same place.
    pub(super) const fn imply_default_prefix(&mut self) {
        self.implies = true;
    }

    /// The implied namespace, resolved once for each base, not for each name.
    /// `None` if there is no base.
    fn implied(&self) -> Option<Iri<&str>> {
        if !self.implies || self.prefixes.base().is_none() {
            return None;
        }
        // A fragment resolves against every absolute IRI.
        self.implied
            .get_or_init(|| self.prefixes.resolve(Self::IMPLIED).ok())
            .as_ref()
            .map(Iri::borrow)
    }

    /// Declares `label` for the reference `text`, which is between angle
    /// brackets.
    pub(super) fn declare(&mut self, label: &str, text: &str) -> Result<(), ReadError> {
        let replaced = match self.prefixes.get(label) {
            Some(binding) => label.len() + binding.namespace().as_str().len(),
            None if self.prefixes.len() >= self.prefix_limit => {
                return Err(ReadError::PrefixLimit {
                    limit: self.prefix_limit,
                });
            }
            None => 0,
        };
        let namespace = self.declared(text)?;
        let bytes = self.namespace_bytes - replaced + label.len() + namespace.as_str().len();
        if bytes > self.namespace_limit {
            return Err(ReadError::NamespaceLimit {
                limit: self.namespace_limit,
            });
        }
        if let Some(unbased) = &mut self.unbased {
            unbased.declare(label, !namespace.has_scheme());
        }
        let label = PrefixLabel::try_new(label.to_owned())
            .map_err(|_| ReadError::Syntax("a prefix label"))?;
        self.prefixes
            .declare(label, namespace)
            .map_err(|_| ReadError::Syntax("a new prefix"))?;
        self.namespace_bytes = bytes;
        Ok(())
    }

    /// Makes the reference `text` the base.
    pub(super) fn rebase(&mut self, text: &str) -> Result<(), ReadError> {
        let base = self.declared(text)?;
        if let Some(base) = base.as_iri() {
            self.set_base(base.to_owned());
        } else if let Some(unbased) = &mut self.unbased {
            unbased.rebase();
        }
        Ok(())
    }

    /// What a declaration for the reference `text` stands for. It is relative
    /// only if that is kept.
    pub(super) fn declared(&self, text: &str) -> Result<IriRef<String>, ReadError> {
        let iri = self.reference(text, String::new())?;
        if self.unbased.is_none() || self.prefixes.base().is_some() {
            return Ok(iri.into());
        }
        let mut reference = String::new();
        Escapes::Iri.decode_into(text, &mut reference)?;
        IriRef::parse_owned(reference).map_err(|_| ReadError::Syntax("an IRI"))
    }

    /// What `reference` stands for if it is declared here.
    pub(crate) fn here<'a>(&self, reference: &'a IriRef<String>) -> Option<Namespace<'a>> {
        if reference.has_scheme() {
            let iri = IriView::new_unchecked(reference.as_str());
            return Some(Namespace::Absolute(iri));
        }
        let unbased = self.unbased.as_deref()?;
        Some(unbased.here(reference.as_str()))
    }

    /// The IRI for the reference `text`, which may have escapes, in `buffer`.
    pub(super) fn reference(
        &self,
        text: &str,
        mut buffer: String,
    ) -> Result<Iri<String>, ReadError> {
        buffer.clear();
        if memchr::memchr(b'\\', text.as_bytes()).is_some() {
            Escapes::Iri.decode_into(text, &mut buffer)?;
        } else {
            buffer.push_str(text);
        }
        let written = text.len();
        let iri = match Iri::parse_owned(buffer) {
            Ok(iri) => iri,
            Err(_) if self.has_long_base() => {
                return Err(ReadError::BaseLimit {
                    limit: self.limit_of(true),
                });
            }
            Err((_, text))
                if self.prefixes.base().is_none() && IriRef::parse(text.as_str()).is_ok() =>
            {
                match &self.unbased {
                    Some(unbased) => unbased.resolve(&text)?,
                    None => {
                        return Err(ReadError::RelativeIri {
                            reference: text.into(),
                        });
                    }
                }
            }
            Err((_, text)) => self.prefixes.resolve(&text)?,
        };
        self.check(iri.as_str().len(), written)?;
        Ok(iri)
    }

    /// What `prefix` stands for here.
    pub(crate) fn namespace_of(&self, prefix: &str) -> Option<Namespace<'_>> {
        if let Some(namespace) = self.namespace(prefix) {
            let iri = IriView::new_unchecked(namespace.as_str());
            return Some(Namespace::Absolute(iri));
        }
        let unbased = self.unbased.as_deref()?;
        match self.prefixes.get(prefix) {
            Some(binding) => unbased.declared(prefix, binding.namespace().as_str()),
            None if self.implies && prefix.is_empty() => Some(unbased.here(Self::IMPLIED)),
            None => None,
        }
    }

    /// The same if that is an absolute IRI.
    fn namespace(&self, prefix: &str) -> Option<Iri<&str>> {
        match self.prefixes.get(prefix) {
            Some(binding) => binding.namespace().as_iri(),
            None if prefix.is_empty() => self.implied(),
            None => None,
        }
    }

    /// The IRI for `prefix:local`, a name that the scanner accepted, in
    /// `buffer`.
    pub(super) fn expand(
        &self,
        prefix: &str,
        local: &str,
        buffer: String,
    ) -> Result<Iri<String>, ReadError> {
        match self.namespace(prefix) {
            Some(namespace) => self.append(namespace, (prefix, local), buffer),
            None => match (&self.unbased, self.namespace_of(prefix)) {
                (Some(unbased), Some(namespace)) => {
                    let namespace = unbased.resolve(namespace.as_str())?;
                    self.append(namespace.borrow(), (prefix, local), buffer)
                }
                _ => Err(ExpansionError::UnknownPrefix {
                    prefix: prefix.to_owned(),
                }
                .into()),
            },
        }
    }

    #[inline(always)]
    fn append(
        &self,
        namespace: Iri<&str>,
        (prefix, local): (&str, &str),
        buffer: String,
    ) -> Result<Iri<String>, ReadError> {
        let written = prefix.len() + 1 + local.len();
        if memchr::memchr(b'\\', local.as_bytes()).is_some() {
            let suffix = LocalGrammar::PnLocal
                .unescape(local)
                .map_err(ExpansionError::from)?;
            self.join(namespace, suffix.as_str(), written, buffer)
        } else {
            self.join(namespace, local, written, buffer)
        }
    }

    /// The IRI that `namespace` and `suffix`, which has no escapes, make of
    /// `written` bytes.
    #[inline(always)]
    fn join(
        &self,
        namespace: Iri<&str>,
        suffix: &str,
        written: usize,
        buffer: String,
    ) -> Result<Iri<String>, ReadError> {
        self.check(namespace.as_str().len() + suffix.len(), written)?;
        match namespace.with_suffix_in(suffix, buffer) {
            Ok(iri) => Ok(iri),
            Err(_) => Err(ExpansionError::InvalidIri {
                text: format!("{}{suffix}", namespace.as_str()),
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

    /// The one place that looks at the length of an IRI, which the document
    /// has as `written` bytes.
    fn check(&self, length: usize, written: usize) -> Result<(), ReadError> {
        let limit = self.limit_of(length > written);
        if length > limit {
            return Err(ReadError::TokenLimit { limit });
        }
        Ok(())
    }

    /// The most bytes of an IRI, which may be `longer` than it is written.
    fn limit_of(&self, longer: bool) -> usize {
        match self.resolved_limit {
            Some(limit) if longer => limit.min(self.iri_limit),
            _ => self.iri_limit,
        }
    }

    /// Whether the base is longer than an IRI may be that it makes longer.
    /// Every relative reference would read all of it again, also one that
    /// leaves most of it out.
    fn has_long_base(&self) -> bool {
        self.resolved_limit.is_some()
            && self
                .prefixes
                .base()
                .is_some_and(|base| base.as_str().len() > self.limit_of(true))
    }
}
