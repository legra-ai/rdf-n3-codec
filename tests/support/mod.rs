//! What several tests need. Each test binary uses a part of it.
#![allow(dead_code, reason = "each test binary uses a part")]

pub mod document;
pub mod graph;
pub mod make;
pub mod manifest;
pub mod random;
pub mod shape;
pub mod turtle;

use std::{
    num::NonZeroUsize,
    pin::Pin,
    task::{Context, Poll},
};

use iri_rfc3987::Iri;
use rdf_n3_codec::{Item, N3Reader, N3Writer, ReadError, ReadLimits, WriteError, WriteLimits};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

pub const LIMITS: ReadLimits = ReadLimits {
    token_bytes: NonZeroUsize::new(1 << 22).unwrap(),
    prefixes: 10_000,
};

pub const WRITE_LIMITS: WriteLimits = WriteLimits {
    held_bytes: NonZeroUsize::new(1 << 24).unwrap(),
    prefixes: 10_000,
};

/// Delivers a document in pieces that end at the given places.
pub struct Pieces<'a> {
    rest: &'a [u8],
    size: usize,
    first: usize,
}

impl<'a> Pieces<'a> {
    /// Pieces of `size` bytes.
    pub fn of(document: &'a [u8], size: usize) -> Self {
        Self {
            rest: document,
            size,
            first: size,
        }
    }

    /// Two pieces, the first with `at` bytes.
    pub fn split(document: &'a [u8], at: usize) -> Self {
        Self {
            rest: document,
            size: usize::MAX,
            first: at.max(1),
        }
    }
}

impl AsyncRead for Pieces<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let count = self.first.min(self.rest.len()).min(buffer.remaining());
        let (now, later) = self.rest.split_at(count);
        buffer.put_slice(now);
        self.rest = later;
        self.first = self.size;
        Poll::Ready(Ok(()))
    }
}

pub fn iri(text: &str) -> Iri<String> {
    Iri::parse_owned(text.to_owned()).unwrap()
}

/// One line for each item.
pub fn describe(item: &Item<'_>) -> String {
    match item {
        Item::FormulaStart { formula, parent } => format!("start {formula} in {parent}"),
        Item::FormulaEnd { formula } => format!("end {formula}"),
        Item::Quantifier(quantifier) => format!("quantifier {:?}", quantifier.variable),
        Item::Statement(s) => format!(
            "{:?} {}: {} {} {}",
            s.origin, s.formula, s.subject, s.predicate, s.object
        ),
    }
}

/// All items, and the error that ended them, if any.
pub async fn drain<R: AsyncRead + Unpin>(
    reader: &mut N3Reader<R>,
) -> (Vec<String>, Option<ReadError>) {
    let mut items = Vec::new();
    loop {
        match reader.lend_item().await {
            Ok(Some(item)) => items.push(describe(&item)),
            Ok(None) => return (items, None),
            Err(error) => return (items, Some(error)),
        }
    }
}

/// The items of a valid document.
pub async fn items(document: &str) -> Vec<String> {
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let (items, error) = drain(&mut reader).await;
    assert!(error.is_none(), "{document}: {error:?}");
    items
}

/// The error of an invalid document.
pub async fn error(document: &str) -> ReadError {
    let mut reader = N3Reader::new(document.as_bytes(), LIMITS);
    let (items, error) = drain(&mut reader).await;
    error.unwrap_or_else(|| panic!("{document} is accepted: {items:?}"))
}

/// Writes all items of `reader` to `writer`.
pub async fn copy<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut N3Reader<R>,
    mut writer: N3Writer<W>,
) -> Result<W, WriteError> {
    while let Some(item) = reader.lend_item().await.unwrap() {
        writer.write_item(&item).await?;
    }
    writer.finish().await
}
