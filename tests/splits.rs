//! The result never depends on how the input is cut into pieces.

mod support;

use rdf_n3_codec::{DocumentPosition, MemoryBudget, N3Reader};
use support::{LIMITS, Pieces, drain, iri, manifest::Manifest};
use tokio::io::AsyncRead;

type Outcome = (Vec<String>, Option<String>, Option<DocumentPosition>);

async fn read<R: AsyncRead + Unpin>(input: R, base: &str) -> Outcome {
    let mut reader = N3Reader::new(input, LIMITS)
        .with_base(iri(base))
        .with_memory_budget(MemoryBudget::new(512))
        .unwrap();
    let (items, error) = drain(&mut reader).await;
    (
        items,
        error.map(|error| format!("{error:?}")),
        reader.error_position(),
    )
}

/// Every document of the suites, valid or not: byte by byte, and for all but
/// the longest cut in two at every place.
#[tokio::test]
async fn every_split_gives_the_same_items() {
    const LONGEST: usize = 1_500;
    let suite = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/");
    let web = "https://w3c.github.io/N3/tests/";
    let (mut documents, mut cuts) = (0, 0);
    let mut manifests = vec![Manifest::turtle_12()];
    for (directory, file) in [
        ("N3Tests/", "manifest-parser.ttl"),
        ("TurtleTests/", "manifest.ttl"),
    ] {
        manifests.push(Manifest::read(
            &format!("{suite}{directory}"),
            file,
            &format!("{web}{directory}"),
        ));
    }
    for manifest in manifests {
        for test in manifest.tests {
            let document = test.action.as_slice();
            let whole = read(document, &test.base).await;
            let bytes = read(Pieces::of(document, 1), &test.base).await;
            assert_eq!(bytes, whole, "{} byte by byte", test.name);
            documents += 1;
            if document.len() > LONGEST {
                continue;
            }
            for at in 1..document.len() {
                let split = read(Pieces::split(document, at), &test.base).await;
                assert_eq!(split, whole, "{} cut at {at}", test.name);
                cuts += 1;
            }
        }
    }
    assert_eq!(documents, 636);
    assert!(cuts > 100_000, "{cuts}");
}

/// Tokens that are hard to tell apart.
#[tokio::test]
async fn every_split_of_ambiguous_tokens() {
    let prefix = "@prefix : <urn:e:> .";
    for body in [
        ":a <= :b . :a <=x> :b . :a <-x> :b . :a <- :b :c .",
        ":a <=> :b .",
        ":a :b 1. :a :b 1.5. :a :b .5 . :a :b 1.e5, -1.5E-3, +.5e+1 .",
        ":a :b :c.d. :a :b :c.",
        ":a :b :c .5 :d :e .",
        ":a .5 :c . :a.",
        ":a :b \"\\\"\", '''a''b\\'''', \"\"\"\"x\"\"\", \"\", '' .",
        ":a :b \"x\"@en-GB, \"y\"@en . :a :b \"z\"@en--ltr .",
        ":a :b \"x\"@en- .",
        "(1 2.5 .5 -1.) :b () .",
        "# \u{e9}\u{1f600}\n:\u{e9} :b \"\u{1f600}\" . # end",
        ":a => :b . :a = :b . {:a => :b} => {} .",
        ":a^:b!:c^:d :e \"x\"^:f, \"y\"^^:g .",
        "@keywords a, is, of. x a y. x is y of z.",
        "<<(:a :b<<(_:c :d 1)>>)>>:e\"x\"@en--ltr, << <<:a :b 1~:r>> :c ( )>> .",
        ":a :b(1)~:r{|:c :d|}~{|:c{}|},(<<:a :b \"\"@x--rtl~>>(1)) . {} . {<x>:b 1} .",
        "version '1' :a :b 1 . @version \"1\". :a :b 1 .",
        ":a :b \"open",
        ":a :b \"line\nfeed\" .",
        ":a :b <open",
    ] {
        let document = format!("{prefix}{body}");
        let whole = read(document.as_bytes(), "urn:base:x").await;
        for size in 1..4 {
            let pieces = read(Pieces::of(document.as_bytes(), size), "urn:base:x").await;
            assert_eq!(pieces, whole, "{body} in pieces of {size}");
        }
        for at in 1..document.len() {
            let split = read(Pieces::split(document.as_bytes(), at), "urn:base:x").await;
            assert_eq!(split, whole, "{body} cut at {at}");
        }
    }
}
