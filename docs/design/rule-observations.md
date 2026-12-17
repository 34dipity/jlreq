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
