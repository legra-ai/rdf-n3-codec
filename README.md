# rdf-n3-codec

An async, streaming reader for [Notation3](https://w3c-cg.github.io/N3/spec/) (N3).

N3 is Turtle with formulas, variables and rules. This crate reads all of it:
formulas `{ … }` as formulas, `?x` as variables, and lists, literals and formulas in
every position of a statement.

- **It streams.** A statement arrives as soon as its text is complete, also inside a
  formula that is still open. No formula, list or document is ever collected.
- **Its memory is bounded.** The input buffer is 2 KiB by default. All else that the
  reader holds has a limit. Nesting takes heap, never stack.
- **It loses nothing silently.** Lexical forms, blank node labels, and whether a
  datatype or a list was written or implied: all are there. Invalid input is a typed
  error with a position.
- **It reads old and new N3**: the current grammar of the N3 Community Group, and what
  it dropped, such as `@forAll`, `@forSome` and `@keywords`.

The crate does no file or network I/O: the caller supplies an `AsyncRead`. A writer is
planned.

## Example

```rust
use std::num::NonZeroUsize;

use rdf_n3_codec::{Item, N3Reader, ReadLimits, Term};

# #[tokio::main(flavor = "current_thread")]
# async fn main() -> Result<(), Box<dyn std::error::Error>> {
let document = "@prefix : <http://example.org/> .
    { ?x :parent ?y } => { ?y :child ?x } .";
let limits = ReadLimits {
    token_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
    prefixes: 1_000,
};
let mut reader = N3Reader::new(document.as_bytes(), limits);
while let Some(item) = reader.lend_item().await? {
    match item {
        Item::FormulaStart { formula, parent } => println!("{formula} opens in {parent}"),
        Item::Statement(statement) => {
            let (s, p, o) = (statement.subject, statement.predicate, statement.object);
            println!("{}: {s} {p} {o}", statement.formula);
            if let Term::Variable(variable) = s {
                assert!(["x", "y"].contains(&variable.name()));
            }
        }
        Item::FormulaEnd { formula } => println!("{formula} is complete"),
        Item::Quantifier(quantifier) => println!("declares {}", quantifier.variable.name()),
    }
}
# Ok(())
# }
```

It prints:

```text
{1} opens in {0}
{1}: ?x <http://example.org/parent> ?y
{1} is complete
{2} opens in {0}
{2}: ?y <http://example.org/child> ?x
{2} is complete
{0}: {1} <http://www.w3.org/2000/10/swap/log#implies> {2}
```

Items borrow from the reader until the next pull. `Statement::to_generalized` makes an
owned triple of
[rdf-structural-model](https://crates.io/crates/rdf-structural-model).

[The design](https://legra-ai.github.io/rdf-n3-codec/docs/design/) describes the items,
the streaming, the limits, the older syntax, and how to map all of it to RDFLib's
`QuotedGraph` and `Variable`.

## Test suites

CI runs the suites of the N3 Community Group at a pinned commit:

| Suite | Tests | Pass |
| --- | --- | --- |
| N3 parser tests | 214 | 208 |
| N3 extended tests | 871 | 871 |
| Turtle tests, with `Dialect::Current` | 297 | 297 |

[Test results](https://legra-ai.github.io/rdf-n3-codec/docs/test-suites/) lists each test
that does not pass, with its reason. Every document of the parser and Turtle suites is
also read byte by byte, and the shorter ones cut in two at every place, with the same
result.
