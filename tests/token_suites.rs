//! What must hold for the tokens of every document of the suites.

mod support;

use rdf_n3_codec::{LineGap, MemoryBudget, N3Reader, N3TokenReader, Spacing, TokenEnd, TokenKind};
use support::{LIMITS, Pieces, document::Document, drain, iri, manifest::Manifest};
use tokio::io::AsyncRead;

/// All that is told of a token but the white space around it.
#[derive(Debug, PartialEq)]
struct Told {
    text: String,
    facts: String,
}

/// A document as tokens.
#[derive(Debug, Default, PartialEq)]
struct Tokens {
    told: Vec<Told>,
    /// The first byte of each, and the line breaks before it.
    places: Vec<(usize, u64, LineGap)>,
    /// Whether an empty line follows, for each comment.
    detached: Vec<bool>,
    /// What must come before each token.
    spacing: Vec<Spacing>,
    error: Option<(String, u64, u64)>,
}

impl Tokens {
    async fn read<R: AsyncRead + Unpin>(input: R, base: &str) -> Self {
        let mut reader = N3TokenReader::new(input, LIMITS)
            .with_base(iri(base))
            .with_memory_budget(MemoryBudget::new(512))
            .unwrap();
        let mut tokens = Self::default();
        let mut last: Option<TokenEnd> = None;
        loop {
            let token = match reader.lend_token().await {
                Ok(Some(token)) => token,
                Ok(None) => return tokens,
                Err(error) => {
                    let place = reader.error_position().unwrap();
                    let place = (place.byte_offset(), place.line().get());
                    tokens.error = Some((format!("{error:?}"), place.0, place.1));
                    return tokens;
                }
            };
            let kind = if let TokenKind::Comment { is_detached, .. } = token.kind() {
                tokens.detached.push(is_detached);
                "comment".to_owned()
            } else {
                format!("{:?}", token.kind())
            };
            tokens.told.push(Told {
                text: token.text().to_owned(),
                facts: format!(
                    "{kind} {:?} {:?} {:?} {:?} {}",
                    token.namespace(),
                    token.role(),
                    token.statement(),
                    token.path(),
                    token.depth()
                ),
            });
            let position = token.position();
            let start = usize::try_from(position.byte_offset()).unwrap();
            tokens
                .places
                .push((start, position.line().get(), token.gap()));
            tokens
                .spacing
                .push(last.map_or(Spacing::Optional, |last| last.spacing(&token)));
            last = Some(token.end());
        }
    }

    /// The same tokens with other white space.
    fn rewrite(&self, space: impl Fn(Spacing) -> &'static str) -> String {
        let mut text = String::new();
        for (told, spacing) in self.told.iter().zip(&self.spacing) {
            text.push_str(space(*spacing));
            text.push_str(&told.text);
        }
        text
    }
}

fn documents() -> Vec<(String, String, Vec<u8>)> {
    let suite = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/");
    let mut documents = Vec::new();
    for (directory, file) in [
        ("N3Tests/", "manifest-parser.ttl"),
        ("TurtleTests/", "manifest.ttl"),
    ] {
        let web = format!("https://w3c.github.io/N3/tests/{directory}");
        for test in Manifest::read(&format!("{suite}{directory}"), file, &web).tests {
            documents.push((test.name, test.base, test.action));
        }
    }
    for test in Manifest::turtle_12().tests {
        documents.push((test.name, test.base, test.action));
    }
    assert_eq!(documents.len(), 636);
    documents
}

/// Reads with both readers, and returns whether the document is refused.
async fn compare(name: &str, base: &str, document: &[u8]) -> bool {
    let mut reader = N3Reader::new(document, LIMITS).with_base(iri(base));
    let error = drain(&mut reader).await.1.map(|error| {
        let place = reader.error_position().unwrap();
        (
            format!("{error:?}"),
            place.byte_offset(),
            place.line().get(),
        )
    });
    let tokens = Tokens::read(document, base).await;
    assert_eq!(tokens.error, error, "{name}");
    error.is_some()
}

#[tokio::test]
async fn both_readers_accept_and_refuse_the_same() {
    let mut refused = 0;
    for (name, base, document) in documents() {
        refused += usize::from(compare(&name, &base, &document).await);
    }
    assert_eq!(refused, 101);
}

/// Every construct in every combination.
#[tokio::test]
async fn random_documents_as_tokens() {
    const HEADER: &str = "@prefix : <urn:e:> . @prefix a: <urn:e:a/> . \
                          @prefix b: <http://e.org/b#> .\n";
    for seed in 0..500 {
        let document = Document::new(seed, HEADER, 5).text;
        let refused = compare(&document, "urn:base", document.as_bytes()).await;
        assert!(!refused, "{document}");
        let tokens = Tokens::read(document.as_bytes(), "urn:base").await;
        check_other_space(&document, "urn:base", &tokens).await;
    }
}

/// Every shorter document that ends at any byte, and each with a byte that is
/// wrong at most places.
#[tokio::test]
async fn both_readers_refuse_damaged_documents_the_same() {
    const LONGEST: usize = 500;
    let (mut accepted, mut refused) = (0, 0);
    for (name, base, document) in documents() {
        if document.len() > LONGEST {
            continue;
        }
        for at in 0..document.len() {
            let mut damaged = document.clone();
            damaged[at] = b"])}.;\xff"[at % 6];
            for text in [&document[..at], &damaged] {
                if compare(&format!("{name} at {at}"), &base, text).await {
                    refused += 1;
                } else {
                    accepted += 1;
                }
            }
        }
    }
    assert!(accepted > 5_000 && refused > 50_000, "{accepted} {refused}");
}

/// Needs the Community Group's `tests` directory in `N3_TESTS`.
#[tokio::test]
#[ignore = "needs a 23 MB download"]
async fn n3_extended_suite_as_tokens() {
    let directory = format!("{}/N3Tests/", std::env::var("N3_TESTS").unwrap());
    let web = "https://w3c.github.io/N3/tests/N3Tests/";
    for test in Manifest::read(&directory, "manifest-extended.ttl", web).tests {
        let refused = compare(&test.name, &test.base, &test.action).await;
        let tokens = Tokens::read(test.action.as_slice(), &test.base).await;
        check_text(&test.name, &test.action, &tokens);
        if !refused {
            check_other_space(&test.name, &test.base, &tokens).await;
        }
    }
}

/// The texts, and the white space between them, are the document. For one that
/// is refused that holds up to the error.
fn check_text(name: &str, document: &[u8], tokens: &Tokens) {
    let white = |bytes: &[u8]| bytes.iter().all(|byte| b" \t\r\n\x0c".contains(byte));
    let (mut again, mut line) = (Vec::new(), 1);
    for (token, (start, told, _)) in tokens.told.iter().zip(&tokens.places) {
        let space = &document[again.len()..*start];
        assert!(white(space), "{name}: {space:?}");
        let feeds = |bytes: &[u8]| bytes.iter().filter(|byte| **byte == b'\n').count() as u64;
        line += feeds(space);
        assert_eq!(*told, line, "{name}");
        line += feeds(token.text.as_bytes());
        again.extend_from_slice(space);
        again.extend_from_slice(token.text.as_bytes());
    }
    let rest = &document[again.len()..];
    assert!(tokens.error.is_some() || white(rest), "{name}: {rest:?}");
    again.extend_from_slice(rest);
    assert_eq!(again, document, "{name}");
}

#[tokio::test]
async fn texts_and_white_space_are_the_document() {
    for (name, base, document) in documents() {
        let tokens = Tokens::read(document.as_slice(), &base).await;
        check_text(&name, &document, &tokens);
    }
}

#[tokio::test]
async fn every_split_gives_the_same_tokens() {
    const LONGEST: usize = 1_500;
    let mut cuts = 0;
    for (name, base, document) in documents() {
        let whole = Tokens::read(document.as_slice(), &base).await;
        let bytes = Tokens::read(Pieces::of(&document, 1), &base).await;
        assert_eq!(bytes, whole, "{name} byte by byte");
        if document.len() > LONGEST {
            continue;
        }
        for at in 1..document.len() {
            let split = Tokens::read(Pieces::split(&document, at), &base).await;
            assert_eq!(split, whole, "{name} cut at {at}");
            cuts += 1;
        }
    }
    assert!(cuts > 100_000, "{cuts}");
}

/// With the least white space that [`TokenEnd::spacing`] allows, and with much
/// more than any document has.
async fn check_other_space(name: &str, base: &str, tokens: &Tokens) {
    let least = tokens.rewrite(|spacing| match spacing {
        Spacing::Optional => "",
        Spacing::Required => " ",
        Spacing::LineBreak => "\n",
    });
    for text in [least, tokens.rewrite(|_| "\r\n\t \n\n")] {
        let again = Tokens::read(text.as_bytes(), base).await;
        assert_eq!(again.error, None, "{name}: {text}");
        assert_eq!(again.told, tokens.told, "{name}: {text}");
    }
}

#[tokio::test]
async fn other_white_space_gives_the_same_tokens() {
    for (name, base, document) in documents() {
        let tokens = Tokens::read(document.as_slice(), &base).await;
        if tokens.error.is_none() {
            check_other_space(&name, &base, &tokens).await;
        }
    }
}

/// Tokens that no suite has next to each other.
#[tokio::test]
async fn white_space_between_tokens_that_could_merge() {
    let prefix = "@prefix : <urn:e:> . @prefix e5: <urn:e:> . ";
    for (body, least) in [
        (":a :b 1 . :c :d 2 .", ":a :b 1. :c :d 2."),
        (":a :b 1 . e5:x :d 2 .", ":a :b 1. e5:x :d 2."),
        (":a :b 1 . 5 :d 2 .", ":a :b 1. 5:d 2."),
        ("( 1 .5 -2 +3 1e5 ) .", "(1 .5-2+3 1e5)."),
        ("( 1 e5:x ?x ?y \"x\" ) .", "(1 e5:x?x?y\"x\")."),
        (
            "( \"\" \"a\" '' \"b\" '' 'c' ) .",
            "(\"\" \"a\"''\"b\"'' 'c').",
        ),
        (":a <= :b . :c => :d .", ":a<= :b. :c=>:d."),
        (":a <= <urn:b> . :a <- { } 1 .", ":a<=<urn:b>. :a<-{}1."),
        (":a <= \"x\" .", ":a<=\"x\"."),
        ("_:a :b _:c .", "_:a :b _:c."),
        (
            ":a :b \"x\"@en . _:c @has :d true .",
            ":a :b\"x\"@en. _:c@has:d true.",
        ),
        (":a is :b of :c .", ":a is :b of :c."),
        (":a ! :b ^ :c :d <urn:x> .", ":a!:b^:c :d<urn:x>."),
        ("[ id :x :y 1 ] .", "[id :x :y 1]."),
        ("?x :b .5 .", "?x :b .5."),
        (
            "<<( :a :b <<( _:c :d 1 )>> )>> :e \"x\"@en--ltr .",
            "<<(:a :b<<(_:c :d 1)>>)>>:e\"x\"@en--ltr.",
        ),
        (
            "<< :a :b :c ~ _:r >> :d <<:a :b 1>> .",
            "<<:a :b :c~_:r>>:d<<:a :b 1>>.",
        ),
        (
            ":a :b ( 1 ) ~ :r {| :c :d |} ~ {| :c { } |} .",
            ":a :b(1)~:r{|:c :d|}~{|:c{}|}.",
        ),
        ("( << :a :b :c >> ( 1 ) ) .", "(<<:a :b :c>>(1))."),
        ("{ } :b { } {| :c :d |} .", "{}:b{}{|:c :d|}."),
        (":a :b \u{e9}:x .", ":a :b \u{e9}:x."),
    ] {
        let prefix = if body.contains('\u{e9}') {
            format!("{prefix}@prefix \u{e9}: <urn:m:> . ")
        } else {
            prefix.to_owned()
        };
        let head = Tokens::read(prefix.as_bytes(), "urn:x:y").await.told.len();
        let mut tokens = Tokens::read(format!("{prefix}{body}").as_bytes(), "urn:x:y").await;
        assert_eq!(tokens.error, None, "{body}");
        tokens.told.drain(..head);
        tokens.spacing.drain(..head);
        tokens.spacing[0] = Spacing::Optional;
        let text = tokens.rewrite(|spacing| match spacing {
            Spacing::Optional => "",
            _ => " ",
        });
        assert_eq!(text, least);
        let mut again = Tokens::read(format!("{prefix}{least}").as_bytes(), "urn:x:y").await;
        again.told.drain(..head);
        assert_eq!(again.told, tokens.told, "{least}");
    }
}
