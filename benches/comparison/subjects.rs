//! The readers that are compared. All read from an `AsyncRead` in one task,
//! apart from oxttl's reader of slices.

use std::{hint::black_box, num::NonZeroUsize};

use iri_namespace::PrefixLabel;
use iri_rfc3987::Iri;
use oxrdf::{NamedOrBlankNode, Triple};
use oxttl::{N3Parser, TurtleSerializer, n3::N3Term};
use rdf_n3_codec::{Item, N3Reader, N3Writer, ReadLimits, WriteLimits};

use crate::documents::Document;

const BASE: &str = "http://example.org/document";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Subject {
    /// Terms borrowed from the reader.
    Lent,
    /// An owned triple for each statement, as oxttl gives.
    Owned,
    OxttlAsync,
    OxttlSlice,
    /// Reads and writes, with the prefixes of the document.
    Copy,
    /// The same with oxttl's Turtle writer, as it has none for N3.
    OxttlCopy,
}

impl Subject {
    pub const ALL: [Self; 6] = [
        Self::Lent,
        Self::Owned,
        Self::OxttlAsync,
        Self::OxttlSlice,
        Self::Copy,
        Self::OxttlCopy,
    ];
    const PREFIXES: [(&str, &str); 3] = [
        ("ex", "http://example.org/vocab#"),
        ("res", "http://example.org/resource/"),
        ("xsd", "http://www.w3.org/2001/XMLSchema#"),
    ];

    /// Whether the subject can do its work with `document`: Turtle has no
    /// formulas.
    pub fn takes(self, document: &Document) -> bool {
        document.name == "data" || !matches!(self, Self::Copy | Self::OxttlCopy)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Lent => "rdf-n3-codec",
            Self::Owned => "rdf-n3-codec-owned",
            Self::OxttlAsync => "oxttl-async",
            Self::OxttlSlice => "oxttl-slice",
            Self::Copy => "rdf-n3-codec-copy",
            Self::OxttlCopy => "oxttl-copy",
        }
    }

    pub const fn side(self) -> &'static str {
        match self {
            Self::Lent | Self::Owned | Self::Copy => "ours",
            Self::OxttlAsync | Self::OxttlSlice | Self::OxttlCopy => "competitor",
        }
    }

    /// Reads the document and returns the number of statements.
    pub fn read(self, document: &Document) -> usize {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime")
            .block_on(async {
                let text = document.text.as_bytes();
                match self {
                    Self::Lent => Self::ours(text, false).await,
                    Self::Owned => Self::ours(text, true).await,
                    Self::OxttlAsync => {
                        let mut reader = Self::oxttl().for_tokio_async_reader(text);
                        let mut statements = 0;
                        while let Some(quad) = reader.next().await {
                            black_box(quad.expect("a valid document"));
                            statements += 1;
                        }
                        statements
                    }
                    Self::OxttlSlice => Self::oxttl()
                        .for_slice(text)
                        .inspect(|quad| {
                            black_box(quad.as_ref().expect("a valid document"));
                        })
                        .count(),
                    Self::Copy => Self::copy(text).await,
                    Self::OxttlCopy => Self::oxttl_copy(text).await,
                }
            })
    }

    fn oxttl() -> N3Parser {
        N3Parser::new().with_base_iri(BASE).expect("an IRI")
    }

    const LIMIT: NonZeroUsize = NonZeroUsize::new(1 << 24).expect("not zero");

    async fn copy(text: &[u8]) -> usize {
        let limits = ReadLimits {
            token_bytes: Self::LIMIT,
            prefixes: 10_000,
        };
        let mut reader = N3Reader::new(text, limits);
        let limits = WriteLimits {
            held_bytes: Self::LIMIT,
            prefixes: 10_000,
        };
        let mut writer = N3Writer::new(tokio::io::sink(), limits);
        for (label, namespace) in Self::PREFIXES {
            let label = PrefixLabel::try_new(label).expect("a label");
            let namespace = Iri::parse_owned(namespace.to_owned()).expect("an IRI");
            let declared = writer.write_prefix(&label, &namespace).await;
            declared.expect("a prefix");
        }
        let mut statements = 0;
        while let Some(item) = reader.lend_item().await.expect("a valid document") {
            writer.write_item(&item).await.expect("a valid item");
            statements += usize::from(matches!(item, Item::Statement(_)));
        }
        writer.finish().await.expect("a complete document");
        statements
    }

    async fn oxttl_copy(text: &[u8]) -> usize {
        let mut reader = Self::oxttl().for_tokio_async_reader(text);
        let mut writer = TurtleSerializer::new();
        for (label, namespace) in Self::PREFIXES {
            writer = writer.with_prefix(label, namespace).expect("an IRI");
        }
        let mut writer = writer.for_tokio_async_writer(tokio::io::sink());
        let mut statements = 0;
        while let Some(quad) = reader.next().await {
            let quad = quad.expect("a valid document");
            let subject: NamedOrBlankNode = match quad.subject {
                N3Term::NamedNode(iri) => iri.into(),
                N3Term::BlankNode(node) => node.into(),
                _ => unreachable!("the document is Turtle"),
            };
            let N3Term::NamedNode(predicate) = quad.predicate else {
                unreachable!("the document is Turtle")
            };
            let object: oxrdf::Term = match quad.object {
                N3Term::NamedNode(iri) => iri.into(),
                N3Term::BlankNode(node) => node.into(),
                N3Term::Literal(literal) => literal.into(),
                _ => unreachable!("the document is Turtle"),
            };
            let triple = Triple::new(subject, predicate, object);
            writer.serialize_triple(&triple).await.expect("a sink");
            statements += 1;
        }
        writer.finish().await.expect("a sink");
        statements
    }

    async fn ours(text: &[u8], owned: bool) -> usize {
        let limits = ReadLimits {
            token_bytes: Self::LIMIT,
            prefixes: 10_000,
        };
        let base = Iri::parse_owned(BASE.to_owned()).expect("an IRI");
        let scope = base.clone();
        let mut reader = N3Reader::new(text, limits).with_base(base);
        let mut statements = 0;
        while let Some(item) = reader.lend_item().await.expect("a valid document") {
            if let Item::Statement(statement) = black_box(item) {
                if owned {
                    black_box(statement.to_generalized(&scope).expect("valid terms"));
                }
                statements += 1;
            }
        }
        statements
    }
}
