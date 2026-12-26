//! What the writer writes reads back as the same document.

mod support;

use iri_namespace::PrefixLabel;
use rdf_n3_codec::{Dialect, N3Reader, N3Writer};
use support::{
    LIMITS, WRITE_LIMITS,
    document::Document,
    graph::Graph,
    iri,
    manifest::{Manifest, Test},
    shape::Shape,
};

struct Copied {
    text: String,
    shape: Vec<u64>,
    graph: Graph,
}

/// Reads and writes `text`. `None` if it is no N3.
async fn copy(text: &[u8], base: Option<&str>, prefixes: &[(&str, &str)]) -> Option<Copied> {
    let reader = || {
        let reader = N3Reader::new(text, LIMITS);
        match base {
            Some(base) => reader.with_base(iri(base)),
            None => reader,
        }
    };
    let mut writer = N3Writer::new(Vec::new(), WRITE_LIMITS);
    for (label, namespace) in prefixes {
        let label = PrefixLabel::try_new(*label).unwrap();
        writer.write_prefix(&label, &iri(namespace)).await.unwrap();
    }
    let (mut shape, mut input) = (Shape::default(), reader());
    while let Some(item) = input.lend_item().await.ok()? {
        shape.add(&item);
        writer.write_item(&item).await.unwrap();
    }
    Some(Copied {
        text: String::from_utf8(writer.finish().await.unwrap()).unwrap(),
        shape: shape.fingerprint(),
        graph: Graph::read(&mut reader()).await.unwrap(),
    })
}

/// Without prefixes, and with those of the document that the writer accepts.
async fn check(test: &Test) -> usize {
    /// Larger graphs take the exact comparison too long.
    const LARGEST: usize = 20;
    let mut reader = N3Reader::new(test.action.as_slice(), LIMITS).with_base(iri(&test.base));
    while let Ok(Some(_)) = reader.lend_item().await {}
    let declared: Vec<(String, String)> = reader
        .prefixes()
        .iter()
        .filter_map(|binding| {
            let namespace = binding.namespace().as_iri()?;
            Some((
                binding.label().as_str().to_owned(),
                namespace.as_str().to_owned(),
            ))
        })
        .collect();
    let declared: Vec<(&str, &str)> = declared
        .iter()
        .map(|(label, namespace)| (label.as_str(), namespace.as_str()))
        .collect();
    for prefixes in [&[][..], &declared] {
        let Some(first) = copy(&test.action, Some(&test.base), prefixes).await else {
            return 0;
        };
        // The text has only absolute IRIs, so it needs no base.
        let Some(second) = copy(first.text.as_bytes(), None, prefixes).await else {
            panic!("{}: not N3:\n{}", test.name, first.text);
        };
        assert_eq!(first.shape, second.shape, "{}:\n{}", test.name, first.text);
        if first.graph.rows.len() <= LARGEST {
            assert!(first.graph.is_isomorphic(&second.graph), "{}", test.name);
        }
        let extended = ["@for", "<<(", "--ltr", "--rtl", " ~ "];
        if !test.rejected && !extended.iter().any(|syntax| first.text.contains(syntax)) {
            let mut reader =
                N3Reader::new(first.text.as_bytes(), LIMITS).with_dialect(Dialect::Current);
            while reader.lend_item().await.unwrap().is_some() {}
        }
    }
    1
}

/// The number of documents, and of those that are N3 and so were written.
async fn check_all(manifest: Manifest) -> (usize, usize) {
    let mut written = 0;
    for test in &manifest.tests {
        written += check(test).await;
    }
    (manifest.tests.len(), written)
}

fn manifest(suite: &str, directory: &str, file: &str) -> Manifest {
    Manifest::read(
        &format!("{suite}/{directory}/"),
        file,
        &format!("https://w3c.github.io/N3/tests/{directory}/"),
    )
}

const SUITE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite");

#[tokio::test]
async fn n3_parser_suite() {
    let suite = manifest(SUITE, "N3Tests", "manifest-parser.ttl");
    assert_eq!(check_all(suite).await, (230, 209));
}

#[tokio::test]
async fn turtle_suite() {
    let suite = manifest(SUITE, "TurtleTests", "manifest.ttl");
    assert_eq!(check_all(suite).await, (297, 241));
}

#[tokio::test]
async fn turtle_12_suite() {
    assert_eq!(check_all(Manifest::turtle_12()).await, (109, 85));
}

/// Every construct in every combination.
#[tokio::test]
async fn random_documents() {
    const HEADER: &str = "@prefix : <urn:e:> . @prefix a: <urn:e:a/> . \
                          @prefix b: <http://e.org/b#> .\n";
    for seed in 0..1_000 {
        let document = Document::new(seed, HEADER, 1 + usize::try_from(seed % 9).unwrap()).text;
        let first = copy(document.as_bytes(), None, &[]).await;
        let first = first.unwrap_or_else(|| panic!("not N3:\n{document}"));
        let second = copy(first.text.as_bytes(), None, &[]).await;
        let second = second.unwrap_or_else(|| panic!("not N3:\n{document}\n{}", first.text));
        assert_eq!(first.shape, second.shape, "{document}\n{}", first.text);
    }
}

/// Needs the Community Group's `tests` directory in `N3_TESTS`.
#[tokio::test]
#[ignore = "needs a 23 MB download"]
async fn n3_extended_suite() {
    let directory = std::env::var("N3_TESTS").unwrap();
    let suite = manifest(&directory, "N3Tests", "manifest-extended.ttl");
    assert_eq!(check_all(suite).await, (978, 961));
}
