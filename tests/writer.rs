//! What the writer writes.

mod support;

use iri_namespace::PrefixLabel;
use rdf_n3_codec::{N3Reader, N3Writer};
use support::{LIMITS, WRITE_LIMITS, copy, iri};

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
        ("{} is <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> of :a. {} is <http://www.w3.org/2002/07/owl#sameAs> of :b.", "{ } is <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> of :a .\n{ } is <http://www.w3.org/2002/07/owl#sameAs> of :b .\n"),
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
        "_:a1 { :a :b :c . } :d , :e .\n:s { } _:a1 , :f .\n"
    );
    assert_eq!(
        written(":s {} :x , [ {:a :b :c} :d , [ :r :s ] , :e ] , :f .").await,
        ":s { } :x , _:a1 , :f .\n_:a2 :r :s .\n_:a1 { :a :b :c . } :d , _:a2 , :e .\n"
    );
    assert_eq!(
        written("{ {} :p [ :q {}!:r ] , :b } .").await,
        "{ { } :r _:a2 . _:a1 :q _:a2 . { } :p _:a1 , :b . } .\n"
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

#[tokio::test]
async fn rdf_12() {
    check(&[
        (
            ":a :b <<( _:c a <<( ?x :p 1 )>> )>> , 'x'@ar--rtl .",
            ":a :b <<( _:c a <<( ?x :p 1 )>> )>> , \"x\"@ar--rtl .\n",
        ),
        (
            "<<( :a :b 1 )>> :c :d ; :e :f .",
            "<<( :a :b 1 )>> :c :d ;\n    :e :f .\n",
        ),
    ])
    .await;
    let reifies = "<http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies>";
    assert_eq!(
        written(":a :b :c ~ :r {| :d 1 |} , 2 .").await,
        format!(":a :b :c .\n:r {reifies} <<( :a :b :c )>> ;\n    :d 1 .\n:a :b 2 .\n")
    );
}

/// N3 writes a formula or a list once, so the reifier follows it.
#[tokio::test]
async fn statements_with_formulas_and_lists_are_annotated() {
    check(&[
        (
            ":a :b { :c :d :e } ~ :r {| :f 1 |} ~ _:s {| :f 2 |} , 3 . :g :h :i .",
            ":a :b { :c :d :e . } ~ :r ~ _:s .\n:r :f 1 .\n_:s :f 2 .\n:a :b 3 .\n:g :h :i .\n",
        ),
        (
            "( 1 2 ) :b ( 3 ) ~ :r ; :c 1 ~ :s .",
            "( 1 2 ) :b ( 3 ) ~ :r ;\n    :c 1 ~ :s .\n",
        ),
        (
            "\"x\" { } <<( :a :b \"y\" )>> ~ ?v .",
            "\"x\" { } <<( :a :b \"y\" )>> ~ ?v .\n",
        ),
        (
            "{ { } :b { } ~ :r . :c :d ( 1 ) ~ :s } :e :f .",
            "{ { } :b { } ~ :r . :c :d ( 1 ) ~ :s . } :e :f .\n",
        ),
        (":a is :b of { } ~ :r .", "{ } :b :a ~ :r .\n"),
    ])
    .await;
}

/// The writer writes no base, and no name with a prefix that is not declared:
/// not even the empty one that the document used without a declaration.
#[tokio::test]
async fn an_undeclared_empty_prefix_is_written_in_full() {
    let document = "@base <http://a.org/x> . @prefix e: <e#> . :s e:p :o .
                    @base <y> . :s e:p { :s e:p :o } .";
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    while reader.lend_item().await.unwrap().is_some() {}
    let known = reader.prefixes().clone();
    assert!(known.base().is_some() && known.get("").is_none());
    let body = "<http://a.org/x#s> e:p <http://a.org/x#o> .\n\
                <http://a.org/y#s> e:p { <http://a.org/y#s> e:p <http://a.org/y#o> . } .\n";
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let writer = N3Writer::new(Vec::new(), WRITE_LIMITS).with_declared_prefixes(&known);
    let text = String::from_utf8(copy(&mut reader, writer).await.unwrap()).unwrap();
    assert_eq!(text, body);
}
