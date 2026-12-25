//! How terms are spelled.

use iri_namespace::{
    Abbreviation, LocalGrammar, NameProduction, NameSyntax, PrefixLabel, PrefixMap, PrefixSyntax,
    RedeclarationPolicy,
};
use iri_rfc3987::Iri;
use rdf_structural_model::{DatatypeOrigin, RDF_DIR_LANG_STRING, RDF_LANG_STRING};

use super::WriteError;
use crate::{
    item::Quantifier,
    options::WriteLimits,
    quantifiers::Quantifiers,
    read::NumberToken,
    term::{BlankNodeView, FormulaId, IriView, LiteralView, Term, VariableKind, VariableView},
    vocabulary::Vocabulary,
};

/// Where a term stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Role {
    /// A subject, an object, or a member of a list.
    Node,
    /// A predicate right after its subject, where symbols are allowed.
    Verb,
    /// A predicate between `is` and `of`.
    Inverse,
}

/// The names in force.
#[derive(Debug)]
pub(super) struct Spelling {
    prefixes: PrefixMap,
    prefix_limit: usize,
    held_limit: usize,
    pub(super) quantifiers: Quantifiers,
}

impl Spelling {
    /// N3 has the prefixed names of Turtle.
    const SYNTAX: NameSyntax = NameSyntax::Turtle;

    pub(super) fn new(limits: WriteLimits, quantifiers: usize) -> Self {
        let held_limit = limits.held_bytes.get();
        Self {
            prefixes: PrefixMap::new(RedeclarationPolicy::Replace),
            prefix_limit: limits.prefixes,
            held_limit,
            quantifiers: Quantifiers::new(quantifiers, held_limit),
        }
    }

    /// Declares a prefix, and appends the declaration to `text`.
    pub(super) fn declare_prefix<T: AsRef<str>>(
        &mut self,
        label: &PrefixLabel<T>,
        namespace: &Iri<String>,
        text: &mut String,
    ) -> Result<(), WriteError> {
        let invalid = || WriteError::Prefix(label.as_str().into());
        if !Self::SYNTAX.accepts_prefix(label) {
            return Err(invalid());
        }
        if self.prefixes.len() >= self.prefix_limit && self.prefixes.get(label.as_str()).is_none() {
            return Err(WriteError::PrefixLimit {
                limit: self.prefix_limit,
            });
        }
        self.prefixes
            .declare(label.to_owned_label(), namespace.clone())
            .map_err(|_| invalid())?;
        text.push_str(&PrefixSyntax::Turtle.format_declaration(label.as_str(), namespace.as_str()));
        Ok(())
    }

    /// Declares a variable, and appends the declaration to `text`.
    pub(super) fn declare_variable(
        &mut self,
        quantifier: &Quantifier<'_>,
        text: &mut String,
    ) -> Result<(), WriteError> {
        let variable = quantifier.variable;
        let (name, kind) = (variable.name(), variable.kind());
        text.push_str(match kind {
            VariableKind::Universal => "@forAll ",
            VariableKind::Existential => "@forSome ",
            VariableKind::Quick => return Err(WriteError::UndeclaredVariable(name.into())),
        });
        if Iri::parse(name).is_err() {
            return Err(WriteError::VariableName(name.into()));
        }
        self.quantifiers.declare(name, kind, variable.scope())?;
        self.iri(name, text);
        Ok(())
    }

    /// Appends `term`, which stands in `formula`. A formula has no spelling.
    pub(super) fn term(
        &self,
        term: &Term<'_>,
        role: Role,
        formula: FormulaId,
        text: &mut String,
    ) -> Result<(), WriteError> {
        match term {
            Term::Iri(iri) => self.named(*iri, role, text),
            Term::BlankNode(node) => Self::blank_node(*node, formula, text),
            Term::Literal(literal) => self.literal(*literal, text),
            Term::Variable(variable) => self.variable(*variable, text),
            Term::Formula(formula) => Err(WriteError::UnavailableFormula(*formula)),
        }
    }

    fn named(&self, iri: IriView<'_>, role: Role, text: &mut String) -> Result<(), WriteError> {
        let iri = iri.as_str();
        if self.quantifiers.get(iri).is_some() {
            return Err(WriteError::QuantifiedIri(iri.into()));
        }
        let symbol = match role {
            Role::Node if iri == Vocabulary::Nil.as_str() => Some("()"),
            Role::Verb => [
                (Vocabulary::Type, "a"),
                (Vocabulary::SameAs, "="),
                (Vocabulary::Implies, "=>"),
            ]
            .into_iter()
            .find_map(|(verb, symbol)| (iri == verb.as_str()).then_some(symbol)),
            Role::Node | Role::Inverse => None,
        };
        match symbol {
            Some(symbol) => text.push_str(symbol),
            None => self.iri(iri, text),
        }
        Ok(())
    }

    /// Appends a prefixed name if there is one, and `<…>` otherwise.
    fn iri(&self, iri: &str, text: &mut String) {
        if let Abbreviation::Prefixed { prefix, local } =
            self.prefixes.abbreviate_str(iri, Self::SYNTAX)
        {
            text.extend([prefix.as_str(), ":", local.as_str()]);
        } else {
            text.extend(["<", iri, ">"]);
        }
    }

    /// Appends the label. A node without one gets `a` and its number, and the
    /// document's own labels of that form get another `a`, so that no two
    /// nodes become one.
    fn blank_node(
        node: BlankNodeView<'_>,
        formula: FormulaId,
        text: &mut String,
    ) -> Result<(), WriteError> {
        let label = node.label();
        if node.formula() != formula {
            return Err(WriteError::OtherBlankNode {
                label: label.into(),
            });
        }
        let digits =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        text.push_str("_:");
        if let Some(number) = label.strip_prefix(BlankNodeView::ANONYMOUS) {
            if !digits(number) {
                return Err(WriteError::BlankNodeLabel(label.into()));
            }
            text.extend(["a", number]);
            return Ok(());
        }
        let scan = NameProduction::PnLocalSparql10.scan(label.as_bytes());
        if scan.is_empty() || scan.length() != label.len() {
            return Err(WriteError::BlankNodeLabel(label.into()));
        }
        if label.starts_with('a') && digits(label.trim_start_matches('a')) {
            text.push('a');
        }
        text.push_str(label);
        Ok(())
    }

    fn variable(&self, variable: VariableView<'_>, text: &mut String) -> Result<(), WriteError> {
        let name = variable.name();
        if variable.kind() == VariableKind::Quick {
            return match LocalGrammar::PnLocal.escape(name) {
                Ok(local) if !name.is_empty() && variable.scope().is_document() => {
                    text.extend(["?", local.as_str()]);
                    Ok(())
                }
                _ => Err(WriteError::VariableName(name.into())),
            };
        }
        if self.quantifiers.get(name) != Some((variable.kind(), variable.scope())) {
            return Err(WriteError::UndeclaredVariable(name.into()));
        }
        self.iri(name, text);
        Ok(())
    }

    /// Appends a number or Boolean without quotes if its datatype is implied
    /// and the lexical form implies it.
    fn literal(&self, literal: LiteralView<'_>, text: &mut String) -> Result<(), WriteError> {
        let (lexical, datatype) = (literal.lexical(), literal.datatype().as_str());
        if lexical.len() > self.held_limit {
            return Err(WriteError::HeldTextLimit {
                limit: self.held_limit,
            });
        }
        if let Some(language) = literal.language() {
            Self::quoted(lexical, text);
            text.extend(["@", language.as_str()]);
            return Ok(());
        }
        if [RDF_LANG_STRING, RDF_DIR_LANG_STRING].contains(&datatype) {
            return Err(WriteError::MissingLanguage);
        }
        let implied = literal.datatype_origin() == DatatypeOrigin::Implied;
        if implied && Self::implies(lexical).is_some_and(|implied| implied.as_str() == datatype) {
            text.push_str(lexical);
            return Ok(());
        }
        Self::quoted(lexical, text);
        if !implied || datatype != Vocabulary::String.as_str() {
            text.push_str("^^");
            self.iri(datatype, text);
        }
        Ok(())
    }

    /// The datatype of `lexical` as a token without quotes.
    fn implies(lexical: &str) -> Option<Vocabulary> {
        match lexical {
            "true" | "false" => Some(Vocabulary::Boolean),
            _ => NumberToken::datatype(lexical),
        }
    }

    fn quoted(lexical: &str, text: &mut String) {
        text.push('"');
        let mut rest = lexical;
        while let Some((at, escape)) = rest
            .bytes()
            .enumerate()
            .find_map(|(at, byte)| Some((at, Self::escape(byte)?)))
        {
            text.extend([&rest[..at], escape]);
            rest = &rest[at + 1..];
        }
        text.extend([rest, "\""]);
    }

    const fn escape(byte: u8) -> Option<&'static str> {
        Some(match byte {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0x08 => "\\b",
            0x0c => "\\f",
            _ => return None,
        })
    }
}
