# rdf-n3-codec

An async, streaming reader and writer for
[Notation3](https://w3c-cg.github.io/N3/spec/) (N3).

N3 is Turtle with formulas, variables and rules. This crate reads all of it:
formulas `{ … }` as formulas, `?x` as variables, and lists, literals and formulas in
every position of a statement.

- **It streams.** A statement arrives as soon as its text is complete, also inside a
  formula that is still open. No formula, list or document is ever collected.
- **Its memory is bounded.** The input buffer is 2 KiB by default. All else that the
  reader holds has a limit. Nesting takes heap, never stack.
- **It loses nothing silently.** Lexical forms, blank node labels, and whether a
  datatype or a list was written or implied: all are there. Invalid input is a typed
  error with a position. On request (`with_item_positions`), each item has one too, and
  `with_comments` keeps the comments. A byte order mark at the start is skipped.
- **It reads old and new N3**: the current grammar of the N3 Community Group, and what
  it dropped, such as `@forAll`, `@forSome` and `@keywords`.
- **It has RDF 1.2**: triple terms `<<( … )>>`, reified triples `<< … >>`, annotations
  `{| … |}` and base directions `"…"@ar--rtl`, as in Turtle 1.2. N3 itself has not decided
  on these yet, so `Dialect::Current` refuses them, in the reader and in the writer.
- **It writes what it reads.** The writer takes the reader's items, or yours, and puts
  formulas and lists back in their place.

The crate does no file or network I/O: the caller supplies an `AsyncRead` and an
`AsyncWrite`.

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

`N3Reader::statement_ordinal` says which statement of the document an item is written in,
and so where one ends: formulas and unlabelled blank nodes of an earlier one do not come
again. `with_held_text_limit` bounds the text that open statements hold, and
`with_namespace_limit` that of all prefixes and their namespaces.
`with_resolved_iri_limit` bounds a single IRI that a prefix or the base makes longer.

Items borrow from the reader until the next pull. `Statement::to_generalized` makes an
owned triple of
[rdf-structural-model](https://crates.io/crates/rdf-structural-model).

[The design](https://legra-ai.github.io/rdf-n3-codec/docs/design/) describes the items,
the streaming, the limits, the older syntax, and how to map all of it to RDFLib's
`QuotedGraph` and `Variable`.

## Writing

`N3Writer` takes the same items in the same order:

```rust
use std::num::NonZeroUsize;

use iri_namespace::PrefixLabel;
use iri_rfc3987::Iri;
use rdf_n3_codec::{N3Reader, N3Writer, ReadLimits, WriteLimits};

# #[tokio::main(flavor = "current_thread")]
# async fn main() -> Result<(), Box<dyn std::error::Error>> {
let document = "<urn:ex:rule> <urn:ex:says> {
    (?x ?y) <urn:ex:sum> 3 } , {} .";
let size = NonZeroUsize::new(1 << 20).ok_or("zero")?;
let mut reader = N3Reader::new(
    document.as_bytes(),
    ReadLimits { token_bytes: size, prefixes: 1_000 },
);
let mut writer = N3Writer::new(
    Vec::new(),
    WriteLimits { held_bytes: size, prefixes: 1_000 },
);
let namespace = Iri::parse_owned("urn:ex:".to_owned()).map_err(|(error, _)| error)?;
writer.write_prefix(&PrefixLabel::try_new("")?, &namespace).await?;
while let Some(item) = reader.lend_item().await? {
    writer.write_item(&item).await?;
}
assert_eq!(
    String::from_utf8(writer.finish().await?)?,
    "@prefix : <urn:ex:> .\n:rule :says { ( ?x ?y ) :sum 3 . } , { } .\n",
);
# Ok(())
# }
```

A slow sink slows the caller. Only text that waits for its place is held, up to
`held_bytes`: open formulas, and formulas and lists that no statement has used yet.
What N3 cannot say, such as a second use of a formula, is a typed error.

### In memory, without async

`N3Encoder` is the encoder inside the writer. It appends the same text to a `Vec` of the
caller, and does no I/O at all:

```rust
use std::num::NonZeroUsize;

use rdf_n3_codec::{IriView, Item, N3Encoder, Statement, Term, WriteLimits};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let limits = WriteLimits {
    held_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
    prefixes: 100,
};
let mut encoder = N3Encoder::new(limits);
let mut text = Vec::new();
let iri = |text| Term::Iri(IriView::new_unchecked(text));
for object in ["urn:ex:b", "urn:ex:c"] {
    let statement = Statement::new(iri("urn:ex:a"), iri("urn:ex:p"), iri(object));
    encoder.encode_item(&Item::Statement(statement), &mut text)?;
}
encoder.finish(&mut text)?;
assert_eq!(text, b"<urn:ex:a> <urn:ex:p> <urn:ex:b> , <urn:ex:c> .\n");
# Ok(())
# }
```

Several tasks can write one document in pieces: `with_declared_prefixes` gives an encoder
the prefixes that the first piece declares, so that it uses them and does not declare
them again. The documentation of `N3Encoder` shows this.

A program that has checked its IRIs already, or that made them itself, need not parse
them for the writer or the encoder: `IriView::new_unchecked` takes their text as it is.

### Speed

Statements without formulas and lists are written right to their place, and the prefixes
of recent IRIs are remembered. Processor instructions for each of 2.6 million plain
statements, written to memory (macOS on Apple silicon; terms were made before):

| Writer | 7 prefixes | No prefixes |
| --- | --- | --- |
| `N3Encoder` | 1,355 | 907 |
| `N3Writer` | 1,376 | 921 |
| `N3Writer` 0.0.2 | 3,639 | 2,218 |
| `TurtleWriter` of rdf-turtle-codec 0.0.41 | 1,353 | 864 |
| `TurtleSerializer` of oxttl 0.2.6 | 3,024 | 1,959 |

The writer and the encoder themselves held 3 KiB at most.

## Tokens

`N3TokenReader` is for programs that keep how a document is written, such as formatters.
It lends one token at a time, comments among them, and says what the grammar knows of
each:

```rust
use std::num::NonZeroUsize;

use rdf_n3_codec::{Keyword, LineGap, N3TokenReader, ReadLimits, TokenKind};

# #[tokio::main(flavor = "current_thread")]
# async fn main() -> Result<(), Box<dyn std::error::Error>> {
let document = "#Aunts\n{?x <urn:parent> ?y.?y <urn:sister> ?z}=>{?x <urn:aunt> ?z}.  #a rule";
let limits = ReadLimits {
    token_bytes: NonZeroUsize::new(1 << 20).ok_or("zero")?,
    prefixes: 1_000,
};
let mut reader = N3TokenReader::new(document.as_bytes(), limits);
let mut text = String::new();
while let Some(token) = reader.lend_token().await? {
    let implies = token.kind() == TokenKind::Keyword(Keyword::Implies);
    if implies || token.gap() > LineGap::SameLine {
        text.push('\n');
    } else {
        text.push(' ');
    }
    text.push_str(token.text());
}
assert_eq!(
    text.trim_start(),
    "#Aunts\n{ ?x <urn:parent> ?y . ?y <urn:sister> ?z }\n=> { ?x <urn:aunt> ?z } . #a rule",
);
# Ok(())
# }
```

It accepts and refuses the same documents as `N3Reader`, as both use one scanner and one
grammar. `TokenEnd::spacing` says where white space is needed between two tokens, also for
texts that the caller changed. With `with_relative_iris`, a document that does not say its
base is read too.

## As a format for any program

A loader or a validator that takes any `OntologyFormat` of `owl-structural-model`
needs no codec of its own. With the feature `format`, `N3Format` gives the triples of
Notation3 documents, and `RdfFormat` of `owl-rdf-mapping` makes an ontology of them:

```toml
rdf-n3-codec = { version = "0.0", features = ["format"] }
```

This crate depends on no mapping to OWL. An error has its line, and the error of
this crate as its cause. One of the kind `Limit` is about a valid document that needs
more room, and one of the kind `Source` about the bytes that could not be read.

OWL 2 gives no meaning to a formula, such as a rule, or to a variable. A document
with one is refused, with an error of the kind `Refused`, because it would say
something else without it.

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

Every document of the three suites that the reader accepts, 1,411 in all, is also written
and read again, with and without its prefixes, and says the same. For every document,
`N3TokenReader` gives the same error as `N3Reader`, and its tokens make up the text.
