# Test suites

The suites are those of the [N3 Community Group](https://github.com/w3c-cg/N3) at commit
`1d29dea774d3e5a97883ebbc8ab033a176ac11b5`. CI fails if a test that passed no longer does,
and also if a test in the lists below starts to pass.

| Suite | Tests | Pass |
| --- | --- | --- |
| `N3Tests/manifest-parser.ttl` | 214 | 208 |
| `N3Tests/manifest-extended.ttl` | 871 | 871 |
| `TurtleTests/manifest.ttl`, `Dialect::Current` | 297 | 297 |
| `TurtleTests/manifest.ttl`, `Dialect::Extended` | 297 | 292 |

The 89 reasoner tests need a reasoner and are out of scope.

## N3 parser tests that do not pass

| Test | Reason |
| --- | --- |
| `cwm_syntax_numbers.n3` | The expected result changes the spelling of numbers: `2` for `00002` and for `2.0`. The reader keeps lexical forms. |
| `empty_graph_eval` | The expected result has the literal `true` for `{}`. The reader returns the empty formula, so the caller can tell the two apart. |
| `empty_graph_implies_eval` | The same. |
| `isImpliedBy` | The expected result has `log:isImpliedBy` for `<=`. The specification at the same commit says `log:impliedBy`, and the reader follows it. A test shows that nothing else differs. |
| `isImpliedBy_bcRule` | The same. |
| `isImpliedBy_graphs` | The same. |

## Turtle tests that do not pass with `Dialect::Extended`

They expect a Turtle parser to refuse older N3 syntax, which this dialect reads.

| Test | Syntax |
| --- | --- |
| `turtle-syntax-bad-n3-extras-07` | `@keywords` |
| `turtle-syntax-bad-n3-extras-08` | `@keywords` |
| `turtle-syntax-bad-n3-extras-11` | `@forSome` |
| `turtle-syntax-bad-n3-extras-12` | `@forAll` |
| `turtle-syntax-bad-n3-extras-13` | `@keywords` |

## Rejected tests

The manifests keep tests that the Community Group rejected, mostly because their syntax was
dropped. They are not counted above, but they show how older documents fare.

- Of the 8 rejected parser tests that were once valid, all 8 are read.
- Of the 8 that expect an error, 7 are refused with `Dialect::Current`. The other,
  `extra_bad_prefix2.n3`, uses the empty prefix without a declaration, which is the base and
  `#` here because approved tests need that.
- Of the 107 rejected extended tests, 91 are read. The other 16 are no N3 in any version
  of the grammar:

| Tests | Syntax |
| --- | --- |
| `04test_metastaticP.n3`, `04test_metastaticR.n3`, `07test_irR.n3`, `07test_m3bP.n3`, `07test_nbbn_result.n3`, `07test_orP.n3`, `07test_ptP.n3`, `07test_rsP.n3` | A blank node without a label, `_:` |
| `04test_icalQ001.n3`, `04test_icalQ002.n3`, `04test_icalR.n3`, `04test_query-survey-13.n3` | A variable with a datatype, `?B^^xsd:dateTime` |
| `04test_LanguageQ.n3`, `04test_query-survey-11.n3` | A variable with a language tag, `?D@de` |
| `07test_biR.n3` | An arithmetic expression, `+ 4 - 29` |
| `07test_utf8.n3` | Bytes that are not UTF-8 |
