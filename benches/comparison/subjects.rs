//! The readers that are compared. All read from an `AsyncRead` in one task,
//! apart from oxttl's reader of slices.

use std::{hint::black_box, num::NonZeroUsize};

use iri_rfc3987::Iri;
use oxttl::N3Parser;
use rdf_n3_codec::{Item, N3Reader, ReadLimits};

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
}

impl Subject {
    pub const ALL: [Self; 4] = [Self::Lent, Self::Owned, Self::OxttlAsync, Self::OxttlSlice];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Lent => "rdf-n3-codec",
            Self::Owned => "rdf-n3-codec-owned",
            Self::OxttlAsync => "oxttl-async",
            Self::OxttlSlice => "oxttl-slice",
        }
    }

    pub const fn side(self) -> &'static str {
        match self {
            Self::Lent | Self::Owned => "ours",
            Self::OxttlAsync | Self::OxttlSlice => "competitor",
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
                }
            })
    }

    fn oxttl() -> N3Parser {
        N3Parser::new().with_base_iri(BASE).expect("an IRI")
    }

    async fn ours(text: &[u8], owned: bool) -> usize {
        let limits = ReadLimits {
            token_bytes: NonZeroUsize::new(1 << 24).expect("not zero"),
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
