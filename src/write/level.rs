//! One open formula, or the document.

use super::{
    WriteError,
    fragment::{Fragment, Inline},
    rope::Rope,
    statement::{Operand, Standing},
};
use crate::term::{FormulaId, Term};

/// A formula that is being written.
///
/// Its finished text is in `text`, and so is the first statement of `open`. A
/// statement with a formula or a list as its subject or predicate stays open
/// as long as more may follow, because N3 cannot refer to these a second time.
/// What property lists and paths state in the meantime goes to `aside`, which
/// follows once the open statement ends.
#[derive(Debug)]
pub(super) struct Level {
    pub(super) formula: FormulaId,
    pub(super) text: Rope,
    pub(super) aside: Rope,
    /// Formulas and lists that no statement has used, in the order of their
    /// beginning.
    pub(super) pending: Vec<Fragment>,
    /// The first may be continued, and so may each after it, which stands in
    /// the one before. All but the last have an inline subject or predicate.
    pub(super) open: Vec<Standing>,
    spare: Option<Standing>,
    /// Bytes added since [`Self::take_added`].
    pub(super) added: usize,
}

/// Where text goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Place {
    /// The open statement with this number.
    Open(usize),
    Aside,
}

impl Level {
    pub(super) fn new(formula: FormulaId) -> Self {
        Self {
            formula,
            text: Rope::default(),
            aside: Rope::default(),
            pending: Vec::new(),
            open: Vec::new(),
            spare: None,
            added: 0,
        }
    }

    pub(super) const fn take_added(&mut self) -> usize {
        std::mem::replace(&mut self.added, 0)
    }

    /// Accounts for text that is added to a fragment.
    pub(super) const fn count(&mut self, bytes: usize) {
        self.added += bytes;
    }

    fn rope(&mut self, place: Place) -> &mut Rope {
        match place {
            Place::Open(0) => &mut self.text,
            Place::Open(index) => &mut self.open[index].text,
            Place::Aside => &mut self.aside,
        }
    }

    pub(super) fn put(&mut self, place: Place, text: &[u8]) {
        self.added += text.len();
        self.rope(place).push(text);
    }

    /// Has `write` put text at the end of what is finished.
    pub(super) fn fill(
        &mut self,
        write: impl FnOnce(&mut Vec<u8>) -> Result<(), WriteError>,
    ) -> Result<(), WriteError> {
        let text = self.text.tail();
        let before = text.len();
        write(text)?;
        self.added += text.len() - before;
        Ok(())
    }

    /// Puts text that was added before.
    pub(super) fn put_rope(&mut self, place: Place, text: Rope) {
        self.rope(place).append(text);
    }

    pub(super) const fn semicolon(&self) -> &'static [u8] {
        if self.formula.is_document() {
            b" ;\n    "
        } else {
            b" ; "
        }
    }

    pub(super) fn begin(&mut self, place: Place) {
        if !self.formula.is_document() {
            self.put(place, b" ");
        }
    }

    pub(super) fn end(&mut self, place: Place) {
        self.put(place, self.period());
    }

    pub(super) const fn period(&self) -> &'static [u8] {
        if self.formula.is_document() {
            b" .\n"
        } else {
            b" ."
        }
    }

    /// Finds what `term` stands for, if it is written inline: text that waits,
    /// which it takes, or a part of an open statement.
    pub(super) fn resolve(
        &mut self,
        term: &Term<'_>,
        operand: &mut Operand,
    ) -> Result<(), WriteError> {
        operand.clear();
        if !matches!(term, Term::Formula(_) | Term::BlankNode(_)) {
            return Ok(());
        }
        let waiting = self
            .pending
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, fragment)| fragment.is_complete())
            .find(|(_, fragment)| fragment.term.is(term));
        if let Some((index, _)) = waiting {
            let fragment = self.pending.remove(index);
            operand.set_inline(Some(fragment.term), Some(fragment.text));
            return Ok(());
        }
        let used = self.open.iter().rev().find_map(|statement| {
            [&statement.hub, &statement.predicate]
                .into_iter()
                .filter_map(|part| part.inline.as_ref())
                .find(|inline| inline.is(term))
        });
        if let (Term::Formula(id), None) = (term, used) {
            return Err(WriteError::UnavailableFormula(*id));
        }
        operand.set_inline(used.cloned(), None);
        Ok(())
    }

    /// An open statement to fill, number `index`.
    pub(super) fn open_statement(&mut self) -> usize {
        self.open.push(self.spare.take().unwrap_or_default());
        self.open.len() - 1
    }

    /// Ends the open statements from number `count` on.
    pub(super) fn close(&mut self, count: usize) {
        while self.open.len() > count {
            let index = self.open.len() - 1;
            self.end(Place::Open(index));
            if let Some(mut last) = self.open.pop() {
                let text = std::mem::take(&mut last.text);
                self.aside.append(text);
                self.spare = Some(last);
            }
        }
        if self.open.is_empty() && !self.aside.is_empty() {
            self.text.append(std::mem::take(&mut self.aside));
        }
    }

    /// Writes the terms that no statement used as statements of their own,
    /// which state nothing but keep a formula or list.
    pub(super) fn flush_pending(&mut self, place: Place) -> Result<(), WriteError> {
        for fragment in std::mem::take(&mut self.pending) {
            if !fragment.is_complete() {
                return Err(WriteError::Incomplete);
            }
            self.begin(place);
            self.put_rope(place, fragment.text);
            self.end(place);
        }
        Ok(())
    }

    /// Ends all statements.
    pub(super) fn finish(&mut self) -> Result<(), WriteError> {
        self.close(0);
        self.flush_pending(Place::Open(0))
    }

    /// The formula as a term, once it is finished.
    pub(super) fn into_fragment(mut self) -> Fragment {
        let mut text = Rope::default();
        text.push(b"{");
        text.append(std::mem::take(&mut self.text));
        text.push(b" }");
        Fragment::complete(Inline::Formula(self.formula), text)
    }
}
