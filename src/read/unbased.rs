//! Relative IRIs of a document that does not say its base.

use std::collections::BTreeMap;

use iri_namespace::{PrefixMap, RedeclarationPolicy};
use iri_rfc3987::Iri;

use crate::{
    ReadError,
    token::{Namespace, RelativeNamespace},
};

/// What a reader needs to keep relative IRIs as they are written.
#[derive(Debug)]
pub(super) struct Unbased {
    /// Has a base in place of the unknown one, so that a relative IRI is
    /// checked as any other. Nobody is told an IRI that it makes.
    stand_in: PrefixMap,
    /// How many relative bases the document declared.
    bases: u64,
    /// The same at the declaration of each prefix that is relative.
    // bounded: `ReadLimits::prefixes`.
    declared: BTreeMap<String, u64>,
}

impl Unbased {
    pub(super) fn new() -> Self {
        let mut stand_in = PrefixMap::new(RedeclarationPolicy::Replace);
        stand_in.set_base(Some(Iri::<String>::known("n3:/")));
        Self {
            stand_in,
            bases: 0,
            declared: BTreeMap::new(),
        }
    }

    /// A valid IRI in place of the one that `reference` stands for.
    pub(super) fn resolve(&self, reference: &str) -> Result<Iri<String>, ReadError> {
        Ok(self.stand_in.resolve(reference)?)
    }

    /// `label` is declared for a relative reference, or else no longer.
    pub(super) fn declare(&mut self, label: &str, relative: bool) {
        if relative {
            self.declared.insert(label.to_owned(), self.bases);
        } else {
            self.declared.remove(label);
        }
    }

    /// The document declared a relative base.
    pub(super) const fn rebase(&mut self) {
        self.bases += 1;
    }

    /// A reference that is written here.
    pub(super) const fn here<'a>(&self, reference: &'a str) -> Namespace<'a> {
        Namespace::Relative(RelativeNamespace {
            reference,
            bases: self.bases,
        })
    }

    /// What `label` stands for if it was declared for `reference`.
    pub(super) fn declared<'a>(&self, label: &str, reference: &'a str) -> Option<Namespace<'a>> {
        let bases = *self.declared.get(label)?;
        Some(Namespace::Relative(RelativeNamespace { reference, bases }))
    }
}
