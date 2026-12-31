//! Long tokens that arrive in small pieces.

mod support;

use std::num::NonZeroUsize;

use rdf_n3_codec::{DocumentPosition, N3Reader, N3TokenReader, ReadLimits};
use support::{Pieces, drain};

type Outcome = (Vec<String>, Option<String>, Option<DocumentPosition>);

fn limits(token_bytes: usize) -> ReadLimits {
    ReadLimits {
        token_bytes: NonZeroUsize::new(token_bytes).unwrap(),
        prefixes: 8,
    }
}

async fn items(text: &str, size: usize) -> Outcome {
    let mut reader = N3Reader::new(Pieces::of(text.as_bytes(), size), limits(4096));
    let (items, error) = drain(&mut reader).await;
    (
        items,
        error.map(|error| format!("{error:?}")),
        reader.error_position(),
    )
}

async fn tokens(text: &str, size: usize) -> Outcome {
    let mut reader = N3TokenReader::new(Pieces::of(text.as_bytes(), size), limits(4096));
    let mut tokens = Vec::new();
    let error = loop {
        match reader.lend_token().await {
            Ok(Some(token)) => tokens.push(format!("{token:?}")),
            Ok(None) => break None,
            Err(error) => break Some(format!("{error:?}")),
        }
    };
    (tokens, error, reader.error_position())
}

/// Tokens of about `length` bytes, of every kind that has no fixed text.
fn long_tokens(length: usize) -> Vec<String> {
    let long = "a".repeat(length);
    vec![
        format!("\"{long}\""),
        format!("'{}'", "\\'\\\\\"é".repeat(length / 8)),
        format!("\"\"\"{}\"\"\"", "a\"\"\\\"\n".repeat(length / 6)),
        format!("<urn:{long}>"),
        format!("<urn:{}>", "\\u00e9".repeat(length / 6)),
        format!("<=urn:{long}>"),
        format!("<-{long}"),
        format!("e:{long}"),
        format!("e:{}", "\\-.b:%20é".repeat(length / 10)),
        format!(":{long}\\~"),
        format!("{long}:b"),
        format!("{long}é"),
        format!("?{long}"),
        format!("_:{}", "a.b".repeat(length / 3)),
        format!("@{long}"),
        format!("\"a\"@en-x{}", "-abcdefg".repeat(length / 8)),
        format!("\"a\"@en-x{}--ltr", "-abcdefg".repeat(length / 8)),
        format!("\"a\"^^<urn:{long}>"),
        "1".repeat(length),
        format!("-1.{}", "0".repeat(length)),
        format!("+.{}e-10", "1".repeat(length)),
        format!("[id{long}"),
        format!("[id{}", "é.".repeat(length / 3)),
    ]
}

/// What may follow a token without a space, and what may not.
const NEXT: [&str; 38] = [
    " ", "\n", "\r\n", ".", ".\n", "..", ",", ";", "=", "=>", "<=", "<-", "<u>", "<<", "!", "^",
    "^^", "?v", "{", "{|", "}", "|}", "[", "]", "(", ")", ")>>", ">", "~", "\"", "'", "#c\n", "@",
    ":", "%", "\\", "×", "/",
];

#[tokio::test]
async fn pieces_of_any_size_give_the_same_result() {
    let mut without_error = 0;
    for token in long_tokens(300) {
        for next in NEXT {
            let text = format!(
                "@prefix e: <urn:e:>. @prefix : <urn:d:>.\ne:s e:p {token}{next} e:x. e:y e:z 1."
            );
            let whole = items(&text, usize::MAX).await;
            let written = tokens(&text, usize::MAX).await;
            without_error += usize::from(whole.1.is_none());
            for size in [1, 7, 100] {
                assert_eq!(items(&text, size).await, whole, "{size} {text}");
                assert_eq!(tokens(&text, size).await, written, "{size} {text}");
            }
        }
        for end in ["", ".", "\\", "%", "-", "é", "\"\""] {
            let text = format!("@prefix e: <urn:e:>. e:s e:p {token}{end}");
            let whole = items(&text, usize::MAX).await;
            for size in [1, 7, 100] {
                assert_eq!(items(&text, size).await, whole, "{size} {text}");
            }
        }
    }
    assert!(without_error > 50, "{without_error} documents are valid");
}

/// Scanning a token again from its start after each read would look at
/// 500 GB for each of these, which takes minutes.
#[tokio::test]
async fn long_tokens_in_small_pieces_are_read_in_linear_time() {
    let long = "x".repeat(8 << 20);
    for object in [
        format!("\"{long}\""),
        format!("e:{long}"),
        format!("[ idé{long}:p 1 ]"),
    ] {
        let text = format!("@prefix e: <urn:e:>. @prefix idé{long}: <urn:i:>. e:s e:p {object} .");
        let source = Pieces::of(text.as_bytes(), 64);
        // One of the prefixes is as long as the token.
        let mut reader = N3Reader::new(source, limits(16 << 20)).with_namespace_limit(16 << 20);
        let (items, error) = drain(&mut reader).await;
        assert!(error.is_none(), "{error:?}");
        assert!(!items.is_empty());
    }
}
