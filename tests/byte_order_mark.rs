//! A byte order mark at the start of the document.

mod support;

use rdf_n3_codec::{N3Reader, ReadError};
use support::{LIMITS, Pieces, drain};

const BODY: &str = "<urn:a> <urn:b> 1 .\n<urn:a> <urn:b> { } .";

/// The items, whether an error ended them, and the line and byte of it.
async fn read(document: &[u8], piece: usize) -> (Vec<String>, Option<ReadError>, Option<[u64; 2]>) {
    let mut reader = N3Reader::new(Pieces::of(document, piece), LIMITS);
    let (items, error) = drain(&mut reader).await;
    let place = reader.error_position();
    let place = place.map(|place| [place.line().get(), place.byte_offset()]);
    (items, error, place)
}

#[tokio::test]
async fn one_mark_at_the_start_is_skipped() {
    let expected = read(BODY.as_bytes(), 4096).await.0;
    for piece in [1, 2, 3, 4, 4096] {
        let (items, error, _) = read(format!("\u{feff}{BODY}").as_bytes(), piece).await;
        assert!(error.is_none(), "{error:?}");
        assert_eq!(items, expected, "in pieces of {piece}");
        for empty in ["\u{feff}", "\u{feff}# only a comment", "\u{feff}\n"] {
            let (items, error, _) = read(empty.as_bytes(), piece).await;
            assert!(items.is_empty() && error.is_none(), "{error:?}");
        }
    }
}

/// Positions are those in the source, where the mark takes three bytes.
#[tokio::test]
async fn positions_count_the_mark() {
    for piece in [1, 2, 3, 4096] {
        let (_, error, place) = read("\u{feff}] ".as_bytes(), piece).await;
        assert!(matches!(error, Some(ReadError::Syntax(_))));
        assert_eq!(place, Some([1, 3]));
        let (_, _, place) = read("\u{feff}<urn:a> <urn:b> 1 .\n ]".as_bytes(), piece).await;
        assert_eq!(place, Some([2, 24]));
    }
}

#[tokio::test]
async fn a_mark_anywhere_else_is_no_white_space() {
    for piece in [1, 2, 4096] {
        for (document, offset) in [
            ("\u{feff}\u{feff}<urn:a> <urn:b> 1 .", 3),
            (" \u{feff}<urn:a> <urn:b> 1 .", 1),
            ("<urn:a> \u{feff} <urn:b> 1 .", 8),
        ] {
            let (_, error, place) = read(document.as_bytes(), piece).await;
            assert!(matches!(error, Some(ReadError::Syntax(_))), "{error:?}");
            assert_eq!(place, Some([1, offset]), "{document:?}");
        }
        // The start of a mark, and another character that starts like one.
        for bytes in [&b"\xEF"[..], b"\xEF\xBB", b"\xEF\xBB\xBE", b"\xEF\xBC\x8E"] {
            let (_, error, place) = read(bytes, piece).await;
            assert!(error.is_some());
            assert_eq!(place, Some([1, 0]), "{bytes:?}");
        }
    }
}
