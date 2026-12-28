# Design

This page says what a caller of this crate receives, how it streams, what bounds
its memory, and how to map it to a library such as RDFLib. It was written before
the reader and is kept true to it.

## Which N3

The reader follows the grammar of the
[N3 Community Group](https://github.com/w3c-cg/N3) at commit
`1d29dea774d3e5a97883ebbc8ab033a176ac11b5`, and its test suites at the same commit.
Older documents use syntax that this grammar dropped.

| Syntax | Current grammar | This reader |
| --- | --- | --- |
| `{ … }` formulas in any position | yes | yes |
| `?x` variables | yes | yes |
| Lists and literals in any position | yes | yes |
| Paths `:a!:b^:c` | yes | yes |
| `=`, `=>`, `<=` | yes | yes |
| `is … of`, `has` | yes | yes |
| `<- :p` for an inverse predicate | yes, new | yes |
| `[ id :x … ]` IRI property lists | yes, new | yes |
| `PREFIX`, `BASE` | yes, new | yes |
| `@a`, `@is`, `@of`, `@has`, `@true`, `@false` | dropped | yes |
| `@forAll`, `@forSome` | dropped | yes |
| `@keywords` | dropped | yes |
| Triple terms `<<( … )>>`, reified triples `<< … >>` | not decided | yes |
| Reifiers `~ :r` and annotations `{\| … \|}` | not decided | yes |
| Base directions `"…"@ar--rtl` | not decided | yes |
| `VERSION`, `@version` | no | yes, and ignored |

All of this is an error in the current grammar, so no valid document
changes its meaning because the reader accepts it. A caller that wants an error
instead selects `Dialect::Current`. That holds for the writer too, which otherwise
writes what the data needs.

After `@keywords a, is, of .` only the listed words are keywords. All other bare words are
names in the namespace of the empty prefix, and a keyword that is not listed needs `@`.

RDF 1.2 is read as in Turtle 1.2, with two differences. Any term can be a subject or a
predicate, as elsewhere in N3. And an annotated statement may have formulas and lists.
Inside `<<( … )>>` and `<< … >>`, and after `~`, formulas, lists, paths and property lists
are an error, as in Turtle. `{|` cannot be the start of a formula, because no term
starts with `|`. EYE reads the same syntax, but wants a name after each `~`.

Two rules need a choice:

- `:a <= :b` is `:a log:impliedBy :b` in the current specification. Older tools read
  `:b log:implies :a`: `with_implied_by(ImpliedBy::ReversedImplies)`.
- `:x` without a declared empty prefix is `<#x>` at the same place, and so is `x` after
  `@keywords`. It follows the base: the one that the caller gave, and after each `@base`
  or `BASE` that one. A base that a formula declares stays in force after the formula, for
  `:x` as for `<#x>`. Where no base is in force, `:x` is an error. The specification does
  not say any of this, but its test suite uses such names, and RDFLib 7.6.0 follows the
  base in the same way. `with_implied_default_prefix(false)` makes them an error.

  There is one difference from RDFLib. After `@base <http://a.org/x#f> .`, `:s` is
  `http://a.org/x#s` here, because a reference replaces the fragment of its base (RFC 3986,
  section 5.2). RDFLib gives `http://a.org/x#f#s`, which is not an IRI.

## Items

A pull returns one item:

| Item | Meaning |
| --- | --- |
| `Statement` | Subject, predicate and object, the formula they belong to, and why the statement exists |
| `FormulaStart` | A formula opens, inside the formula `parent` |
| `FormulaEnd` | The formula is complete |
| `Quantifier` | `@forAll` or `@forSome` declares a name in a formula |

### Formulas

Every formula has a `FormulaId`, a number that is unique within the document. The
document itself is `FormulaId::DOCUMENT`. A formula used as a term is
`Term::Formula(id)`.

The statements of a formula are **not** collected. They stream like all others,
between the formula's start and end, and each names its formula. So
`:a :says { :x :y :z } .` arrives as

1. `FormulaStart` 1 in the document
2. `Statement` `:x :y :z` in formula 1
3. `FormulaEnd` 1
4. `Statement` `:a :says` formula 1, in the document

A formula is always complete before the statement that uses it. An empty formula
arrives as a start and an end. A formula of any size takes the same memory; only
the nesting depth counts.

### Variables

`?x` is a variable with the name `x` and the kind `Quick`. The specification gives
it the whole document as its scope.

A name after `@forAll` or `@forSome` is an IRI in the text. From there to the end of
the formula with the declaration, and inside its nested formulas, that IRI is a
variable of the kind `Universal` or `Existential`. Its name is the full IRI, and it
says which formula declared it.

### Blank nodes

A blank node keeps its label. In N3 a blank node belongs to the formula it is written
in: `_:x` in two formulas is two nodes. `BlankNode` therefore carries its formula,
and two blank nodes are equal only if both agree. Nodes without a label (`[ ]`,
lists, paths) get one that no document can write.

### Lists, paths and property lists

These have no terms of their own. As in RDF, a list is a chain of `rdf:first` and
`rdf:rest` statements, and `()` is `rdf:nil`. The path `:a!:b` is a new blank node with
the statement `:a :b` node, and `:a^:b` one with node `:b :a`. These statements belong to
the formula in which the list or path stands, and arrive before the statement that
uses it.

`Statement::origin` tells them apart from statements that the document wrote out:
`Written`, `List`, `Path` or `Reification`. So nothing is lost: a caller with list terms can put them
together again.

### Triple terms and reifiers

`<<( :a :b :c )>>` is `Term::Triple`, and states nothing. Its terms can be triple terms
again, up to 128 levels.

`<< :a :b :c ~ :r >>` stands for `:r`, and `:a :b :c ~ :r {| :d :e |}` states `:a :b :c` and
then says `:d :e` of `:r`. Both give the statement `:r rdf:reifies <<( :a :b :c )>>`, with the
origin `Reification`. Without a name the reifier is a new blank node. The statements
arrive in the order of the text: the one that is annotated, its reifier, and then what
the annotation says.

### Literals

Lexical forms are never changed: `1e3` stays `1e3`. A literal says whether the document
wrote its datatype (`"a"^^xsd:string`) or the syntax implied it (`"a"`, `1`, `true`).

## Streaming

The caller supplies an `AsyncRead`. The reader does no other I/O and starts no
task. It reads only when the bytes it has do not finish an item, so a slow consumer
slows the source.

The parser is a push-down automaton. It takes one token, changes its state, and may
return an item. All state between tokens is explicit, so the parser never has to undo
a step when the input runs out in the middle of a statement, and a pull that is
dropped while it waits loses nothing.

Terms that a later item needs (a subject through its predicate list, for example)
always end in the reverse order of their beginning. They live in one stack-shaped
text buffer, and items borrow from it until the next pull. Once the buffer is warm,
a term takes no allocation.

A statement is returned as soon as the text shows that it is complete. `:a :b "c" .` is
complete at the period. For `:a :b :c.` the reader needs one more byte, because a
name may go on after a period.

## Positions

`error_position` says where reading failed. With `with_item_positions`, `item_position`
also says where each item is written: a statement at its verb, a formula at its braces,
a statement that a list or a path implies at the `(`, `!` or `^`, and a reifier at the
`<<`, `~` or `{|`. The reader then keeps
two places for each open structure, and counts line ends only from the last place it
looked up, so each byte is counted once. Without that option it keeps nothing.

A byte order mark is skipped only as the first three bytes of the document. It counts in
positions, which are those in the source.

## Where a statement ends

`statement_ordinal` numbers the statements directly in the document. It changes when an
item of the next statement arrives. After that, formulas and unlabelled blank nodes of
earlier statements do not come again, so a program that gives each its own identity can
forget them. Labelled blank nodes, and the names of `@forAll` and `@forSome`, can come
again.

A formula belongs to the statement that it is written in, with all that it contains: its
statements have no numbers of their own.

## Comments

With `with_comments`, `take_comments` hands over the comments up to the token that
completed the last item. Each has its text, its position, whether a token comes before it
on its line, and whether an empty line follows. What a comment belongs to is left to the
caller. Without that option comments are skipped as they arrive, at any length.

## Tokens

`N3TokenReader` runs the same scanner and the same parser states as `N3Reader`. Where that
one hands out the item of a step, this one hands out the token, and derives what it tells
from the state before and after the step. So there is no second grammar, and `N3Reader`
does nothing for tokens. The parser still expands names and holds the terms of open
structures, because errors and limits depend on them.

Most facts are known when the token is read. These need more:

| Fact | How it is known |
| --- | --- |
| Whether the first term of a statement is a subject | It always is. What starts a statement and is no subject is a directive, which its word shows |
| Whether `[` starts an IRI property list | The reader looks past white space and comments for the word `id` |
| What a prefix is declared for, at its label | The reader looks past white space and comments for the IRI |
| Whether an empty line follows a comment | The reader looks past white space, up to the end of the first empty line |
| Whether a term starts a path | It is not told, as a formula of any size may come before the `!` or `^`. The operator says so: the term that ended just before it is the first of the path |

What the reader looks past stays in memory, and may not be longer than a token. A comment
may not be either. These are the only documents that `N3Reader` reads and
`N3TokenReader` refuses, with `TokenLimit`.

`Token::gap` says whether an empty line precedes a token. A comment tells what follows it,
but the empty lines between statements without comments would be lost otherwise.

`TokenEnd::spacing` says what must stand between two tokens. The rule depends on their
texts only, so `TokenEnd::of` and `spacing_before` give it also for a text that the
caller changed. White space is needed

- between a name, word, label or variable and a token whose first character a name may
  have: `:a :b`, `a :b`, `:a -1`, `:a .5`. A period that ends a statement needs none;
- between a period and such a token, as `:a.:b` is one name, and a digit may not follow a
  period;
- between `@en` or `@prefix` and a letter, digit or `-`;
- between a number and a digit, `e`, `E` or a number that starts with a period;
- between `""` and a string in `"`, and between `''` and one in `'`;
- after `<=` and `<-`, unless `<`, `"` or `{` follows, as `<=:b>` is an IRI;
- between `<<` and `(`, and between `)` and `>>`, as `<<(` and `)>>` are one token.

A line break is needed after a comment.

`Token::namespace` is what the prefix of a name stands for. The label in a declaration has
the namespace that it gets there, so a formatter that renames prefixes can write the new
label without waiting for the IRI. If no valid IRI follows, the label has none, and the
next pull gives the error.

With `RelativeIris::Kept`, relative IRIs need no base. The reader then accepts what it
accepts with one. It resolves them against a base of its own, only to check them, and tells
nobody the result. A prefix for a relative IRI has a `Namespace::Relative`: the reference
as written, with its escapes decoded. A document may also declare a base that is relative,
which changes what later references mean. So a `RelativeNamespace` counts the relative
bases before it, and two are equal only if they mean the same IRI.

## Limits

The input buffer has 2 KiB by default, set with `with_memory_budget`, and grows only to
hold a longer token.

| Limit | Default | Exceeded |
| --- | --- | --- |
| One token, and one resolved IRI | set by the caller | `TokenLimit` |
| Declared prefixes | set by the caller | `PrefixLimit` |
| Open formulas, lists, property lists, triples and annotations | 10,000 | `NestingLimit` |
| Triple terms in one another | 128, fixed | `NestingLimit` |
| Text of terms held for open structures | 4 MiB, or 32 tokens if that is more; `with_held_text_limit` | `HeldTextLimit` |
| Quantified names in scope | 10,000 | `QuantifierLimit` |
| Words that `@keywords` lists | 64 | `KeywordLimit` |
| Comments that the caller has not taken | set by the caller | `CommentLimit` |

Nesting uses the heap, never the call stack, so its limit may be raised freely. Only the
terms of a triple term are followed by recursion, for which 128 levels are few.

## Mapping to RDFLib

| Reader | RDFLib |
| --- | --- |
| `FormulaStart { formula, .. }` | Make a `QuotedGraph` with a new `BNode` identifier in the same store, and keep it under `formula` |
| `Statement` in `FormulaId::DOCUMENT` | `graph.add(…)` |
| `Statement` in another formula | `quoted[formula].add(…)` |
| `Term::Formula(id)` | `quoted[id]` |
| `FormulaEnd` | Nothing; no statement will follow for it |
| `Quick` variable `x` | `Variable("x")` |
| `Universal` variable | `Variable(…)` of its name, the full IRI. RDFLib keeps only the part after `#` if there is one |
| `Existential` variable | One `BNode` for each name and declaring formula |
| Blank node | One `BNode` for each label and formula |
| `Term::Triple` | None: RDFLib 7.6.0 has no triple terms |
| `=`, `=>` | `owl:sameAs`, `log:implies`, already expanded |
| `<=` | Set `ImpliedBy::ReversedImplies` |

RDFLib refuses a formula as a predicate; the reader returns it.

## Writer

`N3Writer` takes the same items in the same order, so a reader can feed it directly. A
caller can also make the items: the views have public constructors, and `Statement::new`
makes a statement.

### Formulas and lists

The contents of a formula arrive before the statement that uses it, but N3 writes them
inside that statement. So the text of a formula waits until its use. The same holds for
a list, which is written as `( … )` if its links have the origin `List`. `held_bytes`
limits all text that waits, and exceeding it is an error. A formula that is put into
another is not copied, so deep nesting costs no extra time.

N3 cannot refer to a formula or a list a second time. Statements that share one
follow one another and are written as one: `{ … } :p :a , :b ; :q :c .` Any other second use
of a formula is `UnavailableFormula`.

For this, `Statement::form` keeps two facts that say nothing about the meaning:

- `inverse`: the document writes the object first (`{ … } is :p of :a , :b`).
- `nested`: the statement stands in a property list, so the one around it goes on.

Statements that arrive while one with a formula or list as its subject is open, such as
those of `[ … ]` in its object, are written after it. A formula or list that no
statement uses is written as `{ … } .`, which N3 allows.

### RDF 1.2

A triple term is written as `<<( … )>>`, and a reifier as a statement with `rdf:reifies`. That
is what `~` and `{| … |}` mean, and it needs no knowledge of what comes later.

There is one exception. The triple of a statement with a formula or a list cannot be
written a second time. Its reifier then follows the statement: `:a :b { … } ~ :r .` So it must
be written right after that statement and what is said of its other reifiers, as the reader
gives them. Elsewhere such a triple term is an error.

### Plain statements

Most statements have no formula or list, and stand next to none. Their text goes right to
its place: the document's output, or the text of the open formula. The writer keeps the
subject and predicate of the last statement, and compares them with the next before it
spells them, so what repeats is not spelled again. The `Abbreviator` of
[iri-namespace](https://crates.io/crates/iri-namespace) finds the prefixed names. It
remembers the last few namespaces, and the last few IRIs that have no prefix.

### Names

- Blank nodes keep their labels. Those without one get `a` and a number, and a label of
  the document with that form gets another `a`: no two nodes become one. `[ … ]` and
  paths are written as statements about such a node.
- IRIs become prefixed names with the prefixes given to `write_prefix`. The rules are
  those of Turtle, from [iri-namespace](https://crates.io/crates/iri-namespace). There is
  no base: all other IRIs are written in full. Declarations are spelled `@prefix … .`,
  as RDFLib 7.6.0 does not read `PREFIX` in N3.
- `rdf:type`, `owl:sameAs` and `log:implies` become `a`, `=` and `=>`. `log:impliedBy` is
  written as an IRI, because tools disagree about `<=`.
- A variable of `@forAll` or `@forSome` needs its declaration, in an `Item::Quantifier`.
  An IRI that such a declaration makes a variable cannot be written as an IRI, which is
  an error.
- A number or Boolean is written without quotes if its datatype was implied and its
  lexical form implies it. All others keep their quotes and datatype.

### The encoder

`N3Encoder` turns items into text without a sink and without `async`. `N3Writer` holds one
and hands its text to the sink, so there is one implementation. The encoder appends to a
buffer of the caller: plain statements go right into it, and an error leaves it as it was.

After `finish` the text is complete, and the encoder can start another piece. A document
can be put together from pieces of several encoders. Only one declares the prefixes; the
others get them by `with_declared_prefixes`.

### Back-pressure

A call returns once the sink has accepted the text that is ready. The last statement
stays open for the next item. A call that is dropped before it returns stops the writer,
as part of its text may be written.
