//! Deep nesting takes heap, never stack.

mod support;

use rdf_n3_codec::{N3Reader, N3Writer, ReadError, TripleView, WriteLimits};
use support::{LIMITS, Pieces, copy};

/// Runs on a stack of 1 MiB, and returns the number of items.
fn count(document: String, limit: usize) -> Result<usize, ReadError> {
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap()
                .block_on(async {
                    let input = Pieces::of(document.as_bytes(), 1 << 16);
                    let mut reader = N3Reader::new(input, LIMITS).with_nesting_limit(limit);
                    let mut items = 0;
                    while reader.lend_item().await?.is_some() {
                        items += 1;
                    }
                    Ok(items)
                })
        })
        .unwrap()
        .join()
        .unwrap()
}

/// Reads and writes on a stack of 1 MiB, and returns the text.
fn copied(document: String) -> String {
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap()
                .block_on(async {
                    let mut reader =
                        N3Reader::new(document.as_bytes(), LIMITS).with_nesting_limit(LEVELS);
                    let limits = WriteLimits {
                        held_bytes: LIMITS.token_bytes.saturating_mul(LIMITS.token_bytes),
                        prefixes: 0,
                    };
                    let writer = N3Writer::new(Vec::new(), limits).with_nesting_limit(LEVELS);
                    String::from_utf8(copy(&mut reader, writer).await.unwrap()).unwrap()
                })
        })
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn deep_items_are_written() {
    let formulas = nested("{ <urn:a> <urn:b> ", "<urn:c>", " . }", LEVELS);
    assert_eq!(copied(formulas.clone()), format!("{formulas}\n"));
    let first = nested("{ ", "<urn:a> <urn:b> <urn:c>", " . }", LEVELS);
    assert_eq!(copied(first.clone()), format!("{first}\n"));
    let lists = nested("( ", "()", " )", LEVELS - 1);
    assert_eq!(copied(lists.clone()), format!("{lists}\n"));
    let long = format!("( {}) .", "1 ".repeat(LEVELS));
    assert_eq!(copied(long.clone()), format!("{long}\n"));
    let all = nested("( { [ <urn:p> <urn:x>!", "<urn:y>", " ] } )", LEVELS / 3);
    assert!(copied(all).len() > LEVELS);
}

/// `open` and `close` around `middle`, `levels` times.
fn nested(open: &str, middle: &str, close: &str, levels: usize) -> String {
    format!("{}{middle}{} .", open.repeat(levels), close.repeat(levels))
}

const LEVELS: usize = 200_000;

#[test]
fn formulas() {
    let document = nested("{ <urn:a> <urn:b> ", "<urn:c>", " }", LEVELS);
    assert_eq!(count(document, LEVELS).unwrap(), 3 * LEVELS);
}

#[test]
fn lists() {
    let document = nested("(", "", ")", LEVELS);
    assert_eq!(count(document, LEVELS).unwrap(), 2 * (LEVELS - 1));
}

#[test]
fn property_lists() {
    let document = nested("[ <urn:p> ", "1", " ]", LEVELS);
    assert_eq!(count(document, LEVELS).unwrap(), LEVELS);
}

#[test]
fn all_kinds_with_paths() {
    let document = nested("( { [ <urn:p> <urn:x>!", "<urn:y>", " ] } )", LEVELS / 3);
    assert!(count(document, LEVELS).unwrap() > LEVELS);
}

#[test]
fn long_paths_and_lists_need_no_nesting() {
    let path = format!("<urn:a>{} .", "!<urn:b>".repeat(LEVELS));
    assert_eq!(count(path, 0).unwrap(), LEVELS);
    let list = format!("({}) .", "1 ".repeat(LEVELS));
    assert_eq!(count(list, 1).unwrap(), 2 * LEVELS);
}

#[test]
fn the_limit_is_exact() {
    for (open, close) in [("{ 1 2 ", " }"), ("(", ")"), ("[ 1 ", " ]")] {
        assert!(count(nested(open, "3", close, 10), 10).is_ok());
        let error = count(nested(open, "3", close, 11), 10).unwrap_err();
        assert!(
            matches!(error, ReadError::NestingLimit { limit: 10 }),
            "{error:?}"
        );
    }
    let levels = N3Reader::<&[u8]>::DEFAULT_NESTING_LIMIT + 1;
    let deep = count(nested("(", "", ")", levels), levels - 1);
    assert!(matches!(deep, Err(ReadError::NestingLimit { .. })));
}

#[test]
fn triples_nest() {
    let deepest = TripleView::DEEPEST;
    let term = |levels| {
        nested("<urn:a> <urn:b> <<( ", "<urn:x> <urn:y> 1", " )>>", 1).replace(
            "1 )>>",
            &format!(
                "{}1{} )>>",
                "<<( <urn:x> <urn:y> ".repeat(levels - 1),
                " )>>".repeat(levels - 1)
            ),
        )
    };
    let text = term(deepest);
    assert_eq!(copied(text.clone()), format!("{text}\n"));
    let error = count(term(deepest + 1), LEVELS).unwrap_err();
    assert!(matches!(error, ReadError::NestingLimit { limit } if limit == deepest));

    // Reified triples and annotations only name a triple.
    let reified = nested("<< <urn:a> <urn:b> ", "1", " >>", LEVELS);
    assert_eq!(count(reified, LEVELS).unwrap(), LEVELS);
    let annotated = nested("<urn:a> <urn:b> 1 ", "", "", 1)
        .replace(" .", &"{| <urn:b> 1 ".repeat(LEVELS))
        + &"|} ".repeat(LEVELS)
        + ".";
    assert_eq!(count(annotated, LEVELS).unwrap(), 2 * LEVELS + 1);
    for (open, close) in [("<< 1 2 ", " >>"), ("<<( 1 2 ", " )>>")] {
        assert!(count(nested(open, "3", close, 10), 10).is_ok());
        let error = count(nested(open, "3", close, 11), 10).unwrap_err();
        assert!(matches!(error, ReadError::NestingLimit { limit: 10 }));
    }
}
