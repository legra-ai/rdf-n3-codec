//! Prefixed names, and statements that go on with the one before: compared
//! with a plain model over random statements.

mod support;

use iri_namespace::{Abbreviation, NameSyntax, PrefixLabel, PrefixMap, RedeclarationPolicy};
use iri_rfc3987::Iri;
use rdf_n3_codec::{
    BlankNodeView, DatatypeOrigin, FormulaId, IriView, Item, LiteralView, N3Writer, Statement,
    Term, VariableKind, VariableView,
};
use support::{WRITE_LIMITS, iri, random::Random};

/// Some extend others, and there are more than the writer looks through.
const NAMESPACES: [&str; 12] = [
    "http://e.org/",
    "http://e.org/a/",
    "http://e.org/a/b#",
    "http://e.org/a/b#c",
    "urn:x:",
    "urn:x:y:",
    "http://f.org/v#",
    "http://g.org/v#",
    "http://h.org/v#",
    "http://i.org/v#",
    "http://j.org/v#",
    "http://k.org/v#",
];
const LOCALS: [&str; 12] = [
    "", "a", "b-c", "-d", "1", "x.y", "x.", "p/q", "b?c", "é", "_", "%41~",
];

/// What the writer has to write, told without any memory of earlier names.
#[derive(Default)]
struct Model {
    prefixes: PrefixMap,
    text: String,
    open: Option<[String; 2]>,
}

impl Model {
    fn iri(&self, iri: &str) -> String {
        match self.prefixes.abbreviate_str(iri, NameSyntax::Turtle) {
            Abbreviation::Prefixed { prefix, local } => {
                format!("{}:{}", prefix.as_str(), local.as_str())
            }
            _ => format!("<{iri}>"),
        }
    }

    fn end(&mut self) {
        if self.open.take().is_some() {
            self.text.push_str(" .\n");
        }
    }

    fn prefix(&mut self, label: &str, namespace: &Iri<String>) {
        self.end();
        let declared = PrefixLabel::try_new(label.to_owned()).unwrap();
        self.prefixes.declare(declared, namespace.clone()).unwrap();
        self.text
            .push_str(&format!("@prefix {label}: <{}> .\n", namespace.as_str()));
    }

    fn statement(&mut self, [subject, predicate, object]: [String; 3]) {
        let join = match &self.open {
            Some([s, p]) if *s == subject && *p == predicate => " , ".to_owned(),
            Some([s, _]) if *s == subject => format!(" ;\n    {predicate} "),
            _ => {
                self.end();
                format!("{subject} {predicate} ")
            }
        };
        self.text.extend([join, object]);
        self.open = Some([subject, predicate]);
    }
}

/// A term's parts, and its spelling.
enum Made {
    Iri(Iri<String>),
    Blank(&'static str),
    Quick(&'static str),
    Text(&'static str, Option<Iri<String>>),
}

impl Made {
    fn iri(random: &mut Random) -> Self {
        let (namespace, local) = (random.pick(&NAMESPACES), random.pick(&LOCALS));
        Self::Iri(iri(&format!("{namespace}{local}")))
    }

    fn node(random: &mut Random) -> Self {
        match random.below(6) {
            0 => Self::Blank(random.pick(&["a", "b", "b1"])),
            1 => Self::Quick(random.pick(&["a", "b"])),
            _ => Self::iri(random),
        }
    }

    fn object(random: &mut Random) -> Self {
        match (random.below(8), Self::iri(random)) {
            (0, _) => Self::Text(random.pick(&["", "a", "é"]), None),
            (1, Self::Iri(datatype)) => Self::Text("1", Some(datatype)),
            _ => Self::node(random),
        }
    }

    fn term<'a>(&'a self, string: &'a Iri<String>, vouched: bool) -> Term<'a> {
        let view = |iri: &'a Iri<String>| match vouched {
            true => IriView::new_unchecked(iri.as_str()),
            false => iri.into(),
        };
        match self {
            Self::Iri(iri) => Term::Iri(view(iri)),
            Self::Blank(label) => Term::BlankNode(BlankNodeView::new(FormulaId::DOCUMENT, label)),
            Self::Quick(name) => Term::Variable(VariableView::new(
                VariableKind::Quick,
                name,
                FormulaId::DOCUMENT,
            )),
            Self::Text(text, None) => Term::Literal(LiteralView::typed(
                text,
                view(string),
                DatatypeOrigin::Implied,
            )),
            Self::Text(text, Some(datatype)) => Term::Literal(LiteralView::typed(
                text,
                view(datatype),
                DatatypeOrigin::Written,
            )),
        }
    }

    fn spelled(&self, model: &Model) -> String {
        match self {
            Self::Iri(iri) => model.iri(iri.as_str()),
            Self::Blank(label) => format!("_:{label}"),
            Self::Quick(name) => format!("?{name}"),
            Self::Text(text, None) => format!("\"{text}\""),
            Self::Text(text, Some(datatype)) => {
                format!("\"{text}\"^^{}", model.iri(datatype.as_str()))
            }
        }
    }
}

#[tokio::test]
async fn names_and_groups_are_those_of_a_plain_model() {
    let string = iri(rdf_structural_model::XSD_STRING);
    for seed in 0..200 {
        let mut random = Random::new(seed);
        let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
        let mut model = Model {
            prefixes: PrefixMap::new(RedeclarationPolicy::Replace),
            ..Model::default()
        };
        let (mut subject, mut predicate) = (Made::node(&mut random), Made::iri(&mut random));
        for _ in 0..200 {
            if random.below(20) == 0 {
                let label = random.pick(&["", "a", "b", "c", "d", "e", "f", "g", "h", "i"]);
                let namespace = iri(random.pick(&NAMESPACES));
                let prefix = PrefixLabel::try_new(label).unwrap();
                writer.write_prefix(&prefix, &namespace).await.unwrap();
                model.prefix(label, &namespace);
            }
            if random.below(4) == 0 {
                subject = Made::node(&mut random);
            }
            if random.below(2) == 0 {
                predicate = Made::iri(&mut random);
            }
            let made = [&subject, &predicate, &Made::object(&mut random)];
            model.statement(made.map(|term| term.spelled(&model)));
            let vouched = random.below(2) == 0;
            let [s, p, o] = made.map(|term| term.term(&string, vouched));
            let item = Item::Statement(Statement::new(s, p, o));
            writer.write_item(&item).await.unwrap();
        }
        model.end();
        let text = String::from_utf8(writer.finish().await.unwrap()).unwrap();
        assert_eq!(text, model.text, "seed {seed}");
    }
}

/// The writer copies what the caller vouches for, also if it is no IRI.
#[tokio::test]
async fn vouched_text_is_copied() {
    let view = IriView::new_unchecked("no iri");
    let item = Item::Statement(Statement::new(
        Term::Iri(view),
        Term::Iri(view),
        Term::Iri(view),
    ));
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    writer.write_item(&item).await.unwrap();
    let text = writer.finish().await.unwrap();
    assert_eq!(text, b"<no iri> <no iri> <no iri> .\n");
    assert_eq!(view, IriView::new_unchecked("no iri"));
    let known = iri("urn:a");
    let vouched = IriView::new_unchecked("urn:a");
    assert_eq!(vouched, IriView::from(&known));
    assert_eq!(vouched.to_iri(), known);
}

/// Declarations are spelled `@prefix … .`, never `PREFIX`, although N3 allows
/// both: the N3 reader of RDFLib 7.6.0 refuses `PREFIX`. A base, if the writer
/// ever gets one, has to be `@base … .` for the same reason.
#[tokio::test]
async fn declarations_have_the_spelling_that_all_readers_accept() {
    let namespace = iri("urn:e:");
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    for label in ["", "ex"] {
        let label = PrefixLabel::try_new(label).unwrap();
        writer.write_prefix(&label, &namespace).await.unwrap();
    }
    assert_eq!(
        String::from_utf8(writer.finish().await.unwrap()).unwrap(),
        "@prefix : <urn:e:> .\n@prefix ex: <urn:e:> .\n"
    );
}
