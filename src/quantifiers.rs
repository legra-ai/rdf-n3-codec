//! The names that `@forAll` and `@forSome` declare.

use std::{collections::HashMap, sync::Arc};

use crate::term::{FormulaId, VariableKind};

/// The limit that a declaration exceeds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum QuantifierLimit {
    Names(usize),
    Bytes(usize),
}

#[derive(Debug)]
struct Declared {
    name: Arc<str>,
    kind: VariableKind,
    scope: FormulaId,
    /// The declaration of the same name that this one hides.
    hidden: Option<usize>,
}

/// The declarations in scope, innermost last.
#[derive(Debug)]
pub(crate) struct Quantifiers {
    declared: Vec<Declared>,
    latest: HashMap<Arc<str>, usize>,
    limit: usize,
    /// Bytes of names, and the most there may be.
    bytes: usize,
    byte_limit: usize,
}

impl Quantifiers {
    pub(crate) fn new(limit: usize, byte_limit: usize) -> Self {
        Self {
            declared: Vec::new(),
            latest: HashMap::new(),
            limit,
            bytes: 0,
            byte_limit,
        }
    }

    pub(crate) const fn limit(&mut self, limit: usize) {
        self.limit = limit;
    }

    pub(crate) const fn limit_bytes(&mut self, limit: usize) {
        self.byte_limit = limit;
    }

    #[inline(always)]
    pub(crate) fn get(&self, name: &str) -> Option<(VariableKind, FormulaId)> {
        if self.declared.is_empty() {
            return None;
        }
        self.find(name)
    }

    fn find(&self, name: &str) -> Option<(VariableKind, FormulaId)> {
        let declared = &self.declared[*self.latest.get(name)?];
        Some((declared.kind, declared.scope))
    }

    pub(crate) fn declare(
        &mut self,
        name: &str,
        kind: VariableKind,
        scope: FormulaId,
    ) -> Result<(), QuantifierLimit> {
        if self.declared.len() >= self.limit {
            return Err(QuantifierLimit::Names(self.limit));
        }
        self.bytes += name.len();
        if self.bytes > self.byte_limit {
            return Err(QuantifierLimit::Bytes(self.byte_limit));
        }
        let name: Arc<str> = name.into();
        let hidden = self.latest.insert(Arc::clone(&name), self.declared.len());
        self.declared.push(Declared {
            name,
            kind,
            scope,
            hidden,
        });
        Ok(())
    }

    /// Ends the declarations of a formula.
    pub(crate) fn close(&mut self, formula: FormulaId) {
        while let Some(last) = self.declared.pop_if(|last| last.scope == formula) {
            self.bytes -= last.name.len();
            match last.hidden {
                Some(hidden) => self.latest.insert(last.name, hidden),
                None => self.latest.remove(&last.name),
            };
        }
    }
}
