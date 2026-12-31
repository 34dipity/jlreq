# Evidence for JLReq policy choices

Use the [policy summaries](../decisions/README.md) to find the rule the library applies.
Each reading explains the relevant passages, compares the possible answers, and identifies evidence that would change the conclusion.
[ADR 0009](../adr/0009-generated-data-and-attested-transcription.md) describes the source material.
[ADR 0013](../adr/0013-rules-are-addressed-by-specification-address.md) explains how to find a rule by its address.

The [inventory](../../spec/derived/questions.tsv) lists the 23 policy questions.
The [conformance suite](../design/conformance.md) compares observable results under different policies.
The [rule ledger](../rule-coverage.toml) distinguishes paragraph cases from editorial guidance and distinctions the protocol can't express.

## Character classes

When Appendix A has [overlapping entries](ambiguous-context.md) or [no entry](unlisted-code-point.md), the surrounding frame can determine a character's class.
Compare [advance restrictions](inexpressible-advance-remarks.md), [compatibility ideographs](compatibility-ideographs.md), and the [width of a grouped numeral](grouped-numeral-qualification.md).
[European numerals](european-numeral-by-code-point.md) and [warichu brackets](warichu-bracket-listing.md) illustrate the difference between a character and its role.

## Spacing and measurement

Start with [frame normalization](frame-normalization.md), the [limits on integer lengths](integer-contract-edges.md), and [rounding a fraction of an em](em-fraction-rounding.md).
Compare the treatment of [Western spaces](line-edge-word-space.md), [initial brackets](line-head-opening-bracket.md), and [space before the first character](nothing-before-the-line-head.md).
[ADR 0032](../adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md) explains the effect of a forced break.

The [role of a dividing mark](sentence-terminator-inference.md) determines the space [inside a sentence](sentence-medial-dividing-mark.md) and [at the end](sentence-final-one-em-realization.md).
Compare tate-chu-yoko [spacing within a line](tate-chu-yoko-spacing-sources.md) and [spacing at a wrap](tate-chu-yoko-space-at-a-wrap.md).

The [expansion stages](expansion-ladder-scope.md) assign different limits to [inseparable marks](inseparable-character-kind.md) and [Western characters](western-character-fourth-order-expansion.md).
[Proportional distribution](proportional-distribution-remainder.md) explains where the remaining units go.

## Breaks and alignment

The [relaxation rules](line-break-relaxation-reach.md) and [restrictions within constructs](construct-break-refusal.md) determine which breaks the search can consider.
Compare [line costs](line-break-cost.md) with the [preference for expansion or reduction](adjustment-preference.md).
The [tolerance fallback](tolerance-exhaustion.md) describes a search that the library no longer uses.

The [short last line](widow-threshold.md) can change the [search geometry](one-geometry-and-the-widow.md).
Check the [default alignment](unstated-alignment.md) and the [cases that distinguish policy answers](policy-answers-without-a-case.md).

## Tabs and structures

[Tab counting](tab-line-correspondence.md) selects the stop for each sign.
[Character alignment](specified-character-tab-alignment.md) selects an occurrence, and [reduction](tab-targets-after-reduction.md) can change the advance.

Jidori depends on the [space available](jidori-room-and-solid-boundaries.md), [insertion boundaries](jidori-inserted-space-locale-split.md), and [tab positions](jidori-tab-reservation.md).
See the separate rules for [stacked structures](stacked-structure-geometry.md) and [adjacent formula tokens](formula-math-token-adjacency.md).

## Ruby and emphasis

Compare the [distribution of ruby text](ruby-distribution-and-rounding.md) with the [single character case](group-ruby-flush-single-character.md).
[Overhang](ruby-overhang-permission.md) and [space on either side of mono ruby](mono-ruby-separation-split.md) depend on neighboring characters.
Jukugo ruby raises distinct questions about [breaks between groups](jukugo-ruby-unset-group.md), [space within a group](jukugo-group-layout-distribution.md), and [phonetic order](phonetic-jukugo-arrangement.md).

The [line box](annotation-inside-the-line-box.md) accommodates [ornamented characters](ornamented-complex-geometry.md) and [emphasis within warichu](emphasis-inside-a-warichu.md).
[Synthetic skew](synthetic-skew.md) affects drawing.

## Compare implementations

The Rust core [classifies characters](../../crates/jlreq-core/src/spec.rs) and [normalizes runs](../../crates/jlreq-core/src/normalize.rs) before it [composes lines](../../crates/jlreq-core/src/pipeline.rs).
The [paragraph model](../../crates/jlreq-core/src/paragraph.rs) defines the input to composition.
The public library handles [font selection](../../crates/jlreq/src/font.rs), [shaping](../../crates/jlreq/src/engine/shaping.rs), and [length conversion](../../crates/jlreq/src/units.rs).

The [OCaml](../../engines/ocaml/README.md), [Racket](../../engines/racket/README.md), and [Haskell](../../engines/haskell/README.md) engines interpret the same specification independently.
Use [engine comparisons](../generated/conformance-summary.md) to reproduce a difference.
Check the relevant clause and the reading before deciding which result to expect.
