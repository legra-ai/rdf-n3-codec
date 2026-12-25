//! Names, whose grammar `iri-namespace` owns.

use iri_namespace::NameProduction;

use super::{Scan, Scanner};
use crate::read::lexeme::Kind;

impl Scanner<'_> {
    /// A word, or a prefixed name if a colon follows it.
    pub(super) fn word_or_name(self) -> Scan {
        let scan = NameProduction::PnPrefix.scan(self.bytes);
        if scan.is_open() && !self.end {
            return Self::MORE;
        }
        match scan.length() {
            0 => Scan::expected("an N3 token"),
            length if self.byte(length) == Some(b':') => self.local_name(length),
            length => Scan::token(Kind::Word, length),
        }
    }

    /// The rest of a prefixed name whose colon is at `colon`.
    pub(super) fn local_name(self, colon: usize) -> Scan {
        let scan = NameProduction::PnLocal.scan(&self.bytes[colon + 1..]);
        if scan.is_open() && !self.end {
            return Self::MORE;
        }
        Scan::token(Kind::Name { colon }, colon + 1 + scan.length())
    }

    pub(super) fn blank(self) -> Scan {
        if self.awaits(1) {
            return Self::MORE;
        }
        if self.byte(1) != Some(b':') {
            return Scan::expected("an N3 token");
        }
        self.named(
            2,
            NameProduction::PnLocalSparql10,
            Kind::Blank,
            "a blank node label",
        )
    }

    pub(super) fn quick_variable(self) -> Scan {
        self.named(
            1,
            NameProduction::PnLocal,
            Kind::QuickVariable,
            "a variable name",
        )
    }

    /// `sigil` bytes and a name that must not be empty.
    fn named(
        self,
        sigil: usize,
        production: NameProduction,
        kind: Kind,
        what: &'static str,
    ) -> Scan {
        let scan = production.scan(&self.bytes[sigil..]);
        if scan.is_open() && !self.end {
            Self::MORE
        } else if scan.is_empty() {
            Scan::expected(what)
        } else {
            Scan::token(kind, sigil + scan.length())
        }
    }
}
