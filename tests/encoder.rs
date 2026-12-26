//! The encoder appends what the writer writes.

mod support;

use std::num::NonZeroUsize;

use iri_namespace::{PrefixLabel, PrefixMap};
use rdf_n3_codec::{
    FormulaId, IriView, Item, N3Encoder, N3Reader, N3Writer, Statement, Term, WriteError,
    WriteLimits,
};
use support::{
    LIMITS, WRITE_LIMITS, describe, iri,
    make::{Make, ONE},
    manifest::Manifest,
    random::Random,
};

const PREFIXES: [(&str, &str); 3] = [("", "urn:e:"), ("a", "urn:e:a/"), ("b", "http://e.org/b#")];

fn known() -> PrefixMap {
    let mut prefixes = PrefixMap::default();
    for (label, namespace) in PREFIXES {
        let label = PrefixLabel::try_new(label.to_owned()).unwrap();
        prefixes.declare(label, iri(namespace)).unwrap();
    }
    prefixes
}

/// Declares the prefixes.
fn header() -> Vec<u8> {
    let mut text = Vec::new();
    let mut encoder = N3Encoder::new(WRITE_LIMITS);
    for (label, namespace) in PREFIXES {
        let label = PrefixLabel::try_new(label).unwrap();
        encoder
            .encode_prefix(&label, &iri(namespace), &mut text)
            .unwrap();
    }
    encoder.finish(&mut text).unwrap();
    text
}

/// Random N3 with everything that a statement may contain.
struct Document {
    random: Random,
    text: String,
}

impl Document {
    fn new(seed: u64, statements: usize) -> Self {
        let mut document = Self {
            random: Random::new(seed),
            text: String::from_utf8(header()).unwrap(),
        };
        document.statements(statements, 3);
        document
    }

    fn statements(&mut self, count: usize, depth: usize) {
        for _ in 0..count {
            self.term(depth);
            for separator in [" ", " ; ", " ; "] {
                self.text.push_str(separator);
                self.verb(depth);
                self.term(depth);
                if self.random.below(3) == 0 {
                    self.text.push_str(" , ");
                    self.term(depth);
                }
                if self.random.below(2) == 0 {
                    break;
                }
            }
            self.text.push_str(" .\n");
        }
    }

    fn verb(&mut self, depth: usize) {
        match self.random.below(8) {
            0 => self.text.push('a'),
            1 => self.text.push_str("=>"),
            2 => {
                self.text.push_str("is ");
                self.term(depth);
                self.text.push_str(" of");
            }
            3 => self.term(depth),
            _ => self
                .text
                .push_str(["a:p", "b:q", "<urn:p>"][self.random.below(3)]),
        }
        self.text.push(' ');
    }

    fn term(&mut self, depth: usize) {
        const PLAIN: [&str; 12] = [
            ":x",
            ":y",
            "a:x",
            "b:x",
            "<urn:o>",
            "_:n",
            "?v",
            "1",
            "true",
            "\"a\\\"b\"",
            "\"é\"@en",
            "\"1\"^^a:t",
        ];
        match self.random.below(if depth == 0 { 6 } else { 9 }) {
            6 => {
                self.text.push_str("{ ");
                let count = self.random.below(3);
                self.statements(count, depth - 1);
                self.text.push_str(" }");
            }
            7 => {
                self.text.push_str("( ");
                for _ in 0..self.random.below(3) {
                    self.term(depth - 1);
                    self.text.push(' ');
                }
                self.text.push(')');
            }
            8 => {
                self.text.push_str("[ :p ");
                self.term(depth - 1);
                self.text.push_str(" ]");
            }
            _ => self.text.push_str(self.random.pick(&PLAIN)),
        }
    }
}

/// Writes and encodes `document`, and compares the text after each item.
async fn compare(document: &[u8]) {
    const BEFORE: &[u8] = b"# the caller's\n";
    let mut reader = N3Reader::new(document, LIMITS).with_base(iri("urn:base"));
    let mut written = BEFORE.to_vec();
    let mut writer = N3Writer::new(&mut written, WRITE_LIMITS);
    let (mut encoder, mut encoded) = (N3Encoder::new(WRITE_LIMITS), BEFORE.to_vec());
    let mut lengths = Vec::new();
    for (label, namespace) in PREFIXES {
        let label = PrefixLabel::try_new(label).unwrap();
        let namespace = iri(namespace);
        writer.write_prefix(&label, &namespace).await.unwrap();
        encoder
            .encode_prefix(&label, &namespace, &mut encoded)
            .unwrap();
    }
    while let Ok(Some(item)) = reader.lend_item().await {
        writer.write_item(&item).await.unwrap();
        encoder.encode_item(&item, &mut encoded).unwrap();
        lengths.push(encoded.len());
    }
    assert!(lengths.is_sorted());
    let finished = writer.finish().await.map(|_| ());
    // A document that breaks off in a formula ends neither.
    match (finished, encoder.finish(&mut encoded)) {
        (Ok(()), Ok(())) | (Err(WriteError::Incomplete), Err(WriteError::Incomplete)) => {}
        other => panic!("{other:?}"),
    }
    assert_eq!(
        String::from_utf8(written).unwrap(),
        String::from_utf8(encoded).unwrap()
    );
}

#[tokio::test]
async fn random_documents_are_encoded_as_they_are_written() {
    for seed in 0..500 {
        let document = Document::new(seed, 20);
        let items = statements(document.text.as_bytes()).await;
        assert!(items.len() >= 20, "{}", document.text);
        compare(document.text.as_bytes()).await;
    }
}

#[tokio::test]
async fn suites_are_encoded_as_they_are_written() {
    const SUITE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite");
    for (directory, file) in [
        ("N3Tests", "manifest-parser.ttl"),
        ("TurtleTests", "manifest.ttl"),
    ] {
        let manifest = Manifest::read(&format!("{SUITE}/{directory}/"), file, "http://e.org/");
        assert!(manifest.tests.len() > 200);
        for test in manifest.tests {
            compare(&test.action).await;
        }
    }
}

async fn statements(document: &[u8]) -> Vec<String> {
    let mut reader = N3Reader::new(document, LIMITS);
    let mut items = Vec::new();
    while let Some(item) = reader.lend_item().await.unwrap() {
        items.push(describe(&item));
    }
    items
}

/// Each piece by an encoder of its own, or two by one encoder.
#[tokio::test]
async fn pieces_make_one_document() {
    let known = known();
    for seed in 0..200 {
        let mut random = Random::new(seed);
        let texts = ["urn:e:x", "urn:e:a/y", "http://e.org/b#z", "urn:other"];
        let rows: Vec<[&str; 3]> = (0..60)
            .map(|_| [(); 3].map(|()| random.pick(&texts)))
            .collect();
        let (mut whole, mut joined) = (header(), header());
        let mut one = N3Encoder::new(WRITE_LIMITS).with_declared_prefixes(&known);
        let mut encoder = one_more(&known);
        for row in &rows {
            let [s, p, o] = row.map(|text| Term::Iri(IriView::new_unchecked(text)));
            let item = Item::Statement(Statement::new(s, p, o));
            one.encode_item(&item, &mut whole).unwrap();
            if random.below(6) == 0 {
                encoder.finish(&mut joined).unwrap();
                if random.below(2) == 0 {
                    encoder = one_more(&known);
                }
            }
            encoder.encode_item(&item, &mut joined).unwrap();
        }
        one.finish(&mut whole).unwrap();
        encoder.finish(&mut joined).unwrap();
        assert_eq!(statements(&whole).await.len(), rows.len());
        assert_eq!(statements(&whole).await, statements(&joined).await);
        let text = String::from_utf8(joined).unwrap();
        assert_eq!(text.matches("@prefix").count(), PREFIXES.len());
        assert!(!text.contains("<urn:e:x>"), "{text}");
    }
}

fn one_more(prefixes: &PrefixMap) -> N3Encoder {
    N3Encoder::new(WRITE_LIMITS).with_declared_prefixes(prefixes)
}

#[test]
fn an_error_leaves_the_text_as_it_was() {
    let make = Make::new();
    let start = Item::FormulaStart {
        formula: ONE,
        parent: FormulaId::DOCUMENT,
    };
    // The object is refused after the rest of the statement was encoded.
    let refused = Item::Statement(Statement::new(
        make.first(),
        make.a(),
        Term::BlankNode(rdf_n3_codec::BlankNodeView::new(FormulaId::DOCUMENT, "a b")),
    ));
    let mut encoder = N3Encoder::new(WRITE_LIMITS);
    let mut text = b"before ".to_vec();
    encoder
        .encode_item(&make.about(make.a()), &mut text)
        .unwrap();
    let before = text.clone();
    let error = encoder.encode_item(&refused, &mut text).unwrap_err();
    assert!(matches!(error, WriteError::BlankNodeLabel(_)), "{error}");
    assert_eq!(text, before);
    let error = encoder.finish(&mut text).unwrap_err();
    assert!(matches!(error, WriteError::Stopped), "{error}");
    assert_eq!(text, before);

    let mut encoder = N3Encoder::new(WRITE_LIMITS);
    encoder.encode_item(&start, &mut text).unwrap();
    let error = encoder.finish(&mut text).unwrap_err();
    assert!(matches!(error, WriteError::Incomplete), "{error}");
    assert_eq!(text, before);
}

/// Only what waits counts, not what the caller has already.
#[test]
fn the_limit_is_for_text_that_waits() {
    let make = Make::new();
    let limits = WriteLimits {
        held_bytes: NonZeroUsize::new(64).unwrap(),
        prefixes: 1,
    };
    let mut encoder = N3Encoder::new(limits);
    let mut text = vec![b'\n'; 1_000];
    for _ in 0..100 {
        encoder
            .encode_item(&make.about(make.a()), &mut text)
            .unwrap();
    }
    let start = Item::FormulaStart {
        formula: ONE,
        parent: FormulaId::DOCUMENT,
    };
    encoder.encode_item(&start, &mut text).unwrap();
    let before = text.len();
    let inside = Item::Statement(Statement::new(make.a(), make.a(), make.a()).in_formula(ONE));
    let error = (0..100)
        .find_map(|_| encoder.encode_item(&inside, &mut text).err())
        .unwrap();
    assert!(
        matches!(error, WriteError::HeldTextLimit { limit: 64 }),
        "{error}"
    );
    assert_eq!(text.len(), before);
}

#[tokio::test]
async fn declared_prefixes_keep_to_the_limit() {
    let make = Make::new();
    let mut prefixes = PrefixMap::default();
    for (label, namespace) in [("a.", "urn:"), ("u", "urn:"), ("late", "urn:a")] {
        let label = PrefixLabel::try_new(label.to_owned());
        if let Ok(label) = label {
            prefixes.declare(label, iri(namespace)).unwrap();
        }
    }
    let limits = WriteLimits {
        prefixes: 1,
        ..WRITE_LIMITS
    };
    let encoder = || N3Encoder::new(limits).with_declared_prefixes(&prefixes);
    let mut text = Vec::new();
    let mut appending = encoder();
    appending
        .encode_item(&make.about(make.a()), &mut text)
        .unwrap();
    appending.finish(&mut text).unwrap();
    assert_eq!(text, b"u:a u:a u:a .\n");

    let mut writer = N3Writer::with_encoder(Vec::new(), encoder());
    writer.write_item(&make.about(make.a())).await.unwrap();
    assert_eq!(writer.finish().await.unwrap(), text);
    let mut writer = N3Writer::new(Vec::new(), limits).with_declared_prefixes(&prefixes);
    writer.write_item(&make.about(make.a())).await.unwrap();
    assert_eq!(writer.finish().await.unwrap(), text);
}

#[test]
fn an_encoder_can_move_to_another_task() {
    fn sent<T: Send + 'static>(_: T) {}
    sent(N3Encoder::new(WRITE_LIMITS));
}
