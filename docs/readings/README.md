# Evidence for JLReq policy choices

Use the [policy summaries](../decisions/README.md) to find the rule the library applies.
Each reading explains the relevant passages, compares the possible answers, and identifies evidence that would change the conclusion.
[ADR 0009](../adr/0009-generated-data-and-attested-transcription.md) describes the source material.
[ADR 0013](../adr/0013-rules-are-addressed-by-specification-address.md) explains how to find a rule by its address.

The [inventory](../../spec/derived/questions.tsv) lists the 23 policy questions.
The [conformance suite](../design/conformance.md) compares observable results under different policies.
The [rule ledger](../rule-coverage.toml) distinguishes paragraph cases from editorial guidance and distinctions the protocol can't express.

| Reading | Question | Where it applies |
| --- | --- | --- |
| [ambiguous-context](ambiguous-context.md) | Which class, when Appendix A names several and nothing separates them | [`spec` / `normalize`](../../crates/jlreq-core/src/normalize.rs) |
| [unlisted-code-point](unlisted-code-point.md) | Which class, when Appendix A lists the key nowhere | [`spec` / `normalize`](../../crates/jlreq-core/src/normalize.rs) |
| [compatibility-ideographs](compatibility-ideographs.md) | Whether a CJK Compatibility Ideograph is cl-19, and whether it is normalized first | [`spec`](../../crates/jlreq-core/src/spec.rs) |
| [grouped-numeral-qualification](grouped-numeral-qualification.md) | Whether the width or the job §A.24's Remarks cell names is what reaches cl-24 | [`spec`](../../crates/jlreq-core/src/spec.rs) |
| [adjustment-preference](adjustment-preference.md) | What `adjustment.preference` weighs — a justified line's looseness against the last line and the charges — and which arrangement a tie goes to | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [line-break-cost](line-break-cost.md) | What the line-break search minimizes — every constant of a line's cost, the unit a line's miss is measured in, why an overrun outranks everything else, and the integer width of every term and sum — which arrangement it takes among equals, and the floor a search may prune on without changing either | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [european-numeral-by-code-point](european-numeral-by-code-point.md) | Whether §C.2 note 11's "European numeral" is a declared role or a fact read from the occurrence's own key | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [inseparable-character-kind](inseparable-character-kind.md) | What "of different kinds" means for two adjacent inseparable characters (cl-08) in §E.2 note 4 | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [western-character-fourth-order-expansion](western-character-fourth-order-expansion.md) | Whether §3.8.4 step (d) opens the space between two consecutive Western characters (cl-27), where §E.2 note 11 offers the fourth order Table 6's own cell withholds | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [specified-character-tab-alignment](specified-character-tab-alignment.md) | Which scalar occurrence anchors the tab, and how an absent scalar falls back to the field end | [`paragraph` / `pipeline`](../../crates/jlreq-core/src/paragraph.rs) |
| [sentence-medial-dividing-mark](sentence-medial-dividing-mark.md) | What §3.1.6's third Note leaves open about a sentence-medial cl-04 mark's quarter em: whose em it is, which coordinates it reaches, and what a line edge does to it | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [sentence-final-one-em-realization](sentence-final-one-em-realization.md) | Whether §3.1.6's one em after a sentence-final cl-04 mark is a total or a term, whether an author's ideographic space (cl-14) is that em, and what tentsuki means when it is | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [sentence-terminator-inference](sentence-terminator-inference.md) | Which of §3.1.6's two occurrences an unannotated `？` is, when the caller states no role | [`engine` / `shaping`](../../crates/jlreq/src/engine/shaping.rs) |
| [jukugo-ruby-unset-group](jukugo-ruby-unset-group.md) | What an occurrence with no declared group means for §C.2 note 8's base-and-ruby indivisibility | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [line-head-opening-bracket](line-head-opening-bracket.md) | Integer geometry for §3.1.5's three patterns | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [nothing-before-the-line-head](nothing-before-the-line-head.md) | Whether a rule a line head answers can set a character before the line's origin — Appendix D and Appendix E at the boundary after a line-head Western word space or a line-head sentence-final one em, and pattern ③ under a first-line indent below half an em — and what a line that cannot give back enough does instead | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [tolerance-exhaustion](tolerance-exhaustion.md) | What composition did when no complete arrangement met a caller's quality threshold — superseded by [line-break-cost](line-break-cost.md), whose search has no threshold | nothing now: it applied to `jlreq_line`, which no longer exists |
| [widow-threshold](widow-threshold.md) | What §3.5.4 leaves open about widow adjustment and an unsatisfiable threshold, and which rule the report of a short last line cites | [`paragraph` / `pipeline`](../../crates/jlreq-core/src/paragraph.rs) |
| [mono-ruby-separation-split](mono-ruby-separation-split.md) | How mono-ruby overhang surplus splits and how demands at a shared boundary combine | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [group-ruby-flush-single-character](group-ruby-flush-single-character.md) | What §3.3.6's `flush` method does for a group-ruby run of exactly one ruby character | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [jukugo-group-layout-distribution](jukugo-group-layout-distribution.md) | Which of §3.3.6's two methods §3.3.7¶2's `group` answer means, and whether `ruby.group_distribution` selects anything inside a jukugo compound | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [annotation-inside-the-line-box](annotation-inside-the-line-box.md) | Whether the room a line reserves for its annotation is the room the annotation is drawn in | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [one-geometry-and-the-widow](one-geometry-and-the-widow.md) | Which measurements ADR 0017's single geometry governs, and whether §3.5.4's widow may be bought with a line that leaves the measure | [`spec` / `pipeline`](../../crates/jlreq-core/src/pipeline.rs) |
| [synthetic-skew](synthetic-skew.md) | Which synthetic skew angles a system font match may ask a renderer for, what the angle means, and whether a skew changes composition, where JLReq composes on the character frame and never asks for a slanted face | [`units` / `font`](../../crates/jlreq/src/font.rs) |
| [em-fraction-rounding](em-fraction-rounding.md) | Which whole number of 1/720 em units holds a caller's ruby size or glyph scale, which integer length that rational scale resolves to, and which way either tie falls | [`options` / `units`](../../crates/jlreq/src/units.rs) |
| [proportional-distribution-remainder](proportional-distribution-remainder.md) | How an amount divides in proportion to the character size over spaces with limits, how each share rounds, and which units `adjustment.remainder` orders | [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) |

Promoted from the second and third engines' observations:

| Reading | Question | How it was observed |
| --- | --- | --- |
| [expansion-ladder-scope](expansion-ladder-scope.md) | Which coordinates §3.8.4's Japanese–Latin ceiling is asked at, and which sites its fourth step re-levels | `just census expansion` |
| [formula-math-token-adjacency](formula-math-token-adjacency.md) | Whether a math symbol's quarter em in an independent formula opens beside an adjacent math symbol or operator, where §3.7.4 names only operand classes | Case `3.7.4/adjacent-math-symbol-and-operator-are-solid`; `just census construct-breaks` |
| [tate-chu-yoko-spacing-sources](tate-chu-yoko-spacing-sources.md) | Whether §3.2.5's prose or Table 1's cl-30 row states the natural space beside a run, why reduction cannot pass the space actually set while expansion may open a solid boundary, and why a boundary touching a tab sign of the line belongs to neither ladder | `just census tate-chu-yoko`, `tabs` |
| [construct-break-refusal](construct-break-refusal.md) | Whether a break the caller states inside an indivisible construct is refused or declined, where §3.7.4 lets a formula break, what a construct nested in another answers, whether any kinsoku level reaches it, and how the protocol carries the refusal | Cases `C.2-note-13/break-inside-a-tate-chu-yoko-run-is-refused`, `3.7.4/break-beside-no-math-token-is-refused` and three more the file names; `just census construct-breaks` |
| [ruby-overhang-permission](ruby-overhang-permission.md) | Whether §3.3.8 rule 2's kana neighbor is a script or a class, whose em a Table 1 `hang` term was measured in, which side each allowance is available on, whose characters its full-width size is measured in, what a middle dot allows, and what a reduced line leaves under a reading | `just census ruby`; case `3.3.8/reading-holds-the-quarter-em-that-remains` |
| [ruby-distribution-and-rounding](ruby-distribution-and-rounding.md) | What §3.3.6 does for a run of one, what its outer units are, which way an odd unit falls, what §F.3's self-referring total evaluates to, in which order it is spent, and how a base character at both line edges spends its assignment | `just census ruby` |
| [ornamented-complex-geometry](ornamented-complex-geometry.md) | What an emphasis mark is centered on, how many complexes an emphasis run is, and where §3.7.1's annotation sits | `just census constructs` |
| [stacked-structure-geometry](stacked-structure-geometry.md) | Which positions a warichu may divide at, whether its balance sentence is a bound, whose advance a structure's trailing and leading space is part of, and where §3.4.3's balance ranks against the line it stands on | `just census constructs` |
| [warichu-bracket-listing](warichu-bracket-listing.md) | Whether the `warichu-bracket` role narrows a key §A.28 and §A.29 list or reaches cl-28 and cl-29 with any bracket | `just census constructs` |
| [tab-line-correspondence](tab-line-correspondence.md) | What a tab sign with no stop left does, whether §3.6.3's cut answers to §3.1, what §3.6.1's count is counted over, which of a jidori and a tate-chu-yoko run holds a coordinate a stop can name, and whether a structure that stacks its text off the line holds a sign standing at its first character | `just census tabs` |
| [jidori-room-and-solid-boundaries](jidori-room-and-solid-boundaries.md) | What §3.7.3 measures its room in, which boundaries it sets solid, and where a run with no boundary left stands | `just census tabs`, `constructs` |
| [jidori-tab-reservation](jidori-tab-reservation.md) | How resolved tab positions determine jidori room, and how reserved space affects an aligned target inside or outside the run | Engine regressions for [#50](https://github.com/34dipity/jlreq/issues/50) and [#47](https://github.com/34dipity/jlreq/issues/47) |
| [unstated-alignment](unstated-alignment.md) | What a request that states no `alignment` asks for | `just census tabs`, `widow`; case `3.5.4/widow-keeps-two-clusters-on-last-line` |
| [inexpressible-advance-remarks](inexpressible-advance-remarks.md) | Whether an Appendix A Remarks cell naming only an unexpressible advance excludes its listing or qualifies nothing | `just census vertical` |
| [jidori-inserted-space-locale-split](jidori-inserted-space-locale-split.md) | How many sides of an inserted space §3.7.3 opens, where its two renderings state opposite rules | `just census constructs` |
| [line-edge-word-space](line-edge-word-space.md) | Geometry of a Western word space at a line or subline edge | `just census vertical` |
| [tate-chu-yoko-space-at-a-wrap](tate-chu-yoko-space-at-a-wrap.md) | Which of §3.2.5's amounts survive a line break beside a tate-chu-yoko run | `just census tate-chu-yoko` |
| [line-break-relaxation-reach](line-break-relaxation-reach.md) | What each of §C.3's levels relaxes, whether its common prohibitions hold a warichu's own brackets, whether an entry that names a character reaches it in a class a construct gives it, whether two identical characters are "of the same kind" and what makes them identical, which tables a character §B.2 notes 14 to 16 reclassify is read at, and whether the entry for U+3005 relaxes anything of its own under `reclassify` | `just census break`; the file names the inputs the census's representatives cannot reach |
| [phonetic-jukugo-arrangement](phonetic-jukugo-arrangement.md) | Whether §F.2's first choice is an order of placement or a ranking of arrangements | `just census ruby`; case `F.2/following-overhang-precedes-expansion` |
| [emphasis-inside-a-warichu](emphasis-inside-a-warichu.md) | Where an emphasis mark stands across the line when its base character is on one of a warichu's sublines | No census reaches it; the file names the input |
| [integer-contract-edges](integer-contract-edges.md) | What a layout reports where an exact number passes the `i32` range a response holds, whether `layout.overfull` reads the exact width or the reported one, which whole number an amount JLReq states in ems becomes at an em the fraction does not divide, and where the reading stops | `just census magnitude` |

Compare the [frame rules](frame-normalization.md) before testing [policy choices](policy-answers-without-a-case.md).
The [tab example](tab-targets-after-reduction.md) shows how the advance changes when the preceding space shrinks.

## Compare implementations

The Rust core [classifies characters](../../crates/jlreq-core/src/spec.rs) and [normalizes runs](../../crates/jlreq-core/src/normalize.rs) before it [composes lines](../../crates/jlreq-core/src/pipeline.rs).
The [paragraph model](../../crates/jlreq-core/src/paragraph.rs) defines the input to composition.
The public library handles [font selection](../../crates/jlreq/src/font.rs), [shaping](../../crates/jlreq/src/engine/shaping.rs), and [length conversion](../../crates/jlreq/src/units.rs).

The [OCaml](../../engines/ocaml/README.md), [Racket](../../engines/racket/README.md), and [Haskell](../../engines/haskell/README.md) engines interpret the same specification independently.
Use [engine comparisons](../generated/conformance-summary.md) to reproduce a difference.
Check the relevant clause and the reading before deciding which result to expect.
