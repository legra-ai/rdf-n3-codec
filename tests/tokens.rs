//! Tokens and what is told of them.

mod support;

use std::num::NonZeroUsize;

use rdf_n3_codec::{
    Bracket, LineGap, MemoryBudget, N3Reader, N3TokenReader, PathPart, ReadError, ReadLimits,
    StatementPart, TokenKind, TokenRole,
};
use support::{LIMITS, Pieces};

/// The tokens after the prefix declaration, each told by `tell`.
async fn tell(body: &str, tell: impl Fn(&rdf_n3_codec::Token<'_>) -> String) -> Vec<String> {
    let document = format!("@prefix : <urn:e:> .\n{body}");
    let mut results = Vec::new();
    for piece in [1, 4096] {
        let mut reader = N3TokenReader::new(Pieces::of(document.as_bytes(), piece), LIMITS)
            .with_memory_budget(MemoryBudget::new(512))
            .unwrap();
        let mut told = Vec::new();
        while let Some(token) = reader.lend_token().await.unwrap() {
            told.push(tell(&token));
        }
        results.push(told.split_off(4));
    }
    assert_eq!(results[0], results[1], "{body}");
    results.remove(0)
}

/// `S`, `V`, `O`, `M`, `D` or `-` for the role, and the text.
async fn roles(body: &str) -> String {
    tell(body, |token| {
        let role = match token.role() {
            TokenRole::Subject => 'S',
            TokenRole::Verb => 'V',
            TokenRole::Object => 'O',
            TokenRole::Member => 'M',
            TokenRole::Reifier => 'R',
            TokenRole::Declaration => 'D',
            TokenRole::Separator => '-',
        };
        format!("{role}{}", token.text())
    })
    .await
    .join(" ")
}

#[tokio::test]
async fn roles_of_terms_and_brackets() {
    for (body, expected) in [
        (":a a :b , 1 ; .", "S:a Va O:b -, O1 -; -."),
        (":a is :p of :b .", "S:a Vis V:p Vof O:b -."),
        (
            ":a has :p :b ; <- :q :c .",
            "S:a Vhas V:p O:b -; V<- V:q O:c -.",
        ),
        (
            ":a :p \"x\"@en , \"1\"^^:t .",
            "S:a V:p O\"x\" O@en -, O\"1\" O^^ O:t -.",
        ),
        ("{ :a = :b } => { } .", "S{ S:a V= O:b S} V=> O{ O} -."),
        (
            "( :a ( ) ) :p [ :q 1 ] .",
            "S( M:a M( M) S) V:p O[ V:q O1 O] -.",
        ),
        (
            "[ id :x :q 1 ] <= {} .",
            "S[ Sid S:x V:q O1 S] V<= O{ O} -.",
        ),
        (":a!:b { }!:c :d .", "S:a S! S:b V{ V} V! V:c O:d -."),
        (
            "@forAll :x , :y . @base <urn:x> .",
            "D@forAll D:x D, D:y D. D@base D<urn:x> D.",
        ),
        (
            "PREFIX : <urn:x> BASE <urn:x>",
            "DPREFIX D: D<urn:x> DBASE D<urn:x>",
        ),
        (
            "@keywords a, z . x a y .",
            "D@keywords Da D, Dz D. Sx Va Oy -.",
        ),
        (":a # c\n :b :c .", "S:a -# c V:b O:c -."),
    ] {
        assert_eq!(roles(body).await, expected);
    }
}

#[tokio::test]
async fn where_statements_start_and_end() {
    let part = |token: &rdf_n3_codec::Token<'_>| {
        let mark = match token.statement() {
            StatementPart::First => "<",
            StatementPart::Within => "",
            StatementPart::Last => ">",
            StatementPart::Between => "|",
        };
        format!("{mark}{}", token.text())
    };
    for (body, expected) in [
        (":a :b :c . :d .", "<:a :b :c >. <:d >."),
        (
            "{ :a :b 1 . :c :d 2 } => { } .",
            "<{ <:a :b 1 >. <:c :d 2 } => { } >.",
        ),
        ("[ :a 1 ] . ( 1 ) .", "<[ :a 1 ] >. <( 1 ) >."),
        (
            "PREFIX a: <urn:x> @prefix b: <urn:x> .",
            "<PREFIX a: ><urn:x> <@prefix b: <urn:x> >.",
        ),
        ("# x\n:a # y\n. { # z\n } .", "|# x <:a # y >. <{ |# z } >."),
        ("\"x\" a 1 .", "<\"x\" a 1 >."),
    ] {
        assert_eq!(tell(body, part).await.join(" "), expected);
    }
}

#[tokio::test]
async fn depth_brackets_and_paths() {
    let told = tell(
        "{ [ ] :p ( [ id :x :y 1 ] ) } :q :a ! [ :b 1 ] ^ \"x\"@en .",
        |token| {
            let bracket = match token.kind() {
                TokenKind::Open(bracket) | TokenKind::Close(bracket) => match bracket {
                    Bracket::Formula => "F",
                    Bracket::List => "L",
                    Bracket::BlankNodePropertyList => "B",
                    Bracket::IriPropertyList => "I",
                    Bracket::TripleTerm => "T",
                    Bracket::ReifiedTriple => "R",
                    Bracket::Annotation => "A",
                },
                _ => "",
            };
            let path = match token.path() {
                PathPart::Outside => "",
                PathPart::Operator => "op",
                PathPart::Step => "step",
            };
            format!("{}{}{bracket}{path}", token.text(), token.depth())
        },
    )
    .await;
    assert_eq!(
        told.join(" "),
        "{0F [1B ]1B :p1 (1L [2I id3 :x3 :y3 13 ]2I )1L }0F :q0 :a0 !0op [0Bstep :b1 11 ]0Bstep \
         ^0op \"x\"0step @en0step .0"
    );
}

#[tokio::test]
async fn rdf_12_has_roles_brackets_and_depth() {
    for (body, expected) in [
        (":a :b <<( :c :d 1 )>> .", "S:a V:b O<<( S:c V:d O1 O)>> -."),
        (
            "<< :c :d 1 ~ :r >> :b \"x\"@en--ltr .",
            "S<< S:c V:d O1 R~ R:r S>> V:b O\"x\" O@en--ltr -.",
        ),
        (
            ":a :b 1 ~ ~ :r {| :c 2 ; |} , 3 .",
            "S:a V:b O1 R~ R~ R:r R{| V:c O2 -; R|} -, O3 -.",
        ),
        ("@version \"1.2\" .", "D@version D\"1.2\" D."),
        ("VERSION \"1.2\"", "DVERSION D\"1.2\""),
    ] {
        assert_eq!(roles(body).await, expected);
    }
    let told = tell(
        ":a :b << :c :d <<( :e :f 1 )>> ~ [ ] >> {| :g 2 |} .",
        |token| match token.kind() {
            TokenKind::Open(bracket) => format!("{bracket:?}{}", token.depth()),
            TokenKind::Close(_) => format!("/{}", token.depth()),
            TokenKind::Tilde => "~".to_owned(),
            _ => token.depth().to_string(),
        },
    )
    .await;
    assert_eq!(
        told.join(" "),
        "0 0 ReifiedTriple0 1 1 TripleTerm1 2 2 2 /1 ~ BlankNodePropertyList1 /1 /0 \
         Annotation0 1 1 /0 0"
    );
}

#[tokio::test]
async fn names_have_the_namespace_in_force() {
    let document = "@prefix p: <urn:1:> . p:a\\-b p:c <urn:x> . @prefix p: <urn:2:> .\n\
                    p:a p: 1 . @prefix : <urn:3:> . @keywords a . x a :y .";
    let mut reader = N3TokenReader::new(document.as_bytes(), LIMITS);
    let mut names = Vec::new();
    while let Some(token) = reader.lend_token().await.unwrap() {
        match token.kind() {
            TokenKind::PrefixedName { prefix, local } => {
                let namespace = token.namespace().unwrap();
                names.push(format!("{prefix}|{local}|<{}>", namespace.as_str()));
            }
            TokenKind::BareName => {
                let namespace = token.namespace().unwrap();
                names.push(format!("{}||<{}>", token.text(), namespace.as_str()));
            }
            TokenKind::PrefixLabel { prefix } => {
                let namespace = token.namespace().unwrap();
                names.push(format!("declare {prefix}|<{}>", namespace.as_str()));
            }
            _ => {}
        }
    }
    assert_eq!(
        names,
        [
            "declare p|<urn:1:>",
            "p|a\\-b|<urn:1:>",
            "p|c|<urn:1:>",
            "declare p|<urn:2:>",
            "p|a|<urn:2:>",
            "p||<urn:2:>",
            "declare |<urn:3:>",
            "x||<urn:3:>",
            "|y|<urn:3:>",
        ]
    );
}

#[tokio::test]
async fn comments_and_empty_lines() {
    let told = tell("# a\n\n# b\n:a :b 1 . # c \n \n\n:c .# d\x0c# e", |token| {
        let gap = match token.gap() {
            LineGap::SameLine => "",
            LineGap::NextLine => "/",
            LineGap::EmptyLine => "//",
        };
        match token.kind() {
            TokenKind::Comment { text, is_detached } => {
                format!("{gap}#{text}{}", if is_detached { "~" } else { "" })
            }
            _ => format!("{gap}{}", token.text()),
        }
    })
    .await;
    assert_eq!(
        told,
        [
            "/# a~", "//# b", "/:a", ":b", "1", ".", "# c ~", "//:c", ".", "# d", "# e"
        ]
    );
}

/// The gap after `[`, and that after a comment, count against the limit.
#[tokio::test]
async fn the_limit_holds_for_what_is_looked_ahead_at() {
    let limit = 64;
    let limits = ReadLimits {
        token_bytes: NonZeroUsize::new(limit).unwrap(),
        prefixes: 1,
    };
    let long = "x".repeat(limit);
    let space = " ".repeat(limit + 1);
    let comments = "# some words\n".repeat(6);
    for (document, offset) in [
        (format!("# short\n<urn:a> .\n#{long}\n"), 18),
        (format!("<urn:a> .\n# c{space}\n"), 10),
        (format!("<urn:a> .\n# c\n{space}\n"), 10),
        (format!("<urn:a> <urn:b> [{comments}] ."), 16),
        (format!("<urn:a> <urn:b> [{space}] ."), 16),
        (format!("@prefix a: {comments} <urn:a> ."), 8),
        (format!("PREFIX a: {space} <urn:a>"), 7),
    ] {
        for piece in [1, 5, 4096] {
            let mut reader = N3TokenReader::new(Pieces::of(document.as_bytes(), piece), limits)
                .with_memory_budget(MemoryBudget::new(512))
                .unwrap();
            let error = loop {
                match reader.lend_token().await {
                    Ok(token) => assert!(token.is_some(), "accepted: {document:?}"),
                    Err(error) => break error,
                }
            };
            assert!(matches!(error, ReadError::TokenLimit { .. }), "{error:?}");
            assert_eq!(reader.error_position().unwrap().byte_offset(), offset);
            assert!(matches!(reader.lend_token().await, Err(ReadError::Stopped)));
        }
    }
}

/// Each limit stops both readers at the same place.
#[tokio::test]
async fn other_limits_hold_as_for_items() {
    let words: String = (0..65).map(|word| format!("w{word}, ")).collect();
    let tokens = NonZeroUsize::new(100).unwrap();
    let limits = ReadLimits {
        token_bytes: tokens,
        prefixes: 1,
    };
    for document in [
        "<urn:a> <urn:b> ((())) .".to_owned(),
        "<urn:a> <urn:b> [ <urn:c> { [] <urn:d> 1 } ] .".to_owned(),
        "@forAll <urn:a>, <urn:b>, <urn:c> .".to_owned(),
        "@prefix a: <urn:a> . @prefix b: <urn:b> .".to_owned(),
        format!("@keywords {words}a ."),
        format!("<urn:a> <urn:b> \"{}\" .", "x".repeat(100)),
        format!(
            "@prefix a: <urn:{}> . a:{} .",
            "x".repeat(60),
            "x".repeat(60)
        ),
    ] {
        let mut items = N3Reader::new(document.as_bytes(), limits)
            .with_nesting_limit(2)
            .with_quantifier_limit(2);
        let expected = support::drain(&mut items).await.1.unwrap();
        let mut reader = N3TokenReader::new(document.as_bytes(), limits)
            .with_nesting_limit(2)
            .with_quantifier_limit(2);
        let error = loop {
            match reader.lend_token().await {
                Ok(token) => assert!(token.is_some(), "accepted: {document:?}"),
                Err(error) => break error,
            }
        };
        assert_eq!(format!("{error:?}"), format!("{expected:?}"));
        assert_eq!(reader.error_position(), items.error_position());
    }
}
