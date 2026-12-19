<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# What must be true of any layout

[`docs/design/tracing.md`](tracing.md) covers the channel that says *why* a layout came out as it did.
`jlreq_core::verify` covers a different question: whether the layout is self-consistent at all.

The two are complementary and neither replaces the other.
A trace can be perfectly readable about a composition that dropped a cluster; a sound layout can still be the wrong one.
What the checker adds is a floor — a set of statements that must hold for *every* layout,
whatever the input, so a fuzz target has something to assert instead of discarding its result.

## Asking

```rust
use jlreq_core::{Cluster, Frame, InlineExtent, Paragraph, ShapedText, Size, Style};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "日本語組版";
    let clusters = source.char_indices().map(|(start, character)| {
        Cluster::new(
            start..start + character.len_utf8(),
            InlineExtent::from_units(1_000),
        )
    });
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(3_000)).build()?;
    let style = Style::default();

    let layout = jlreq_core::compose(&paragraph, &style)?;
    let report = jlreq_core::verify::inspect(&layout, &paragraph);
    assert!(report.is_sound(), "{report}");
    Ok(())
}
```

The paragraph is required because most of these invariants are relational: a line's bytes mean nothing without the source they index, and an attachment's construct ordinal means nothing without the construct list it indexes.

It reports rather than panics.
This workspace has two `debug_assert!` and no `assert!` in shipped code, so an invariant is a typed value the caller decides what to do with — the same shape `Paragraph` validation already has.
A test asserts on the report; a fuzz target prints it; a renderer could refuse to draw and say why.

Composition checks the nonempty UTF-8 source range of each shaped base and Ruby annotation cluster before source classification or layout search.
For a nonempty paragraph, static resource limits are checked before scanning those source ranges; empty paragraphs retain their successful empty-layout path.
A malformed private state returns `ComposeError::Invariant(InvariantId::ClusterSourceInvalid)`, whose identifier is `text.cluster-source-invalid` and whose public code is `compose.invariant`.
The source-bound Kani harness `ruby_source_ranges_refuse_empty_uncovered_and_split_endpoints` checks the range and endpoint decision for arbitrary native integers and boundary facts.
Rust string boundary inspection and slicing remain part of the standard-library trust boundary; native malformed-state tests check the actual adapter and composer refusal.

`ComposeError` remains an allocation-free `Copy` value.
`InvariantId` uses `#[repr(usize)]`, representing invariant identifiers in native words alongside the error's resource counts.
The compatibility contract covers the textual code and identifier, while binary representation remains specific to the Rust target and is outside the FFI and cross-target wire contracts.

## Where it is asked

`just verify` asks every invariant of the published conformance suite, every recorded trace scenario, and the geometry, construct and matrix corpora the facade builds.
`just test-ci` includes the same tests in the workspace suite.
`just local-check` also runs `just verify` directly.

That is the point of stating an invariant as a value rather than as an assertion at one call site: the statement is cheap and the witnesses are what make it worth anything.
A new invariant arrives with hundreds of witnesses rather than one, and the suite is the widest set of deliberately awkward paragraphs this project has — every case in it exists because some rule is hard there.

## What it checks

| fault | the statement it holds |
| --- | --- |
| `extent-is-negative` | a line occupies a non-negative extent on both axes |
| `block-progression-reverses` | the direction lines progress in, once established, never reverses |
| `coverage-starts-late` | the first line starts at the start of the source |
| `coverage-ends-early` | the last line reaches the end of the source |
| `lines-do-not-meet` | consecutive lines meet end to end, leaving no gap and no overlap |
| `line-range-is-inverted` | a line's own byte range runs forwards |
| `cluster-escapes-its-line` | a placement claims only bytes the line claims |
| `cluster-orientation-unexplained` | a placement in another writing mode says why, through its transform |
| `cluster-advance-is-negative` | a placement advances forwards |
| `placement-names-nothing` | a placement is attributed to a cluster or construct that exists |
| `attachment-names-no-construct` | an attachment names a construct that exists |
| `attachment-escapes-its-annotation` | an attachment claims only bytes its annotation stream holds |
| `attachment-escapes-its-base` | an attachment has a nonempty shaped-cluster base inside its line and construct |
| `attachment-escapes-its-line` | an attachment is drawn inside the block extent its own line reserved |
| `trim-names-no-cluster-on-the-line` | a reported trim came off a character the line actually carries |
| `trim-is-not-stated-by-section-3-1-2` | a reported trim took a positive amount and cites §3.1.2 or a Table 1 cell |

Together the coverage, meeting and inverted-range faults say the lines *partition the source*: every byte of it is on exactly one line, and the lines hold the bytes in order.
That is the property that would break first if composition ever dropped or duplicated input, and it is proved as well as checked.
[`Jlreq.Partition`](../../proofs/lean/Jlreq/Partition.lean) models the four faults `check_coverage` reports — `coverage-starts-late`, `coverage-ends-early`, `lines-do-not-meet` and `line-range-is-inverted` — as `tiles`: the first line starts at `0`, each runs forwards and starts where the one before it ended, and the last ends at the end of the source.
`tiles_partition` proves that lines raising none of the four hold every byte of the source once and in order, which is why a layout that passes them covers its input.
`partition_tiles` proves the converse of lines none of which is empty: lines that hold every byte once and in order raise none of the four.
`lines_bytes_tile` proves that the lines the composer cuts, at any break sequence from the start of the paragraph to its end that never goes back, raise none of the four, so the composer's cut always satisfies the invariant.
The theorems are about those models, and vectors the models compute tie them to `check_coverage` and to `Composer::compose` through a test beside each; [the layer's README](../../proofs/lean/README.md) says what that tie establishes and what it does not.

`block-progression-reverses` is deliberately the weaker of the two statements available.
It holds that the sign of consecutive block-origin steps never flips once a non-zero step has established one; it does not require strict monotonicity, because no layout in the corpus witnesses two lines sharing a block origin and an invariant with no witness is a guess.
If one ever appears, that is the moment to decide whether it is legal.

`attachment-escapes-its-line` is the one whose absence cost the most.
A line reserved room for its annotation and drew the annotation on the other side of its own origin, and nothing compared the two: every fixture in the workspace carried annotations of equal extent on every line, which is the one arrangement in which that mistake cancels.
A bare line followed by an annotated one had the second line's ruby drawn over the first line's characters for the whole of 0.1.0's development.
[ADR 0031](../adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md) records the defect and [annotation-inside-the-line-box](../decisions/annotation-inside-the-line-box.md) the reading that corrected it; this invariant is what states it for every layout rather than for the twenty-four combinations a sweep happened to reach.

The two trim faults guard the one place this library subtracts from a number its caller supplied.
[ADR 0002](../adr/0002-caller-supplied-metrics.md) makes a supplied advance authoritative, and [ADR 0017](../adr/0017-normalized-line-geometry.md) grants exactly one exception — §3.1.2's conditional space, inside a full-em advance, reported through `Line::trims`.
`xtask conform`'s own `check_trims` holds every *published case* to that;
these hold every *layout* to it, which is the difference between a promise about the suite and a promise about the library.
Without them an engine could discharge an overlong line by subtracting an arbitrary quantity from an advance, name a cluster nobody would look at, and call the result a trim.

Two of these are subtler than they look, and the golden corpus corrected both before they could ship as false assertions:

- An `Attachment`'s range indexes the **annotation stream**, never the paragraph.
  A ruby attachment legitimately names bytes the base range does not hold, and a repeated emphasis mark has no stream at all, so it must claim an empty range.
  Its `base_range()` separately records the actual paragraph span used by the producer.
  Ruby retains each run's base, including the whole span of a grouped reading and the source-byte span of a phonetic run.
  Repeated emphasis marks retain their own base placements rather than the whole emphasis construct.
  The base must be nonempty, lie inside its line and construct, and have shaped-cluster boundaries.
- A placement may legitimately be set in a writing mode other than the paragraph's — that is precisely what tate-chu-yoko is.
  What must hold is that the local transform explains it.

## What it deliberately does not check

Anything that would need the composer's own intermediate state.
"The ladder distributed exactly what it needed to" is a statement about numbers that never reach `Layout`, and re-deriving them here would make the checker a second composer whose agreement with the first proves nothing.
Those belong to the trace, which records the arithmetic as it happens, and to `oracle_chosen` in the search's unit tests (`crates/jlreq-core/src/pipeline/tests/search.rs`), which is a deliberately naive second implementation rather than a restatement of the first.

`verify` sits in its own layer in `xtask/src/direction.rs` that may not reach `pipeline`, so that separation is mechanical rather than a matter of care.

## Where it runs

1. Its own unit tests, which build layouts the composer would never produce so each fault has a witness that states exactly one broken thing.
2. `crates/jlreq-core/tests/trace_goldens.rs`, over the whole golden corpus.
   That corpus was assembled to make the composer's reasoning branch, which makes it the widest set of composed layouts in the crate — every kinsoku level, both writing modes, hanging punctuation, ruby, warichu, furiwake, tate-chu-yoko — so every invariant gets far more witnesses than its own tests can supply.
3. `fuzz/fuzz_targets/composition.rs`, which asserts soundness on every layout it composes.
   A fuzzer is the only thing here that tries inputs nobody thought to write a test for.

## Adding an invariant

Add a `Fault` variant.
It will not compile until `Fault::kind` and `Fault::line` name it —
two wildcard-free tables, the same [ADR 0012](../adr/0012-outcome-and-detail-compatibility.md) frozen-projection discipline `jlreq_core::trace::Fact` follows.
Then add it to `every_fault`, whose completeness test is also wildcard-free.

Then run it against the golden corpus **before** adding an assertion anywhere else.
An invariant that is wrong about the model rather than about the composer looks exactly like a bug until the corpus tells you otherwise, and it is much cheaper to learn that here than from a fuzz crash.
