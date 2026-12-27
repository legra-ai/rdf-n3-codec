//! Formulas and the statements directly in them.

use super::{
    Emit, Parser,
    core::Step,
    frame::{Role, Structure},
    state::State,
};
use crate::{
    ReadError,
    read::{
        keywords::{Keyword, Word},
        lexeme::Kind,
        terms::Shape,
    },
    term::FormulaId,
};

impl Parser {
    /// The start of a statement or a directive, or the end of the formula.
    #[inline(always)]
    pub(super) fn statement(&mut self, kind: Kind, bytes: &[u8]) -> Result<Step, ReadError> {
        match kind {
            Kind::CloseFormula => return self.end_properties(kind),
            Kind::AtWord => {
                if let Some(keyword) = Keyword::parse(Self::text(&bytes[1..])?)
                    && let Some(step) = self.begin_directive(keyword)?
                {
                    return Ok(step);
                }
            }
            Kind::Word => {
                let word = Self::text(bytes)?;
                if let Word::Keyword(keyword) = self.keywords.meaning(word) {
                    let step = if self.keywords.lists(word) {
                        self.begin_directive(keyword)?
                    } else {
                        self.begin_sparql_directive(keyword)?
                    };
                    if let Some(step) = step {
                        return Ok(step);
                    }
                }
            }
            _ => {}
        }
        if self.outer.is_empty() {
            self.statements += 1;
        }
        self.expect_item(Role::Subject);
        Ok(Step::AGAIN)
    }

    pub(super) fn open_formula(&mut self) -> Result<Step, ReadError> {
        let parent = self.formula;
        self.open(Structure::Formula { parent })?;
        self.last_formula = self.last_formula.next();
        self.formula = self.last_formula;
        self.state = State::Statement;
        Ok(Step {
            consumed: true,
            emit: Some(Emit::FormulaStart {
                formula: self.formula,
                parent,
            }),
        })
    }

    /// `}`: the formula becomes the item on top of the stack.
    pub(super) fn close_formula(&mut self, parent: FormulaId) -> Result<Step, ReadError> {
        let formula = self.formula;
        self.terms.truncate(self.frame.base);
        self.terms.push(Shape::Formula(formula))?;
        self.quantifiers.close(formula);
        self.close();
        self.formula = parent;
        self.state = State::ItemComplete;
        Ok(Step {
            consumed: true,
            emit: Some(Emit::FormulaEnd { formula }),
        })
    }
}
