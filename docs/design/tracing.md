<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading a decision trace

`jlreq_core::trace` answers the question the result cannot: not *what* the composer produced, but *why*. [ADR 0028](../adr/0028-the-trace-is-not-a-diagnostic.md) records why that is a separate channel from `Layout` and `Diagnostic` rather than an extension of either.

Its companion, [`invariants.md`](invariants.md), covers the other half of the question: not why a layout came out as it did, but whether it is self-consistent at all.

## Recording one

```rust
use jlreq_core::trace::Trace;
use jlreq_core::{Break, Cluster, Frame, InlineExtent, Paragraph, ShapedText, Size, Style};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "日本語の組版、その理由。";
    let clusters = source
        .char_indices()
        .map(|(start, character)| {
            Cluster::new(
                start..start + character.len_utf8(),
                InlineExtent::from_units(1_000),
            )
        });
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(7_680))
        .breaks(
            source
                .char_indices()
                .skip(1)
                .map(|(offset, _)| Break::allowed(offset)),
        )
        .build()?;

    let mut trace = Trace::new();
    let layout = jlreq_core::compose_traced(&paragraph, &Style::jlreq_2020(), &mut trace)?;
    let _ = layout.lines().len();

    // One decision per line, already formatted.
    print!("{trace}");

    // Or walk it: every event names its kind, where it belongs, and the rule it rests on.
    for event in trace.events() {
        let _ = (event.kind(), event.site().bytes(), event.jlreq());
    }
    Ok(())
}
```

`compose` records nothing and allocates nothing for the sink, so the untraced path costs a load, a mask, and a branch that is never taken.
Both entry points run one body.

## Choosing what to record

`Categories` is a set.
`Categories::DEFAULT` records every family whose event count stays proportional to lines times sites.
Three families are outside it because they are quadratic or linear in the input rather than in the output:

- `SEARCH_CANDIDATES` — every break pair the search weighed.
  A ten-thousand-cluster paragraph charges hundreds of thousands of these.
- `PLACE_CLUSTERS` — every placed cluster.
- `CLASSIFY` — every classified cluster, once each, before any line exists.

Turn one on deliberately, on a paragraph you have already narrowed down:

```rust
use jlreq_core::trace::{Categories, Trace};

fn main() {
    let asked = Categories::DEFAULT.with(Categories::SEARCH_CANDIDATES);
    let trace = Trace::with_categories(asked);
    assert!(trace.categories().contains(Categories::SEARCH_CANDIDATES));
    assert!(!Categories::DEFAULT.contains(Categories::PLACE_CLUSTERS));
}
```

A trace stops at `Trace::DEFAULT_MAX_EVENTS` and reports `is_truncated`.
Truncation is not a `ComposeError`: a debugging aid must never turn a composable paragraph into a refusal.

## What is recorded

| family | kinds | answers |
| --- | --- | --- |
| `PREPARE` | `prepare.paragraph` | how big the problem was, and whether the indexed fast path applied |
| `SEARCH` | `search.chosen`, `search.refused` | which breaks won, what each line cost, how far a refused search got |
| `SEARCH_CANDIDATES` | `search.candidate`, `search.bound-stop` | every pair weighed, its cost broken out, and where the search stopped extending |
| `KINSOKU` | `search.refused-candidate` | which boundaries kinsoku (禁則) refused outright |
| `SPACING` | `space.boundary` | the class pair, the cell terms, and the amount used |
| `REDUCE` | `reduce.site`, `reduce.stage` | what each boundary could give up, and what each rung took |
| `EXPAND` | `expand.site`, `expand.stage`, `expand.residual` | the ceilings, the rungs, and what fell past all of them |
| `HANGING` | `hang.line-end` | what was hung past the measure rather than absorbed |
| `STRUCTURE` | `warichu.block`, `furiwake.block`, `tcy.group` | how a stacked structure was cut, dealt, or set upright |
| `RUBY` | `ruby.plan`, `ruby.overhang` | the arithmetic a reading's positioning starts from, and what §3.3.8 let it hang over |
| `ORNAMENT` | `ornament.emphasis`, `ornament.reference-mark`, `ornament.script` | how many marks were set beside a run, and at what size |
| `JIDORI` | `jidori.run` | how much room a stated cell count left, and how many boundaries it went to |
| `TABS` | `tab.stop` | which stop a tab reached, from where, and what the reach cost |
| `WIDOW` | `widow.pass` | both §3.5.4 arrangements in one line, and whether the second was taken |
| `TRIM` | `trim.frame` | the advance a caller supplied, the half em §3.1.2 normalizes it to, and the split |
| `PLACE` | `line.fit`, `line.finished` | what the line was asked to absorb, and what it came out as |
| `PLACE_CLUSTERS` | `place.cluster` | every placement, with its local transform |
| `CLASSIFY` | `classify.cluster` | what class each occurrence composes under, and what a construct overrode |

The last six are what a reader needs to answer "why did it come out there" in the areas where this project publishes the most readings.
Before them the ruby census — the largest of the ten, 37,030 requests — produced no event that said anything about a reading at all; a classification that turned on a published reading was settled in silence; and §3.5.4's two arrangements were a choice nothing recorded.
A family whose subject has a published reading and no event is a decision a caller cannot argue with.

## The line format

```text
jlreq.trace/1 events=10 categories=0x07fb truncated=0
0000 prepare.paragraph        P   c0..9 b0..27 clusters=9 candidates=10 constructs=0 fast=1 extent=2500 mode=horizontal-tb align=justify
0001 search.refused-candidate P   c1..1 b3..3 candidate=1 C
0005 search.chosen            L00 c0..2 b0..6 line=0 start=0 end=2 edge=(0,0)
```

| column | meaning |
| --- | --- |
| `0000` | the event ordinal, zero-padded so a diff aligns |
| `prepare.paragraph` | the kind, padded to a fixed width |
| `P` / `L00` | paragraph scope, or the line ordinal being set |
| `c0..9` | shaped-text cluster ordinals; a single ordinal prints as `c4` |
| `b0..27` | source UTF-8 byte range |
| `clusters=9 …` | the fields this kind fixes, always in the same order |
| `C` | the rule the decision rests on, where one states it; engine bookkeeping has no address |

Booleans print as `0` and `1` so columns line up.
Nothing is rendered through `Debug`,
because `Debug` is not a stable format and a golden written against it would be pinned to the compiler rather than to this crate.

Rule addresses follow [ADR 0013](../adr/0013-rules-are-addressed-by-specification-address.md):
a section is `3.8.3`, an appendix note is `C.2#5`, and a table cell is `B.1@cl-05,cl-05`.

## What the search says, and what it deliberately does not

Every weighed candidate carries **both** its natural width and its width after the available reduction is spent:

```text
0031 search.candidate         P   c12..40 b36..120 start=12 end=40 natural=4320 reduced=4180 avail=4000 delta=-180 shortfall=0 badness=0 disc=0 warichu=0 formula=0 widow=0 edge=(180,0) total=(180,5800) last=0 accepted=0 3.8.1
0032 search.bound-stop        P   c12..40 b36..120 start=12 end=40 minimum=4160 avail=4000 best=(0,25600) 3.8.1
```

A cost prints as the pair the search compares, `(overrun,rest)`: how far the lines run past the measure in the paragraph's own unit, and everything else, with the shortfall counted in parts, 720 to the paragraph's em ([line-break-cost](../decisions/line-break-cost.md)).
The search keeps the smaller overrun whatever the rest costs: the line above runs 180 past the measure while its end is already reached at `(0,25600)`, so it is not accepted, and the bound stops the search there because every earlier start runs at least 160 past.

The reduction capacity the search assumed for that line is `natural - reduced` — a subtraction the reader performs.
That is why the ladder families stay silent while the search runs: preparation and search reach the same helpers that placement does, but they are measuring rather than setting, and preparation in particular calls them with a boundary of zero for every cluster because it is summing a paragraph.
An unphased event from there would name a boundary that is not one.

Kinsoku is the exception and does speak during preparation, because a kinsoku refusal names the boundary it actually refused.

## The facade half

`jlreq_core::trace` explains one paragraph's composition.
It cannot explain the question a caller most often has — *why did this glyph come from that font* — because face selection,
grapheme itemization, and paragraph segmentation all happen above it.
`jlreq::trace` records those, and absorbs each paragraph's core trace so one document has one trace:

```rust
use jlreq::core::trace::Categories as CoreCategories;
use jlreq::trace::{Categories, DocumentTrace};
use jlreq::{FontLibrary, LayoutContext, LayoutEngine, LayoutOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args().nth(1).ok_or("pass a font path")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let mut engine = LayoutEngine::new();

    let asked = Categories::FACES
        .with(Categories::RUNS)
        .with(Categories::ITEMIZE);
    let mut trace = DocumentTrace::with_categories(asked, CoreCategories::NONE);
    let layout = engine.layout_traced(
        "日本Aب🇪🇨",
        LayoutContext::new(&fonts, LayoutOptions::try_new(200.0, 16.0)?),
        &mut trace,
    )?;
    let _ = layout.lines().len();
    print!("{trace}");
    Ok(())
}
```

With the four faces `crates/jlreq/tests/goldens/face-fallback.txt` registers rather than the one above, that prints the following; the golden holds the whole of it:

```text
jlreq.trace/1 document events=10 facade=0x000e core=0x0000 truncated=0
0000 P00 face.fallback            b0..3 face=0 family=Noto Sans JP candidates=4
0002 P00 face.chosen              b6..7 face=0 family=Noto Sans JP position=1 candidates=4
0003 P00 face.chosen              b7..9 face=1 family=Vazirmatn position=2 candidates=4
0004 P00 face.chosen              b9..17 face=2 family=Noto Color Emoji position=3 candidates=4
0007 P00 text.run                 b7..9 script=rtl direction=rtl level=1 face=1 glyphs=2 annotation=0
0009 P00 text.itemized            b0..17 graphemes=5 runs=4 clusters=5 base-level=0 mixed=1 annotation=0
```

Two category sets, because the two channels have different cost profiles: no facade family grows faster than the input, so `Categories::ALL` is also the facade default, while the core keeps its own `DEFAULT` that excludes the two superlinear families.

| family | kinds | answers |
| --- | --- | --- |
| `PARAGRAPHS` | `text.segmented`, `para.segment` | how the text was cut up, and what style each paragraph resolved to |
| `ITEMIZE` | `text.itemized` | graphemes, runs, clusters, and the bidi level UAX #9 resolved |
| `RUNS` | `text.run` | each shaping run's script, direction, level, face, and glyph count |
| `FACES` | `face.chosen`, `face.fallback` | which face covered a grapheme, and how many were tried first |
| `BREAKS` | `text.breaks` | how many opportunities of each strength reached the search |
| `PLACEMENT` | `draw.cell`, `draw.line` | what the facade did with the composer's placements |
| `CORE` | everything above | one paragraph's core trace, tagged with the paragraph it came from |

`PLACEMENT` is the third recording point, and it exists because the first two could not see a whole class of defect.
The core says where it put each cluster; the facade then re-derives physical cells from that, in visual order, and until this family that arithmetic was unrecorded.
`draw.cell` states three numbers per cell — the coordinate the composer gave it,
the `advance` the composer *charged* it, and the `step` the cursor actually took — because the three differ on purpose and a disagreement among them is a bug:

- a conditional space at a class boundary is billed to the boundary, so each side's advance holds part of it and the step is shorter than the advance;
- the two halves of a tate-chu-yoko run share one inline coordinate, so their step is zero;
- a warichu or furiwake lane restarts near the line's start, and the cursor does not follow.

`draw.line` then states the line's composed `extent` beside the `content` coordinate its last cell reached.
Where those differ by a hung full stop, the line is doing ぶら下げ; where they differ for any other reason, something is wrong.
`docs/design/geometry.md` states the contract these numbers are about, and `jlreq::verify` holds a finished layout to it.

Two things a reader has to know about the columns:

- A line is `ordinal`, then the **paragraph scope** (`P00`, or `doc` for the whole call),
  then the body.
  A facade body is `kind`, document byte range, fields.
  A core body is the core's own line, verbatim — so its byte range is paragraph-local, as the core means it.
  `para.segment` states each paragraph's document range, which relates the two.
  The kind column is padded to the same width in both channels, so the fields line up either way.
- `face.chosen` and `face.fallback` fire once per *distinct* decision, not once per grapheme: `select_font` memoizes on the grapheme text, style, and direction, and a repeated grapheme takes the cached answer without re-shaping.
  The site names the grapheme that caused the decision to be made.

## Reading one back

`crates/jlreq-core/tests/trace_support/mod.rs` reads a rendered trace into its events and says what moved between two of them: which families changed count, which site moved, and which field.
Both golden suites print that before they print the bytes, because "these two blobs differ" is the wrong resolution for what the goldens exist to catch — a change that reorders the adjustment ladder moves fifty lines and means one thing, a change that charges one different surcharge moves one line and means another, and the two look alike in a wall of text.
`diffcase` answers a conformance difference by JSON path; this is the same resolution for the reasoning.

One reader, written twice only because a published crate's tests reach nothing above that crate's own root.
`crates/jlreq/tests/trace_support/mod.rs` is the same file byte for byte, and `xtask repository` holds the two copies to each other: a reader that drifted from the writer would be worse than no reader at all.

## The goldens

`crates/jlreq-core/tests/goldens/` holds a rendered trace per scenario, byte for byte,
checked by `crates/jlreq-core/tests/trace_goldens.rs` on every `just test`.

This is the project's drift oracle for reasoning.
The census of every pair of engines ([ADR 0024](../adr/0024-independent-reference-engines.md)) is stronger about answers, but it needs OCaml and Racket toolchains `mise` does not manage, so it runs in CI's `census` job and on a machine that has both installed.
The goldens run everywhere, on all three operating systems, and compare *reasoning* rather than answers — so a change that reorders the ladder or charges a different surcharge moves a golden even where the final geometry agrees.
Geometry agreeing by coincidence is the case that would otherwise ship unnoticed.

To adopt an intended change:

```sh
JLREQ_BLESS=1 cargo test -p jlreq-core --test trace_goldens
```

Read the diff before committing it, and say in the commit message why the reasoning moved.
A golden that changes without a stated reason is the finding, not the noise.

Two further tests keep the corpus honest: one asserts it still reaches every family it was assembled for, so a scenario cannot quietly stop exercising anything while its golden keeps passing, and one asserts recording does not change the layout of any recorded scenario.

`crates/jlreq/tests/document_trace.rs` does the same for the facade, with the same `BLESS` variable and the same two honesty tests — plus one the core does not need.
The facade has two ways to diverge that a single composition cannot reach: one call's `CallState` accumulates across every paragraph, and a `LayoutEngine` keeps font and shaper caches *between* calls.
So `recording_changes_neither_the_layout_nor_the_engine` compares a whole traced document with an untraced one, and then lays the same document out again on the engine that was traced, to show it came back unchanged.

## Adding a fact

`Fact` is `#[non_exhaustive]` and pairs with three wildcard-free tables — `kind`,
`category`, and `jlreq` — plus the renderer.
None has a `_ =>` arm, so a new variant does not compile until all four name it, which is [ADR 0012](../adr/0012-outcome-and-detail-compatibility.md)'s frozen-projection requirement met by the compiler rather than by review.

Two rules a new kind must follow:

1. Its name must not begin with `input.`, `style.`, `compose.`, `layout.`, `font.`,
   `document.`, or `limit.`.
   Those are the product error-code namespaces `xtask repository` holds against [docs/error-codes.md](../error-codes.md) in both directions, and a trace name is not a compatibility key.
   A unit test asserts this.
2. It must record the derivation, never restate a result.
   There is no `Fact::Overfull` beside the `layout.overfull` diagnostic; there is the geometry that produced it.
