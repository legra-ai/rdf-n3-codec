//! What each piece of syntax gives.

mod support;

use rdf_n3_codec::{
    BlankNodeOrigin, DatatypeOrigin, Dialect, ImpliedBy, Item, N3Extension, N3Reader, N3Term,
    ReadError, Term, VariableKind,
};
use support::{LIMITS, drain, error, iri, items};

const P: &str = "@prefix : <urn:e:> .\n";

/// The items of `body` after the declaration of the empty prefix.
async fn read(body: &str) -> Vec<String> {
    items(&format!("{P}{body}")).await
}

async fn read_with(body: &str, setup: impl Fn(N3Reader<&[u8]>) -> N3Reader<&[u8]>) -> Vec<String> {
    let document = format!("{P}{body}");
    let mut reader = setup(N3Reader::new(document.as_bytes(), LIMITS));
    let (items, error) = drain(&mut reader).await;
    assert!(error.is_none(), "{body}: {error:?}");
    items
}

#[tokio::test]
async fn formulas_stream_before_the_statement_that_uses_them() {
    assert_eq!(
        read(":a :says { :x :y :z . :x :y { :p :q :r } } .").await,
        [
            "start {1} in {0}",
            "Written {1}: <urn:e:x> <urn:e:y> <urn:e:z>",
            "start {2} in {1}",
            "Written {2}: <urn:e:p> <urn:e:q> <urn:e:r>",
            "end {2}",
            "Written {1}: <urn:e:x> <urn:e:y> {2}",
            "end {1}",
            "Written {0}: <urn:e:a> <urn:e:says> {1}",
        ]
    );
}

#[tokio::test]
async fn an_empty_formula_arrives() {
    let expected = [
        "start {1} in {0}",
        "end {1}",
        "Written {0}: <urn:e:a> <urn:e:b> {1}",
    ];
    assert_eq!(read(":a :b {} .").await, expected);
}

#[tokio::test]
async fn formulas_stand_in_every_position() {
    assert_eq!(
        read("{} {} {} .").await.last().unwrap(),
        "Written {0}: {1} {2} {3}"
    );
    assert_eq!(
        read("({} {}) .").await,
        [
            "start {1} in {0}",
            "end {1}",
            "List {0}: _:[]1 <http://www.w3.org/1999/02/22-rdf-syntax-ns#first> {1}",
            "List {0}: _:[]1 <http://www.w3.org/1999/02/22-rdf-syntax-ns#rest> _:[]2",
            "start {2} in {0}",
            "end {2}",
            "List {0}: _:[]2 <http://www.w3.org/1999/02/22-rdf-syntax-ns#first> {2}",
            "List {0}: _:[]2 <http://www.w3.org/1999/02/22-rdf-syntax-ns#rest> \
         <http://www.w3.org/1999/02/22-rdf-syntax-ns#nil>",
        ]
    );
}

#[tokio::test]
async fn implications_and_equality() {
    let log = "http://www.w3.org/2000/10/swap/log#";
    assert_eq!(
        read(":a => :b .").await,
        [format!("Written {{0}}: <urn:e:a> <{log}implies> <urn:e:b>")]
    );
    assert_eq!(
        read(":a <= :b .").await,
        [format!(
            "Written {{0}}: <urn:e:a> <{log}impliedBy> <urn:e:b>"
        )]
    );
    let reversed = read_with(":a <= :b .", |reader| {
        reader.with_implied_by(ImpliedBy::ReversedImplies)
    });
    assert_eq!(
        reversed.await,
        [format!("Written {{0}}: <urn:e:b> <{log}implies> <urn:e:a>")]
    );
    assert_eq!(
        read(":a = :b .").await,
        ["Written {0}: <urn:e:a> <http://www.w3.org/2002/07/owl#sameAs> <urn:e:b>"]
    );
}

#[tokio::test]
async fn paths_go_from_left_to_right() {
    assert_eq!(
        read(":a!:b^:c :age 5 .").await,
        [
            "Path {0}: <urn:e:a> <urn:e:b> _:[]1",
            "Path {0}: _:[]2 <urn:e:c> _:[]1",
            "Written {0}: _:[]2 <urn:e:age> \"5\"^^<http://www.w3.org/2001/XMLSchema#integer>",
        ]
    );
    // As a predicate, as an object, in a list, and with a formula as a step.
    assert_eq!(
        read(":s :p!:q :a!:b .").await.last().unwrap(),
        "Written {0}: <urn:e:s> _:[]1 _:[]2"
    );
    assert_eq!(
        read("(:a!:b) .").await[0],
        "Path {0}: <urn:e:a> <urn:e:b> _:[]2"
    );
    assert_eq!(
        read(":a!{} .").await.last().unwrap(),
        "Path {0}: <urn:e:a> {1} _:[]1"
    );
}

#[tokio::test]
async fn directions_of_verbs() {
    let backward = ["Written {0}: <urn:e:b> <urn:e:p> <urn:e:a>"];
    assert_eq!(read(":a is :p of :b .").await, backward);
    assert_eq!(read(":a @is :p @of :b .").await, backward);
    assert_eq!(read(":a <- :p :b .").await, backward);
    let forward = ["Written {0}: <urn:e:a> <urn:e:p> <urn:e:b>"];
    assert_eq!(read(":a has :p :b .").await, forward);
    assert_eq!(read(":a @has :p :b .").await, forward);
    // The direction ends with its object list.
    assert_eq!(
        read(":a is :p of :b, :c; :q :d .").await,
        [
            "Written {0}: <urn:e:b> <urn:e:p> <urn:e:a>",
            "Written {0}: <urn:e:c> <urn:e:p> <urn:e:a>",
            "Written {0}: <urn:e:a> <urn:e:q> <urn:e:d>",
        ]
    );
}

#[tokio::test]
async fn every_term_in_every_position() {
    let string = "http://www.w3.org/2001/XMLSchema#string";
    assert_eq!(
        read("\"a\" \"p\" 'b' .").await,
        [format!(
            "Written {{0}}: \"a\"^^<{string}> \"p\"^^<{string}> \"b\"^^<{string}>"
        )]
    );
    assert_eq!(read("_:a _:p ?x .").await, ["Written {0}: _:a _:p ?x"]);
    assert_eq!(read("[] [] [] .").await, ["Written {0}: _:[]1 _:[]2 _:[]3"]);
    assert_eq!(
        read(":a () () .").await,
        [
            "Written {0}: <urn:e:a> <http://www.w3.org/1999/02/22-rdf-syntax-ns#nil> \
         <http://www.w3.org/1999/02/22-rdf-syntax-ns#nil>"
        ]
    );
}

#[tokio::test]
async fn property_lists() {
    assert_eq!(
        read(":a :b [ :c :d; :e :f; ] .").await,
        [
            "Written {0}: _:[]1 <urn:e:c> <urn:e:d>",
            "Written {0}: _:[]1 <urn:e:e> <urn:e:f>",
            "Written {0}: <urn:e:a> <urn:e:b> _:[]1",
        ]
    );
    assert_eq!(
        read(":a :b [ id :c :d :e ] .").await,
        [
            "Written {0}: <urn:e:c> <urn:e:d> <urn:e:e>",
            "Written {0}: <urn:e:a> <urn:e:b> <urn:e:c>",
        ]
    );
}

#[tokio::test]
async fn lexical_forms_and_datatypes_are_kept() {
    let document = format!("{P}:a :b 1e3, 01, +1.50, true, \"x\", \"y\"^^:d, \"z\"@en-GB .");
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let mut found = Vec::new();
    while let Some(item) = reader.lend_item().await.unwrap() {
        let Item::Statement(statement) = item else {
            panic!("only statements");
        };
        let Term::Literal(literal) = statement.object else {
            panic!("only literals");
        };
        let datatype = literal.datatype().as_str();
        found.push(format!(
            "{} {} {:?} {:?}",
            literal.lexical(),
            &datatype[datatype.find(['#', 'd']).unwrap()..],
            literal.language().map(|language| language.as_str()),
            literal.datatype_origin() == DatatypeOrigin::Written,
        ));
    }
    assert_eq!(
        found,
        [
            "1e3 #double None false",
            "01 #integer None false",
            "+1.50 #decimal None false",
            "true #boolean None false",
            "x #string None false",
            "y d None true",
            "z df-syntax-ns#langString Some(\"en-GB\") false",
        ]
    );
}

#[tokio::test]
async fn quantified_names_are_variables_in_their_formula() {
    let document = format!(
        "{P}@forAll :x . :x :p ?x . {{ @forSome :x, :y . :x :p :y . {{ :x :p :z }} :p :x }} :p :y ."
    );
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let mut found = Vec::new();
    while let Some(item) = reader.lend_item().await.unwrap() {
        let terms = match item {
            Item::Quantifier(quantifier) => vec![Term::Variable(quantifier.variable)],
            Item::Statement(statement) => vec![statement.subject, statement.object],
            _ => continue,
        };
        found.push(
            terms
                .into_iter()
                .map(|term| match term {
                    Term::Variable(v) => format!("{:?} {} {}", v.kind(), v.name(), v.scope()),
                    term => term.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    assert_eq!(
        found,
        [
            "Universal urn:e:x {0}",
            "Universal urn:e:x {0}, Quick x {0}",
            "Existential urn:e:x {1}",
            "Existential urn:e:y {1}",
            "Existential urn:e:x {1}, Existential urn:e:y {1}",
            "Existential urn:e:x {1}, <urn:e:z>",
            "{2}, Existential urn:e:x {1}",
            "{1}, <urn:e:y>",
        ]
    );
}

#[tokio::test]
async fn keywords_make_other_words_names() {
    let listed = read("@keywords a, is, of . x a y . x is y of z .").await;
    assert_eq!(
        listed,
        [
            "Written {0}: <urn:e:x> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:e:y>",
            "Written {0}: <urn:e:z> <urn:e:y> <urn:e:x>",
        ]
    );
    // Words that are not listed are names, keywords too, unless `@` precedes.
    let none = read("@keywords . a @a true, @true .").await;
    assert_eq!(
        none,
        [
            "Written {0}: <urn:e:a> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <urn:e:true>",
            "Written {0}: <urn:e:a> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> \
         \"true\"^^<http://www.w3.org/2001/XMLSchema#boolean>",
        ]
    );
    // Listed, the words of directives need no `@` either.
    let bare = read("@keywords prefix, forAll . prefix e: <urn:f:> . forAll x . x e:p y .").await;
    assert_eq!(bare[1], "Written {0}: ?urn:e:x <urn:f:p> <urn:e:y>");
    assert!(matches!(
        error("forAll <urn:x> .").await,
        ReadError::Syntax(_)
    ));
    assert!(matches!(
        error(&format!("{P}x a y .")).await,
        ReadError::Syntax(_)
    ));
}

#[tokio::test]
async fn the_current_dialect_refuses_older_syntax() {
    for body in [
        "@forAll :x .",
        "@forSome :x .",
        "@keywords a .",
        ":a @a :b .",
        ":a @is :b @of :c .",
        ":a :b @true .",
    ] {
        let document = format!("{P}{body}");
        assert!(!read(&format!("{body} :x :y :z .")).await.is_empty());
        let mut reader = N3Reader::new(document.as_bytes(), LIMITS).with_dialect(Dialect::Current);
        let (_, error) = drain(&mut reader).await;
        assert!(
            matches!(error, Some(ReadError::Unsupported(_))),
            "{body}: {error:?}"
        );
    }
}

#[tokio::test]
async fn blank_nodes_belong_to_their_formula() {
    let document = "_:x <urn:p> { _:x <urn:p> [] } .";
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let (mut nodes, mut owned) = (Vec::new(), Vec::new());
    let scope = iri("urn:scope");
    while let Some(item) = reader.lend_item().await.unwrap() {
        if let Item::Statement(statement) = item {
            for term in [statement.subject, statement.object] {
                if let Term::BlankNode(node) = term {
                    let labelled = node.origin() == BlankNodeOrigin::Labelled;
                    nodes.push((node.label().to_owned(), node.formula().get(), labelled));
                }
                owned.push(term.to_generalized(&scope).unwrap());
            }
        }
    }
    assert_eq!(
        nodes,
        [
            ("x".to_owned(), 1, true),
            ("[]1".to_owned(), 1, false),
            ("x".to_owned(), 0, true),
        ]
    );
    let labels: Vec<String> = owned
        .iter()
        .map(|term| match term {
            N3Term::BlankNode(node) => node.label().to_owned(),
            N3Term::Extension(N3Extension::Formula(formula)) => formula.to_string(),
            other => format!("{other:?}"),
        })
        .collect();
    // `{1}x` in hexadecimal, since no RDF syntax can write a brace.
    assert_eq!(labels, ["_-x7b317d78", "_-1", "x", "{1}"]);
}

#[tokio::test]
async fn owned_variables() {
    let mut reader = N3Reader::new("?x <urn:p> 1 .".as_bytes(), LIMITS);
    let Some(Item::Statement(statement)) = reader.lend_item().await.unwrap() else {
        panic!("a statement");
    };
    let triple = statement.to_generalized(&iri("urn:scope")).unwrap();
    let N3Term::Extension(N3Extension::Variable { kind, name, .. }) = triple.subject() else {
        panic!("a variable");
    };
    assert_eq!((*kind, name.as_str()), (VariableKind::Quick, "x"));
}

const REIFIES: &str = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies>";

#[tokio::test]
async fn triple_terms_are_terms() {
    assert_eq!(
        read(":a :b <<( _:c a <<( ?x is :p of 1 )>> )>> .").await,
        ["Written {0}: <urn:e:a> <urn:e:b> <<( _:c \
             <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <<( \"1\"\
             ^^<http://www.w3.org/2001/XMLSchema#integer> <urn:e:p> ?x )>> )>>"]
    );
}

#[tokio::test]
async fn reified_triples_stand_for_their_name() {
    assert_eq!(
        read("<< :a :b :c ~ :r >> :d << :a :b << :e :f :g >> >> .").await,
        [
            format!("Reification {{0}}: <urn:e:r> {REIFIES} <<( <urn:e:a> <urn:e:b> <urn:e:c> )>>"),
            format!("Reification {{0}}: _:[]1 {REIFIES} <<( <urn:e:e> <urn:e:f> <urn:e:g> )>>"),
            format!("Reification {{0}}: _:[]2 {REIFIES} <<( <urn:e:a> <urn:e:b> _:[]1 )>>"),
            "Written {0}: <urn:e:r> <urn:e:d> _:[]2".to_owned(),
        ]
    );
    // Without a verb it states only that the name is that of the triple.
    assert_eq!(read("<< :a :b :c >> .").await.len(), 1);
}

#[tokio::test]
async fn annotations_are_about_the_statement_before_them() {
    assert_eq!(
        read(":a :b :c ~ :r {| :d 'x' {| :e :f |} ; :g :h |} ~ , :i .").await,
        [
            "Written {0}: <urn:e:a> <urn:e:b> <urn:e:c>".to_owned(),
            format!("Reification {{0}}: <urn:e:r> {REIFIES} <<( <urn:e:a> <urn:e:b> <urn:e:c> )>>"),
            "Written {0}: <urn:e:r> <urn:e:d> \"x\"^^<http://www.w3.org/2001/XMLSchema#string>"
                .to_owned(),
            format!(
                "Reification {{0}}: _:[]1 {REIFIES} <<( <urn:e:r> <urn:e:d> \
                 \"x\"^^<http://www.w3.org/2001/XMLSchema#string> )>>"
            ),
            "Written {0}: _:[]1 <urn:e:e> <urn:e:f>".to_owned(),
            "Written {0}: <urn:e:r> <urn:e:g> <urn:e:h>".to_owned(),
            format!("Reification {{0}}: _:[]2 {REIFIES} <<( <urn:e:a> <urn:e:b> <urn:e:c> )>>"),
            "Written {0}: <urn:e:a> <urn:e:b> <urn:e:i>".to_owned(),
        ]
    );
}

/// The triple is the one that is stated, whichever way it is written.
#[tokio::test]
async fn an_annotated_statement_may_be_reversed_or_have_formulas() {
    assert_eq!(
        read(":a is :b of {} ~ :r .").await[2..],
        [
            "Written {0}: {1} <urn:e:b> <urn:e:a>".to_owned(),
            format!("Reification {{0}}: <urn:e:r> {REIFIES} <<( {{1}} <urn:e:b> <urn:e:a> )>>"),
        ]
    );
}

#[tokio::test]
async fn a_base_direction_is_part_of_the_literal() {
    let mut reader = N3Reader::new(&b"<urn:a> <urn:b> 'x'@ar--rtl ."[..], LIMITS);
    let Some(Item::Statement(statement)) = reader.lend_item().await.unwrap() else {
        panic!("a statement");
    };
    let Term::Literal(literal) = statement.object else {
        panic!("a literal");
    };
    assert_eq!(literal.language().unwrap().as_str(), "ar");
    assert_eq!(literal.direction(), Some(rdf_n3_codec::BaseDirection::Rtl));
    assert_eq!(
        literal.datatype().as_str(),
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#dirLangString"
    );
    let owned = statement.object.to_generalized(&iri("urn:scope")).unwrap();
    assert!(matches!(owned, N3Term::Literal(_)));
}

/// `{|` starts no formula, as no term starts with `|`.
#[tokio::test]
async fn a_brace_and_a_bar_are_one_token() {
    assert_eq!(read(":a :b {:c :d 1} {|:e 2|} .").await.len(), 6);
}
