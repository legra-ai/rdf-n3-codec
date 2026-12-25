//! What the writer writes, and what it refuses.

mod support;

use std::{
    num::NonZeroUsize,
    pin::Pin,
    task::{Context, Poll},
};

use iri_namespace::PrefixLabel;
use iri_rfc3987::Iri;
use rdf_n3_codec::{
    BlankNodeView, DatatypeOrigin, FormulaId, Item, LiteralView, N3Reader, N3Writer, Quantifier,
    Statement, Term, VariableKind, VariableView, WriteError, WriteLimits,
};
use support::{LIMITS, WRITE_LIMITS, copy, iri};
use tokio::io::AsyncWrite;

const P: &str = "@prefix : <urn:e:> .\n";

/// `body` read and written again, without the declaration of its prefix.
async fn written(body: &str) -> String {
    let document = format!("{P}{body}");
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    let label = PrefixLabel::try_new("").unwrap();
    writer.write_prefix(&label, &iri("urn:e:")).await.unwrap();
    let text = String::from_utf8(copy(&mut reader, writer).await.unwrap()).unwrap();
    text.strip_prefix(P).unwrap().to_owned()
}

/// Checks `body => text`, and that the text stays as it is from then on.
async fn check(cases: &[(&str, &str)]) {
    for (body, text) in cases {
        assert_eq!(written(body).await, *text, "{body}");
        assert_eq!(written(text).await, *text, "{text}");
    }
}

#[tokio::test]
async fn statements_share_subjects_and_predicates() {
    check(&[
        (
            ":a :b :c, :d; :e :f. :a :g :h. :i a :j.",
            ":a :b :c , :d ;\n    :e :f ;\n    :g :h .\n:i a :j .\n",
        ),
        (
            ":a = :b . <urn:x> :b <urn:y>.",
            ":a = :b .\n<urn:x> :b <urn:y> .\n",
        ),
        ("", ""),
    ])
    .await;
}

#[tokio::test]
async fn formulas() {
    check(&[
        (
            "{?x :p ?y. ?y :q ?z} => {?x :r ?z; :s :t}.",
            "{ ?x :p ?y . ?y :q ?z . } => { ?x :r ?z ; :s :t . } .\n",
        ),
        ("{} => {}. {}.", "{ } => { } .\n{ } .\n"),
        (
            ":a :says {:b :says {:c :says {}}}, {:d :e :f}.",
            ":a :says { :b :says { :c :says { } . } . } , { :d :e :f . } .\n",
        ),
        ("{:a :b :c} :d :e, :f; :g {}.", "{ :a :b :c . } :d :e , :f ;\n    :g { } .\n"),
        ("{} is :p of :s, :t; :q :o.", "{ } is :p of :s , :t ;\n    :q :o .\n"),
        ("{} <- :p {:a :b :c}; :q :o.", "{ } is :p of { :a :b :c . } ;\n    :q :o .\n"),
        (":a {} :b, :c; {} :d.", ":a { } :b , :c ;\n    { } :d .\n"),
        (":a is {} of :b, :c.", ":a is { } of :b , :c .\n"),
        ("{} is a of :a. {} is = of :b.", "{ } is <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> of :a .\n{ } is <http://www.w3.org/2002/07/owl#sameAs> of :b .\n"),
    ])
    .await;
}

#[tokio::test]
async fn lists() {
    check(&[
        (
            "(1 (2 :a) {} ()) :p (?x).",
            "( 1 ( 2 :a ) { } () ) :p ( ?x ) .\n",
        ),
        (
            "(?x ?y) :sum ?z; :q (1), (2).",
            "( ?x ?y ) :sum ?z ;\n    :q ( 1 ) , ( 2 ) .\n",
        ),
        ("(1) is :p of :a, (2).", "( 1 ) is :p of :a , ( 2 ) .\n"),
        ("(1). ((2)).", "( 1 ) .\n( ( 2 ) ) .\n"),
        (":a (1) :b, :c.", ":a ( 1 ) :b , :c .\n"),
        ("{(1). () :p ()} :q :r.", "{ ( 1 ) . () :p () . } :q :r .\n"),
    ])
    .await;
}

/// What stands inside a statement that cannot be interrupted comes after it.
#[tokio::test]
async fn property_lists_and_paths_get_labels() {
    assert_eq!(
        written(":s :p [ :q :r ; :t [] ].").await,
        "_:a1 :q :r ;\n    :t _:a2 .\n:s :p _:a1 .\n"
    );
    assert_eq!(
        written("(1) :p :a ; :q [ :r :s ] , [ id :i :j :k ] , :x!:y . :z :z :z .").await,
        "( 1 ) :p :a ;\n    :q _:a2 , :i , _:a3 .\n_:a2 :r :s .\n:i :j :k .\n:x :y _:a3 .\n:z :z :z .\n"
    );
    assert_eq!(
        written(":s {} [ {:a :b :c} :d , :e ] , :f .").await,
        ":s { } _:a1 , :f .\n_:a1 { :a :b :c . } :d , :e .\n"
    );
    assert_eq!(
        written("{ {} :p [ :q {}!:r ] , :b } .").await,
        "{ _:a1 :q _:a2 . { } :r _:a2 . { } :p _:a1 , :b . } .\n"
    );
}

#[tokio::test]
async fn blank_nodes_keep_their_labels_and_stay_apart() {
    check(&[(
        "_:x :p {_:x :p _:a-1}. _:b1 :p _:a.",
        "_:x :p { _:x :p _:a-1 . } .\n_:b1 :p _:a .\n",
    )])
    .await;
    assert_eq!(
        written("[] :p _:a1, _:aa1, _:a.").await,
        "_:a1 :p _:aa1 , _:aaa1 , _:a .\n"
    );
}

#[tokio::test]
async fn literals() {
    check(&[
        (
            "1 :p +1.50, .5, 1e0, true, 1.",
            "1 :p +1.50 , .5 , 1e0 , true , 1 .\n",
        ),
        (
            r#":a :p "1"^^<http://www.w3.org/2001/XMLSchema#integer>."#,
            ":a :p \"1\"^^<http://www.w3.org/2001/XMLSchema#integer> .\n",
        ),
        (
            r#""a\"\\\n\r\t\b\f'é"@en-GB :p ""^^:d, """x"y"""."#,
            "\"a\\\"\\\\\\n\\r\\t\\b\\f'é\"@en-GB :p \"\"^^:d , \"x\\\"y\" .\n",
        ),
    ])
    .await;
}

#[tokio::test]
async fn variables_and_names() {
    check(&[
        (
            "@forAll :x, :y. {@forSome :x. :x :p :y} => {:x :p ?x}. ?a-1 :p :a\\,b.",
            "@forAll :x .\n@forAll :y .\n{ @forSome :x . :x :p :y . } => { :x :p ?x . } .\n?a-1 :p :a\\,b .\n",
        ),
        ("{} :p :a. @forAll :a. {} :p :a.", "{ } :p :a .\n@forAll :a .\n{ } :p :a .\n"),
    ])
    .await;
}

struct Make {
    a: Iri<String>,
    first: Iri<String>,
    rest: Iri<String>,
}

const ONE: FormulaId = FormulaId::new(1);

impl Make {
    fn new() -> Self {
        const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
        Self {
            a: iri("urn:a"),
            first: iri(&format!("{RDF}first")),
            rest: iri(&format!("{RDF}rest")),
        }
    }

    fn a(&self) -> Term<'_> {
        Term::Iri((&self.a).into())
    }

    /// `term <urn:a> <urn:a>`.
    fn about<'a>(&'a self, term: Term<'a>) -> Item<'a> {
        Item::Statement(Statement::new(term, self.a(), self.a()))
    }
}

/// The error of the last of `items`.
async fn refused(items: &[Item<'_>]) -> WriteError {
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    let (last, before) = items.split_last().unwrap();
    for item in before {
        writer.write_item(item).await.unwrap();
    }
    let error = writer.write_item(last).await.unwrap_err();
    let stopped = writer.write_item(last).await.unwrap_err();
    assert!(matches!(stopped, WriteError::Stopped), "{stopped:?}");
    assert!(matches!(writer.finish().await, Err(WriteError::Stopped)));
    error
}

#[tokio::test]
async fn what_n3_cannot_say_is_refused() {
    let make = Make::new();
    let start = |formula| Item::FormulaStart {
        formula,
        parent: FormulaId::DOCUMENT,
    };
    let end = Item::FormulaEnd { formula: ONE };
    let blank = |formula, label| Term::BlankNode(BlankNodeView::new(formula, label));
    let variable = |kind, name| VariableView::new(kind, name, FormulaId::DOCUMENT);
    let formula = make.about(Term::Formula(ONE));
    let other = Item::Statement(Statement::new(make.a(), make.a(), Term::Formula(ONE)));

    let error = refused(&[start(ONE), end, formula, make.about(make.a()), formula]).await;
    assert!(
        matches!(error, WriteError::UnavailableFormula(ONE)),
        "{error}"
    );
    let error = refused(&[start(ONE), end, other, other]).await;
    assert!(
        matches!(error, WriteError::UnavailableFormula(ONE)),
        "{error}"
    );
    assert!(matches!(
        refused(&[formula]).await,
        WriteError::UnavailableFormula(_)
    ));
    assert!(matches!(
        refused(&[start(ONE), make.about(make.a())]).await,
        WriteError::OtherFormula(_)
    ));
    assert!(matches!(refused(&[end]).await, WriteError::OtherFormula(_)));
    let document = Item::FormulaEnd {
        formula: FormulaId::DOCUMENT,
    };
    assert!(matches!(
        refused(&[document]).await,
        WriteError::OtherFormula(_)
    ));
    assert!(matches!(
        refused(&[start(ONE), end, start(ONE)]).await,
        WriteError::FormulaOrder(_)
    ));

    assert!(matches!(
        refused(&[make.about(blank(ONE, "x"))]).await,
        WriteError::OtherBlankNode { .. }
    ));
    for label in ["", "a b", "x.", "[]", "[]x", "-x"] {
        let error = refused(&[make.about(blank(FormulaId::DOCUMENT, label))]).await;
        assert!(
            matches!(error, WriteError::BlankNodeLabel(_)),
            "{label}: {error}"
        );
    }

    let quick = |name| make.about(Term::Variable(variable(VariableKind::Quick, name)));
    for name in ["", "a b"] {
        assert!(
            matches!(refused(&[quick(name)]).await, WriteError::VariableName(_)),
            "{name}"
        );
    }
    let universal = variable(VariableKind::Universal, "urn:a");
    let declared = Item::Quantifier(Quantifier {
        variable: universal,
    });
    let error = refused(&[make.about(Term::Variable(universal))]).await;
    assert!(
        matches!(error, WriteError::UndeclaredVariable(_)),
        "{error}"
    );
    let error = refused(&[declared, make.about(make.a())]).await;
    assert!(matches!(error, WriteError::QuantifiedIri(_)), "{error}");

    let lang_string = iri(rdf_structural_model::RDF_LANG_STRING);
    let literal = LiteralView::typed("x", (&lang_string).into(), DatatypeOrigin::Written);
    let error = refused(&[make.about(Term::Literal(literal))]).await;
    assert!(matches!(error, WriteError::MissingLanguage), "{error}");
}

#[tokio::test]
async fn broken_lists_are_refused() {
    let make = Make::new();
    let node = |label| Term::BlankNode(BlankNodeView::new(FormulaId::DOCUMENT, label));
    let (first, rest) = (
        Term::Iri((&make.first).into()),
        Term::Iri((&make.rest).into()),
    );
    let link = |s, p, o| Item::Statement(Statement::new(s, p, o).in_list());
    let start = link(node("l"), first, make.a());
    for items in [
        vec![link(node("l"), rest, node("m"))],
        vec![link(make.a(), first, make.a())],
        vec![link(node("l"), make.a(), make.a())],
        vec![start, link(node("m"), rest, node("n"))],
        vec![start, link(node("l"), rest, make.a())],
    ] {
        let error = refused(&items).await;
        assert!(matches!(error, WriteError::List(_)), "{error}");
    }
    let error = refused(&[start, make.about(make.a())]).await;
    assert!(matches!(error, WriteError::Incomplete), "{error}");
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    writer.write_item(&start).await.unwrap();
    assert!(matches!(writer.finish().await, Err(WriteError::Incomplete)));
}

#[tokio::test]
async fn limits() {
    let limits = WriteLimits {
        held_bytes: NonZeroUsize::new(64).unwrap(),
        prefixes: 1,
    };
    let try_copy = async |body: &str| {
        let mut reader = N3Reader::new(body.as_bytes(), LIMITS);
        let writer = N3Writer::new(Vec::new(), limits)
            .with_nesting_limit(2)
            .with_quantifier_limit(2);
        copy(&mut reader, writer).await
    };
    let statement = "<urn:abc> <urn:b> 1 . ".repeat(1_000);
    assert!(
        try_copy(&statement).await.is_ok(),
        "written text is not held"
    );
    for body in [
        format!("{{ {statement} }} ."),
        format!("( {} ) .", "1 ".repeat(64)),
        format!("<urn:a> <urn:b> \"{}\" .", "x".repeat(65)),
    ] {
        let error = try_copy(&body).await.unwrap_err();
        assert!(
            matches!(error, WriteError::HeldTextLimit { limit: 64 }),
            "{error}"
        );
    }
    assert!(try_copy("{ { } . } .").await.is_ok());
    let error = try_copy("{ { { } . } . } .").await.unwrap_err();
    assert!(
        matches!(error, WriteError::NestingLimit { limit: 2 }),
        "{error}"
    );
    let error = try_copy("@forAll <urn:a>, <urn:b>, <urn:c> .")
        .await
        .unwrap_err();
    assert!(
        matches!(error, WriteError::QuantifierLimit { limit: 2 }),
        "{error}"
    );

    let mut writer = N3Writer::new(Vec::new(), limits);
    let label = |text| PrefixLabel::try_new(text).unwrap();
    writer
        .write_prefix(&label("a"), &iri("urn:a"))
        .await
        .unwrap();
    writer
        .write_prefix(&label("a"), &iri("urn:b"))
        .await
        .unwrap();
    let error = writer
        .write_prefix(&label("b"), &iri("urn:b"))
        .await
        .unwrap_err();
    assert!(
        matches!(error, WriteError::PrefixLimit { limit: 1 }),
        "{error}"
    );
}

#[tokio::test]
async fn prefixes_wait_for_no_formula() {
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    let start = Item::FormulaStart {
        formula: ONE,
        parent: FormulaId::DOCUMENT,
    };
    writer.write_item(&start).await.unwrap();
    let label = PrefixLabel::try_new("a").unwrap();
    let error = writer
        .write_prefix(&label, &iri("urn:a"))
        .await
        .unwrap_err();
    assert!(matches!(error, WriteError::Incomplete), "{error}");
}

/// Takes one byte at a time, and only every other time it is asked.
#[derive(Default)]
struct Slow {
    bytes: Vec<u8>,
    ready: bool,
}

impl AsyncWrite for Slow {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.ready = !self.ready;
        if self.ready {
            context.waker().wake_by_ref();
            return Poll::Pending;
        }
        self.bytes.push(bytes[0]);
        Poll::Ready(Ok(1))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

/// A sink that never takes anything, and one that fails.
struct Stuck(bool);

impl AsyncWrite for Stuck {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        if self.0 {
            Poll::Ready(Err(std::io::Error::other("full")))
        } else {
            Poll::Pending
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

#[tokio::test]
async fn a_slow_sink_gets_the_same_text() {
    let document = format!("{P}{{?x :p (1 2)}} => {{?x :q [ :r \"é\" ]}}. :a :b :c.");
    let read = || N3Reader::new(document.as_bytes(), LIMITS);
    let fast = copy(&mut read(), N3Writer::new(Vec::new(), WRITE_LIMITS))
        .await
        .unwrap();
    let slow = copy(&mut read(), N3Writer::new(Slow::default(), WRITE_LIMITS))
        .await
        .unwrap();
    assert_eq!(slow.bytes, fast);
}

#[tokio::test]
async fn a_failed_or_dropped_write_stops_the_writer() {
    let make = Make::new();
    let item = make.about(make.a());
    let mut writer = N3Writer::new(Stuck(true), WRITE_LIMITS);
    assert!(matches!(
        writer.write_item(&item).await,
        Err(WriteError::Io(_))
    ));
    assert!(matches!(
        writer.write_item(&item).await,
        Err(WriteError::Stopped)
    ));

    let mut writer = N3Writer::new(Stuck(false), WRITE_LIMITS);
    let wait = std::time::Duration::from_millis(1);
    assert!(
        tokio::time::timeout(wait, writer.write_item(&item))
            .await
            .is_err()
    );
    assert!(matches!(
        writer.write_item(&item).await,
        Err(WriteError::Stopped)
    ));
}

/// A finished statement does not wait for the end of the document.
#[tokio::test]
async fn statements_reach_the_sink_at_once() {
    let make = Make::new();
    let mut sink = Vec::new();
    let mut writer = N3Writer::new(&mut sink, WRITE_LIMITS);
    writer.write_item(&make.about(make.a())).await.unwrap();
    drop(writer);
    assert_eq!(sink, b"<urn:a> <urn:a> <urn:a>");
}
