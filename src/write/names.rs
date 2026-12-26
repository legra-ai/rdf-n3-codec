//! Prefixed names, without a search for each IRI.

use std::collections::HashSet;

use iri_namespace::{Abbreviation, LocalGrammar, NameSyntax, PrefixMap};

use super::{clock::Clock, text_eq::TextEq as _};

/// Where an IRI stands. Each place tends to repeat its own namespace.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Place {
    Subject,
    Predicate,
    Object,
    Datatype,
}

impl Place {
    const COUNT: usize = 4;
}

/// A namespace that no other one extends, so that it is the longest match of
/// every IRI that starts with it.
#[derive(Debug, Default)]
struct Leaf {
    namespace: String,
    /// The prefix label and its `:`.
    head: String,
}

impl Leaf {
    fn set(&mut self, namespace: &str, label: &str) {
        self.namespace.clear();
        self.namespace.push_str(namespace);
        self.head.clear();
        self.head.extend([label, ":"]);
    }

    /// Whether `iri` starts with the namespace. The byte where the namespace
    /// ends tells most of the others apart.
    #[inline(always)]
    fn starts(&self, iri: &str) -> bool {
        let namespace = self.namespace.as_bytes();
        namespace
            .last()
            .is_none_or(|last| iri.as_bytes().get(namespace.len() - 1) == Some(last))
            && iri.text_starts_with(&self.namespace)
    }
}

/// An IRI that has no prefixed name.
#[derive(Debug)]
struct Full(String);

impl Full {
    #[inline(always)]
    fn is(&self, iri: &str) -> bool {
        self.0.len() == iri.len()
            && self.0.as_bytes().last() == iri.as_bytes().last()
            && self.0.text_eq(iri)
    }
}

/// The prefixes in force, and what they made of the last IRIs. The entries
/// reuse their strings, so a warm cache allocates nothing.
#[derive(Debug)]
pub(super) struct Names {
    prefixes: PrefixMap,
    leaves: Clock<Leaf, 4>,
    full: Clock<Full, 4>,
    /// For each place, the slots of its last namespace and its last IRI in full.
    hints: [(usize, usize); Place::COUNT],
    /// The namespaces that others extend, once they are needed.
    // bounded: some of the declared namespaces.
    extended: Option<HashSet<String>>,
}

impl Names {
    /// N3 has the prefixed names of Turtle.
    pub(super) const SYNTAX: NameSyntax = NameSyntax::Turtle;
    const GRAMMAR: LocalGrammar = LocalGrammar::PnLocal;

    pub(super) const fn new(prefixes: PrefixMap) -> Self {
        Self {
            prefixes,
            leaves: Clock::new(),
            full: Clock::new(),
            hints: [(0, 0); Place::COUNT],
            extended: None,
        }
    }

    pub(super) const fn prefixes(&self) -> &PrefixMap {
        &self.prefixes
    }

    /// The prefixes, to change them. What was made of them is forgotten.
    pub(super) fn prefixes_mut(&mut self) -> &mut PrefixMap {
        let prefixes = std::mem::take(&mut self.prefixes);
        *self = Self::new(prefixes);
        &mut self.prefixes
    }

    /// Appends the prefixed name of `iri` if there is one, as
    /// [`PrefixMap::abbreviate_str`] finds it, and `<…>` otherwise.
    #[inline(always)]
    pub(super) fn write(&mut self, iri: &str, place: Place, text: &mut Vec<u8>) {
        if self.prefixes.is_empty() || !self.write_known(iri, place, text) {
            text.push(b'<');
            text.extend_from_slice(iri.as_bytes());
            text.push(b'>');
        }
    }

    /// Appends the prefixed name of `iri`, or says that it has none.
    fn write_known(&mut self, iri: &str, place: Place, text: &mut Vec<u8>) -> bool {
        let (leaf_hint, full_hint) = &mut self.hints[place as usize];
        let leaf = self.leaves.find(leaf_hint, |leaf| leaf.starts(iri));
        if let Some(leaf) = leaf {
            let local = &iri[leaf.namespace.len()..];
            if Self::is_plain(local.as_bytes()) {
                text.extend_from_slice(leaf.head.as_bytes());
                text.extend_from_slice(local.as_bytes());
                return true;
            }
            if let Ok(local) = Self::GRAMMAR.escape(local) {
                text.extend_from_slice(leaf.head.as_bytes());
                text.extend_from_slice(local.as_str().as_bytes());
                return true;
            }
        }
        if self.full.find(full_hint, |full| full.is(iri)).is_some() {
            return false;
        }
        self.search(iri, text)
    }

    /// Whether `local` is a name as it is: letters, digits and `_`, and `-`
    /// after the first.
    #[inline(always)]
    fn is_plain(local: &[u8]) -> bool {
        const PLAIN: [bool; 256] = {
            let mut table = [false; 256];
            let mut byte = 0_u8;
            while byte < 0x80 {
                table[byte as usize] = byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
                byte += 1;
            }
            table
        };
        local.first().is_some_and(|first| *first != b'-')
            && local.iter().all(|byte| PLAIN[usize::from(*byte)])
    }

    /// The same without what is known of earlier IRIs, and remembers it.
    fn search(&mut self, iri: &str, text: &mut Vec<u8>) -> bool {
        if !self.may_have_prefix(iri) {
            self.remember_full(iri);
            return false;
        }
        let Abbreviation::Prefixed { prefix, local } =
            self.prefixes.abbreviate_str(iri, Self::SYNTAX)
        else {
            self.remember_full(iri);
            return false;
        };
        let prefix = prefix.as_str();
        for part in [prefix, ":", local.as_str()] {
            text.extend_from_slice(part.as_bytes());
        }
        let Some(binding) = self.prefixes.get(prefix) else {
            return true;
        };
        let namespace = binding.namespace().as_str();
        let extended = self
            .extended
            .get_or_insert_with(|| Self::extended(&self.prefixes));
        if !extended.contains(namespace) {
            let leaf = self.leaves.victim().get_or_insert_with(Leaf::default);
            leaf.set(namespace, prefix);
        }
        true
    }

    /// Whether a namespace starts `iri`. Only a short table is looked through:
    /// the map searches a longer one faster.
    fn may_have_prefix(&self, iri: &str) -> bool {
        const SHORT: usize = 8;
        self.prefixes.len() > SHORT
            || self
                .prefixes
                .iter()
                .any(|binding| iri.text_starts_with(binding.namespace().as_str()))
    }

    fn remember_full(&mut self, iri: &str) {
        let Full(full) = self
            .full
            .victim()
            .get_or_insert_with(|| Full(String::new()));
        full.clear();
        full.push_str(iri);
    }

    /// The namespaces that start another one.
    fn extended(prefixes: &PrefixMap) -> HashSet<String> {
        // bounded: one for each declared prefix.
        let mut namespaces: Vec<&str> = prefixes
            .iter()
            .map(|binding| binding.namespace().as_str())
            .collect();
        namespaces.sort_unstable();
        namespaces.dedup();
        // In this order, what extends a namespace comes right after it.
        namespaces
            .windows(2)
            .filter(|pair| pair[1].starts_with(pair[0]))
            .map(|pair| pair[0].to_owned())
            .collect()
    }
}
