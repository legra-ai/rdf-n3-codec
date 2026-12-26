//! Random documents.

use super::random::Random;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Triple {
    Term,
    Reified,
}

/// Random N3 with everything that a statement may contain.
pub struct Document {
    random: Random,
    pub text: String,
}

impl Document {
    /// Statements with the prefixes that `header` declares: ``, `a` and `b`.
    pub fn new(seed: u64, header: &str, statements: usize) -> Self {
        let mut document = Self {
            random: Random::new(seed),
            text: header.to_owned(),
        };
        document.statements(statements, 3);
        document
    }

    fn statements(&mut self, count: usize, depth: usize) {
        for _ in 0..count {
            self.term(depth);
            for separator in [" ", " ; ", " ; "] {
                self.text.push_str(separator);
                self.verb(depth);
                self.term(depth);
                self.annotations(depth);
                if self.random.below(3) == 0 {
                    self.text.push_str(" , ");
                    self.term(depth);
                    self.annotations(depth);
                }
                if self.random.below(2) == 0 {
                    break;
                }
            }
            self.text.push_str(" .\n");
        }
    }

    fn verb(&mut self, depth: usize) {
        match self.random.below(8) {
            0 => self.text.push('a'),
            1 => self.text.push_str("=>"),
            2 => {
                self.text.push_str("is ");
                self.term(depth);
                self.text.push_str(" of");
            }
            3 => self.term(depth),
            _ => self
                .text
                .push_str(["a:p", "b:q", "<urn:p>"][self.random.below(3)]),
        }
        self.text.push(' ');
    }

    fn term(&mut self, depth: usize) {
        const PLAIN: [&str; 13] = [
            ":x",
            ":y",
            "a:x",
            "b:x",
            "<urn:o>",
            "_:n",
            "?v",
            "1",
            "true",
            "\"a\\\"b\"",
            "\"é\"@en",
            "\"é\"@ar--rtl",
            "\"1\"^^a:t",
        ];
        match self.random.below(if depth == 0 { 6 } else { 11 }) {
            6 => {
                self.text.push_str("{ ");
                let count = self.random.below(3);
                self.statements(count, depth - 1);
                self.text.push_str(" }");
            }
            7 => {
                self.text.push_str("( ");
                for _ in 0..self.random.below(3) {
                    self.term(depth - 1);
                    self.text.push(' ');
                }
                self.text.push(')');
            }
            8 => {
                self.text.push_str("[ :p ");
                self.term(depth - 1);
                self.text.push_str(" ]");
            }
            9 => self.triple(Triple::Term, depth - 1),
            10 => self.triple(Triple::Reified, depth - 1),
            _ => self.text.push_str(self.random.pick(&PLAIN)),
        }
    }

    /// `<<( … )>>` or `<< … >>`, whose terms make no statements but reified
    /// triples.
    fn triple(&mut self, triple: Triple, depth: usize) {
        self.text.push_str(match triple {
            Triple::Term => "<<( ",
            Triple::Reified => "<< ",
        });
        for _ in 0..3 {
            match self.random.below(if depth == 0 { 4 } else { 6 }) {
                0 => self.text.push_str("[ ]"),
                4 => self.triple(Triple::Term, depth - 1),
                5 => self.triple(triple, depth - 1),
                _ => self.term(0),
            }
            self.text.push(' ');
        }
        if triple == Triple::Reified {
            self.reifier();
            self.text.push_str(" >>");
        } else {
            self.text.push_str(")>>");
        }
    }

    fn reifier(&mut self) {
        self.text
            .push_str(["", "~", "~ :r", "~ _:r", "~ ?r", "~ [ ]"][self.random.below(6)]);
    }

    /// What may follow an object.
    fn annotations(&mut self, depth: usize) {
        while depth > 0 && self.random.below(4) == 0 {
            self.text.push(' ');
            self.reifier();
            if self.random.below(2) == 0 {
                self.text.push_str(" {| ");
                self.verb(depth - 1);
                self.term(depth - 1);
                self.annotations(depth - 1);
                self.text.push_str(" |}");
            }
        }
    }
}
