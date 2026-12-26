//! Comments, for a caller that keeps them.

mod support;

use std::num::NonZeroUsize;

use rdf_n3_codec::{Comment, MemoryBudget, N3Reader, ReadError};
use support::{LIMITS, Pieces, describe, manifest::Manifest};

const LIMIT: NonZeroUsize = NonZeroUsize::new(1 << 16).unwrap();

/// What is read: comments as `line: text`, marked `beside` or `above`, and
/// `detached`; items as `=`.
async fn read(document: &[u8], piece: usize) -> Vec<String> {
    let mut reader = N3Reader::new(Pieces::of(document, piece), LIMITS)
        .with_memory_budget(MemoryBudget::new(512))
        .unwrap()
        .with_comments(LIMIT);
    let mut lines = Vec::new();
    loop {
        let item = reader.lend_item().await.unwrap().is_some();
        for comment in reader.take_comments() {
            let position = comment.position();
            let start = usize::try_from(position.byte_offset()).unwrap();
            assert_eq!(document[start], b'#');
            assert!(document[start + 1..].starts_with(comment.text().as_bytes()));
            let place = if comment.is_beside() {
                "beside"
            } else {
                "above"
            };
            let detached = if comment.is_detached() {
                " detached"
            } else {
                ""
            };
            let line = position.line();
            lines.push(format!("{line}:{} {place}{detached}", comment.text()));
        }
        if !item {
            return lines;
        }
        lines.push("=".to_owned());
    }
}

async fn check(document: &str, expected: &[&str]) {
    for piece in [1, 2, 7, 4096] {
        assert_eq!(
            read(document.as_bytes(), piece).await,
            expected,
            "{piece}: {document:?}"
        );
    }
}

#[tokio::test]
async fn comments_arrive_with_the_item_after_them() {
    check(
        "# title\n\n# a rule\n{ ?x <urn:p> ?y # inside\n} => { } . # beside\n# end",
        &[
            "1: title above detached",
            "3: a rule above",
            "=",
            "4: inside beside",
            "=",
            "=",
            "=",
            "=",
            "=",
            "5: beside beside",
            "6: end above",
        ],
    )
    .await;
}

#[tokio::test]
async fn an_empty_line_may_hold_white_space_and_any_line_end() {
    check(
        "#a\r\n \t\r\n#b\r\n#c\r\r#d\n \n",
        &[
            "1:a above detached",
            "3:b above",
            "4:c above detached",
            "4:d above detached",
        ],
    )
    .await;
}

/// A form feed ends a comment, but not the line.
#[tokio::test]
async fn what_stands_before_a_comment_on_its_line() {
    check(
        "<urn:a> <urn:b> 1 #x\x0c#y\n.#z",
        &["1:x beside", "1:y beside", "=", "2:z beside"],
    )
    .await;
    check("#x\x0c#y\n", &["1:x above", "1:y above"]).await;
    check(
        "<urn:a># a\n<urn:b> \"\"\"x\n\"\"\"# b\n. ",
        &["1: a beside", "3: b beside", "="],
    )
    .await;
}

#[tokio::test]
async fn a_mark_at_the_start_is_no_text_before_a_comment() {
    check("\u{feff}#\u{e9}\u{1f600}\n", &["1:\u{e9}\u{1f600} above"]).await;
}

#[tokio::test]
async fn hashes_in_terms_start_no_comment() {
    check(
        "<urn:a#b> <urn:c> \"# no\" . # yes",
        &["=", "1: yes beside"],
    )
    .await;
}

#[tokio::test]
async fn comments_that_are_not_taken_are_bounded() {
    let each = size_of::<Comment>();
    let document = "#1234\n#1234\n#1234\n";
    for (limit, expected) in [
        (3 * each + 12, None),
        // Byte 16 is the last digit; byte 12 is the last `#`.
        (3 * each + 11, Some(16)),
        (3 * each - 1, Some(12)),
    ] {
        for piece in [1, 3, 4096] {
            let mut reader = N3Reader::new(Pieces::of(document.as_bytes(), piece), LIMITS)
                .with_comments(NonZeroUsize::new(limit).unwrap());
            let result = reader.lend_item().await;
            match expected {
                None => assert!(result.unwrap().is_none()),
                Some(offset) => {
                    assert!(
                        matches!(result, Err(ReadError::CommentLimit { limit: l }) if l == limit)
                    );
                    assert_eq!(reader.error_position().unwrap().byte_offset(), offset);
                }
            }
        }
    }
}

#[tokio::test]
async fn nothing_is_kept_unless_asked() {
    let mut reader = N3Reader::new(&b"# a\n<urn:a> ."[..], LIMITS);
    assert!(reader.lend_item().await.unwrap().is_none());
    assert!(reader.take_comments().is_empty());
}

/// Keeping comments changes neither items nor errors.
#[tokio::test]
async fn the_suites_read_the_same_with_comments() {
    let suite = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/suite/");
    let mut kept = 0;
    for (directory, file) in [
        ("N3Tests/", "manifest-parser.ttl"),
        ("TurtleTests/", "manifest.ttl"),
    ] {
        let web = format!("https://w3c.github.io/N3/tests/{directory}");
        for test in Manifest::read(&format!("{suite}{directory}"), file, &web).tests {
            let reader = || {
                N3Reader::new(test.action.as_slice(), LIMITS).with_base(support::iri(&test.base))
            };
            let (mut plain, mut keeping) = (reader(), reader().with_comments(LIMIT));
            loop {
                let one = plain
                    .lend_item()
                    .await
                    .map(|item| item.map(|item| describe(&item)));
                let other = keeping
                    .lend_item()
                    .await
                    .map(|item| item.map(|item| describe(&item)));
                assert_eq!(format!("{one:?}"), format!("{other:?}"), "{}", test.name);
                kept += keeping.take_comments().len();
                if !matches!(one, Ok(Some(_))) {
                    break;
                }
            }
            assert_eq!(
                plain.error_position(),
                keeping.error_position(),
                "{}",
                test.name
            );
        }
    }
    assert!(kept > 500, "{kept}");
}
