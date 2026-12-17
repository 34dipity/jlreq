# Rule observations

`just conform` checks the [rule cases](rule-cases.tsv) before sending the [published suite](../../crates/jlreq-conformance/suite.ndjson) to the Rust engine.
The runner checks each complete response by ID.
The [coverage decision](../adr/credit-rules-only-for-checked-outcomes.md) explains why matching IDs alone can't establish coverage.

Each tab-separated row specifies an ID, the applicable rules, the permitted observation, and the request conditions.
The defaults are one full-em cluster per Unicode scalar, a square size of 1,000 units, an advance of 1,000 units and the `jlreq-2020` profile.
An explicit cluster list replaces the entire default list.
All ranges count UTF-8 bytes from zero.

Each `end@width` records the exclusive end of a line and its inline extent.
Append `x` and the block extent when the extent differs from one em.
Append `+` and the inline origin when the origin differs from zero.
For example, `6@2000,9@1000` breaks at byte offset 6 and ends at offset 9.
Source ranges and cluster indices must form a contiguous partition.

In the orientation sequence, `I` means identity, `R` means clockwise rotation, and `T` means tate-chu-yoko.
Omission means identity throughout.
The `advance`, `inline` and `block` lists give index and value pairs for deviations from the input advance, adjacent placement, and the line baseline.
The `attach` list gives the mark, if present, followed by inline position, block position, and inline size.
The `trim` list records the cluster index, side, and amount.
`<` marks the preceding space and `>` marks the following space.
The `warn` list records diagnostic codes and ranges.
A refusal replaces the line list with its code and range.

For `日？日` at 1,000 units per em, the first two clusters occupy 2,000 units.
The [sentence-ending space](../decisions/sentence-final-one-em-realization.md) fits at 3,000 and disappears at 2,999.
For `亜。` at 1,700 units, [D.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#legend_of_tables_4_5_6) permits Table 3 to remove 500 units.
Table 4 retains the half em and reports an overfull line.

The [passage classifications](passage-roles.tsv) cover each line range in the [bilingual index](../../spec/derived/passages.tsv).
A parent names the opening line of the enclosing note, item, or table.
The English and Japanese columns divide a paragraph into adjacent spans by Unicode scalar count.
Each number gives the exclusive end after stripping tags and collapsing whitespace.
A change to the snapshot requires a fresh review of the spans.

The [rule domains](rule-domains.tsv) name the source line, input condition, observable field, and a competing value for each testable rule.
The [measurements](../../crates/jlreq-conformance/tests/products/measurements.tsv) give both writing modes at the stated measure and one unit on either side.
A response may name a different field when the input changes which line or refusal exists.
The published cases also check all other fields in the original response.

A missing paragraph setting means the default in `Paragraph::builder`.
For example, omitting `writing_mode` gives the same request as stating `horizontal-tb`.
Reordering object fields leaves the request unchanged.
Two IDs for the same request earn no credit.
Rules can share an input if their readings of the same field agree.

Run `just conform-exhaustive` to check all the declared inputs.
For example, `just conform-exhaustive 'D.2#3'` repeats the six readings for D.2 note 3 and the table checks.
The complete run also checks every answer to the 23 style questions in combination.
The construct checks vary range order, overlap, size, and measured width.
The page checks compare each choice of mandatory breaks with an independent search over line and column boundaries.
Each product covers its stated inputs.
The [proof catalogue](../../proofs/lean/README.md) states which conclusions extend beyond a finite product.

The [Rust operation index](public-operations.tsv) links each public name and member to a contract test.
Run `just api` to check the links and `just ci` to run the tests.
