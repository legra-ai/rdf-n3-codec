//! How terms are spelled.

use iri_namespace::{
    Abbreviator, IriPlace, LocalGrammar, NameProduction, NameSyntax, PrefixBinding, PrefixLabel,
    PrefixMap, PrefixSyntax, RedeclarationPolicy,
};
use iri_rfc3987::Iri;
use rdf_structural_model::{DatatypeOrigin, RDF_DIR_LANG_STRING, RDF_LANG_STRING};

use super::{WriteError, quoted::Quoted, text_eq::TextEq as _};
use crate::{
    item::Quantifier,
    options::{Dialect, WriteLimits},
    quantifiers::Quantifiers,
    read::NumberToken,
    term::{
        BlankNodeView, FormulaId, IriView, LiteralView, Term, TripleView, VariableKind,
        VariableView,
    },
    vocabulary::Vocabulary,
};

/// Where a term stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Role {
    Subject,
    /// An object, or a member of a list.
    Object,
    /// A predicate right after its subject, where symbols are allowed.
    Verb,
    /// A predicate between `is` and `of`.
    Inverse,
    /// The subject or object in a triple term, or a reifier. `()` is a list, and
    /// cannot stand there.
    Part,
}

impl Role {
    #[inline(always)]
    const fn place(self) -> IriPlace {
        match self {
            Self::Subject => IriPlace::Subject,
            Self::Object | Self::Part => IriPlace::Object,
            Self::Verb | Self::Inverse => IriPlace::Predicate,
        }
    }
}

/// The names in force.
#[derive(Debug)]
pub(super) struct Spelling {
    names: Abbreviator,
    prefix_limit: usize,
    held_limit: usize,
    dialect: Dialect,
    pub(super) quantifiers: Quantifiers,
}

impl Spelling {
    /// N3 has the prefixed names of Turtle.
    const SYNTAX: NameSyntax = NameSyntax::Turtle;

    pub(super) fn new(limits: WriteLimits, quantifiers: usize) -> Self {
        let held_limit = limits.held_bytes.get();
        Self {
            names: Abbreviator::new(PrefixMap::new(RedeclarationPolicy::Replace), Self::SYNTAX),
            prefix_limit: limits.prefixes,
            held_limit,
            dialect: Dialect::default(),
            quantifiers: Quantifiers::new(quantifiers, held_limit),
        }
    }

    pub(super) const fn set_dialect(&mut self, dialect: Dialect) {
        self.dialect = dialect;
    }

    /// Refuses `syntax`, which is not in the current grammar, if the caller
    /// wants no other.
    pub(super) fn allow(&self, syntax: &'static str) -> Result<(), WriteError> {
        match self.dialect {
            Dialect::Extended => Ok(()),
            Dialect::Current => Err(WriteError::Unsupported(syntax)),
        }
    }

    /// Declares a prefix, and appends the declaration to `text`.
    pub(super) fn declare_prefix<T: AsRef<str>>(
        &mut self,
        label: &PrefixLabel<T>,
        namespace: &Iri<String>,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        let invalid = || WriteError::Prefix(label.as_str().into());
        if !Self::SYNTAX.accepts_prefix(label) {
            return Err(invalid());
        }
        let prefixes = self.names.prefixes();
        if prefixes.len() >= self.prefix_limit && prefixes.get(label.as_str()).is_none() {
            return Err(WriteError::PrefixLimit {
                limit: self.prefix_limit,
            });
        }
        self.names
            .declare_binding(PrefixBinding::new(
                label.to_owned_label(),
                namespace.clone(),
            ))
            .map_err(|_| invalid())?;
        let declaration =
            PrefixSyntax::Turtle.format_declaration(label.as_str(), namespace.as_str());
        text.extend_from_slice(declaration.as_bytes());
        text.push(b'\n');
        Ok(())
    }

    /// Takes over prefixes that the document declares elsewhere, as far as N3
    /// and the limit allow.
    pub(super) fn know_prefixes(&mut self, known: &PrefixMap) {
        let limit = self.prefix_limit;
        for binding in known.iter() {
            let label = binding.label();
            let prefixes = self.names.prefixes();
            let room = prefixes.len() < limit || prefixes.get(label.as_str()).is_some();
            if room && Self::SYNTAX.accepts_prefix(label) {
                // A map that replaces refuses no prefix.
                let _ = self.names.declare_binding(binding.clone());
            }
        }
    }

    /// Declares a variable, and appends the declaration to `text`.
    pub(super) fn declare_variable(
        &mut self,
        quantifier: &Quantifier<'_>,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        let variable = quantifier.variable;
        let (name, kind) = (variable.name(), variable.kind());
        let keyword = match kind {
            VariableKind::Universal => "@forAll",
            VariableKind::Existential => "@forSome",
            VariableKind::Quick => return Err(WriteError::UndeclaredVariable(name.into())),
        };
        self.allow(keyword)?;
        text.extend_from_slice(keyword.as_bytes());
        text.push(b' ');
        if Iri::parse(name).is_err() {
            return Err(WriteError::VariableName(name.into()));
        }
        self.quantifiers.declare(name, kind, variable.scope())?;
        self.write_iri(name, IriPlace::Object, text);
        Ok(())
    }

    /// Appends `term`, which stands in `formula`. A formula has no spelling.
    ///
    /// This is for the statements that most documents have.
    #[inline(always)]
    pub(super) fn plain_term(
        &mut self,
        term: &Term<'_>,
        role: Role,
        formula: FormulaId,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        match term {
            Term::Iri(iri) => self.iri(*iri, role, text),
            Term::BlankNode(node) => Self::blank_node(*node, formula, text),
            Term::Literal(literal) => self.literal(*literal, text),
            Term::Variable(variable) => self.variable(*variable, role, text),
            Term::Formula(formula) => Err(WriteError::UnavailableFormula(*formula)),
            Term::Triple(triple) => self.triple(*triple, formula, 1, text),
        }
    }

    /// The same for all others.
    #[inline(never)]
    pub(super) fn term(
        &mut self,
        term: &Term<'_>,
        role: Role,
        formula: FormulaId,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        self.plain_term(term, role, formula, text)
    }

    /// Appends `triple`, which stands in `levels - 1` others.
    #[cold]
    fn triple(
        &mut self,
        triple: TripleView<'_>,
        formula: FormulaId,
        levels: usize,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        self.allow("RDF 1.2 triple terms")?;
        Self::check_levels(levels)?;
        let start = text.len();
        text.extend_from_slice(b"<<(");
        for (term, role) in triple
            .terms()
            .iter()
            .zip([Role::Part, Role::Verb, Role::Part])
        {
            text.push(b' ');
            match term {
                Term::Triple(inner) => self.triple(*inner, formula, levels + 1, text)?,
                _ => self.term(term, role, formula, text)?,
            }
            if text.len() - start > self.held_limit {
                return Err(WriteError::HeldTextLimit {
                    limit: self.held_limit,
                });
            }
        }
        text.extend_from_slice(b" )>>");
        Ok(())
    }

    pub(super) const fn check_levels(levels: usize) -> Result<(), WriteError> {
        if levels > TripleView::DEEPEST {
            return Err(WriteError::NestingLimit {
                limit: TripleView::DEEPEST,
            });
        }
        Ok(())
    }

    #[inline(always)]
    fn iri(&mut self, iri: IriView<'_>, role: Role, text: &mut Vec<u8>) -> Result<(), WriteError> {
        let iri = iri.as_str();
        if self.quantifiers.get(iri).is_some() {
            return Err(WriteError::QuantifiedIri(iri.into()));
        }
        match Self::symbol(iri, role) {
            Some(symbol) => text.extend_from_slice(symbol),
            None => self.write_iri(iri, role.place(), text),
        }
        Ok(())
    }

    /// Appends the prefixed name of `iri`, or `<…>` if it has none.
    #[inline(always)]
    fn write_iri(&mut self, iri: &str, place: IriPlace, text: &mut Vec<u8>) {
        if self.names.prefixes().is_empty() || !self.write_name(iri, place, text) {
            text.push(b'<');
            text.extend_from_slice(iri.as_bytes());
            text.push(b'>');
        }
    }

    /// Appends the prefixed name of `iri`, or says that it has none. In one
    /// place, as the search is long.
    fn write_name(&mut self, iri: &str, place: IriPlace, text: &mut Vec<u8>) -> bool {
        self.names.append_name(iri, place, text)
    }

    /// The symbol that stands for `iri` in this place.
    #[inline(always)]
    fn symbol(iri: &str, role: Role) -> Option<&'static [u8]> {
        match role {
            Role::Subject | Role::Object => iri.text_eq(Vocabulary::Nil.as_str()).then_some(b"()"),
            Role::Verb if iri.text_eq(Vocabulary::Type.as_str()) => Some(b"a"),
            Role::Verb if iri.text_eq(Vocabulary::SameAs.as_str()) => Some(b"="),
            Role::Verb if iri.text_eq(Vocabulary::Implies.as_str()) => Some(b"=>"),
            Role::Verb | Role::Inverse | Role::Part => None,
        }
    }

    /// Appends the label. A node without one gets `a` and its number, and the
    /// document's own labels of that form get another `a`, so that no two
    /// nodes become one.
    fn blank_node(
        node: BlankNodeView<'_>,
        formula: FormulaId,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        let label = node.label();
        if node.formula() != formula {
            return Err(WriteError::OtherBlankNode {
                label: label.into(),
            });
        }
        let digits =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        text.extend_from_slice(b"_:");
        if let Some(number) = label.strip_prefix(BlankNodeView::ANONYMOUS) {
            if !digits(number) {
                return Err(WriteError::BlankNodeLabel(label.into()));
            }
            text.push(b'a');
            text.extend_from_slice(number.as_bytes());
            return Ok(());
        }
        let scan = NameProduction::PnLocalSparql10.scan(label.as_bytes());
        if scan.is_empty() || scan.length() != label.len() {
            return Err(WriteError::BlankNodeLabel(label.into()));
        }
        if label.starts_with('a') && digits(label.trim_start_matches('a')) {
            text.push(b'a');
        }
        text.extend_from_slice(label.as_bytes());
        Ok(())
    }

    fn variable(
        &mut self,
        variable: VariableView<'_>,
        role: Role,
        text: &mut Vec<u8>,
    ) -> Result<(), WriteError> {
        let name = variable.name();
        if variable.kind() == VariableKind::Quick {
            return match LocalGrammar::PnLocal.escape(name) {
                Ok(local) if !name.is_empty() && variable.scope().is_document() => {
                    text.push(b'?');
                    text.extend_from_slice(local.as_str().as_bytes());
                    Ok(())
                }
                _ => Err(WriteError::VariableName(name.into())),
            };
        }
        if self.quantifiers.get(name) != Some((variable.kind(), variable.scope())) {
            return Err(WriteError::UndeclaredVariable(name.into()));
        }
        self.write_iri(name, role.place(), text);
        Ok(())
    }

    /// Appends a number or Boolean without quotes if its datatype is implied
    /// and the lexical form implies it.
    #[inline(always)]
    fn literal(&mut self, literal: LiteralView<'_>, text: &mut Vec<u8>) -> Result<(), WriteError> {
        let (lexical, datatype) = (literal.lexical(), literal.datatype().as_str());
        if lexical.len() > self.held_limit {
            return Err(WriteError::HeldTextLimit {
                limit: self.held_limit,
            });
        }
        if let Some(language) = literal.language() {
            Quoted(lexical).write(text);
            text.push(b'@');
            text.extend_from_slice(language.as_str().as_bytes());
            if let Some(direction) = literal.direction() {
                self.allow("RDF 1.2 base directions")?;
                text.extend_from_slice(b"--");
                text.extend_from_slice(direction.as_str().as_bytes());
            }
            return Ok(());
        }
        let implied = literal.datatype_origin() == DatatypeOrigin::Implied;
        let string = datatype.text_eq(Vocabulary::String.as_str());
        if !string {
            if datatype.text_eq(RDF_LANG_STRING) || datatype.text_eq(RDF_DIR_LANG_STRING) {
                return Err(WriteError::MissingLanguage);
            }
            if implied && Self::implies(lexical).is_some_and(|implied| implied.as_str() == datatype)
            {
                text.extend_from_slice(lexical.as_bytes());
                return Ok(());
            }
        }
        Quoted(lexical).write(text);
        if !(implied && string) {
            text.extend_from_slice(b"^^");
            self.write_iri(datatype, IriPlace::Datatype, text);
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
}
