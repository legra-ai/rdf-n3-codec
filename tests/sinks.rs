//! Sinks that are slow, stuck or broken.

mod support;

use std::{
    pin::Pin,
    task::{Context, Poll},
};

use rdf_n3_codec::{N3Reader, N3Writer, WriteError};
use support::{LIMITS, WRITE_LIMITS, copy, make::Make};
use tokio::io::AsyncWrite;

/// Takes one byte at a time, and only every other time it is asked.
#[derive(Default)]
struct Slow {
    bytes: Vec<u8>,
    ready: bool,
}

impl AsyncWrite for Slow {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        self.ready = !self.ready;
        if self.ready {
            context.waker().wake_by_ref();
            return Poll::Pending;
        }
        self.bytes.push(bytes[0]);
        Poll::Ready(Ok(1))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

/// A sink that never takes anything, and one that fails.
struct Stuck(bool);

impl AsyncWrite for Stuck {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        if self.0 {
            Poll::Ready(Err(std::io::Error::other("full")))
        } else {
            Poll::Pending
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

#[tokio::test]
async fn a_slow_sink_gets_the_same_text() {
    let document = "@prefix : <urn:e:> .{?x :p (1 2)} => {?x :q [ :r \"é\" ]}. :a :b :c.";
    let read = || N3Reader::new(document.as_bytes(), LIMITS);
    let fast = copy(&mut read(), N3Writer::new(Vec::new(), WRITE_LIMITS))
        .await
        .unwrap();
    let slow = copy(&mut read(), N3Writer::new(Slow::default(), WRITE_LIMITS))
        .await
        .unwrap();
    assert_eq!(slow.bytes, fast);
}

#[tokio::test]
async fn a_failed_or_dropped_write_stops_the_writer() {
    let make = Make::new();
    let item = make.about(make.a());
    let mut writer = N3Writer::new(Stuck(true), WRITE_LIMITS);
    assert!(matches!(
        writer.write_item(&item).await,
        Err(WriteError::Io(_))
    ));
    assert!(matches!(
        writer.write_item(&item).await,
        Err(WriteError::Stopped)
    ));

    let mut writer = N3Writer::new(Stuck(false), WRITE_LIMITS);
    let wait = std::time::Duration::from_millis(1);
    assert!(
        tokio::time::timeout(wait, writer.write_item(&item))
            .await
            .is_err()
    );
    assert!(matches!(
        writer.write_item(&item).await,
        Err(WriteError::Stopped)
    ));
}

/// A finished statement does not wait for the end of the document.
#[tokio::test]
async fn statements_reach_the_sink_at_once() {
    let make = Make::new();
    let mut sink = Vec::new();
    let mut writer = N3Writer::new(&mut sink, WRITE_LIMITS);
    writer.write_item(&make.about(make.a())).await.unwrap();
    drop(writer);
    assert_eq!(sink, b"<urn:a> <urn:a> <urn:a>");
}
