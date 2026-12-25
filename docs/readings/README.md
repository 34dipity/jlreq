# Published readings

JLReq says nothing in some places and two incompatible things in a few.
A library that quietly filled either would publish invention as requirement ([ADR 0009](../adr/0009-generated-data-and-attested-transcription.md),
[ADR 0013](../adr/0013-rules-are-addressed-by-specification-address.md)), so each one is recorded here as what it is, and every answer that passed through one carries `Standing::Unstated` or `Standing::Adjudicated` rather than `Standing::Normative`.

A reading is not a decision about how to implement something.
It is an answer to a question the specification leaves open, published so that an adopter can disagree with it in writing and a conformance case can record both readings rather than only ours.

Each file states four things, in this order and with these headings:

- **The silence** — what the specification says, quoted, and what it does not say.
- **The reading** — what jlreq answers, precisely enough to be implemented from.
- **Why** — the argument, from the specification's own text wherever there is one.
- **What would change it** — what evidence or what revision would make this wrong.

The conformance suite must carry every reading here with *all* of its readings, not only the one this project takes ([conformance.md](../design/conformance.md)).
It names twenty-three of the twenty-three policy questions `spec/derived/questions.tsv` inventories and uses all five published presets.
[policy-answers-without-a-case](policy-answers-without-a-case.md) records the last of them to be named and which kind of gap each had been — for most of them an input that tells the answers apart, and no case written for it yet.
That page used to say the last question's two answers were provably the same answer, and it says why that was wrong.
It also records how the searches for three of the others had gone wrong, because "the sweep found nothing" is the easiest wrong answer to accept here.
The prose in an individual reading preserves names from the implementation it adjudicated; this index links to the current private owner after the crate unification.

The first table below is the set of readings the Rust engine's own development produced.
The second is a set the *second* engine found: writing an independent implementation ([engines/ocaml/](../../engines/ocaml/README.md)) turned up rules that two engines have to agree on to pass the same case and that JLReq states in no sentence and `docs/` stated in no file.
Those were listed in the OCaml engine's README while the port was in progress and are promoted here, bundled by subject rather than one file per rule, because a policy an engine had to be told about is a reading whether it was found by argument or by measurement.
Each one names the census or built-in case that observed it.

A *third* engine ([engines/racket/](../../engines/racket/README.md)) has since been brought to zero differences against both of the others on every census there was then, eleven of them, and that convergence turned up nine more policies of the same kind.
Two of them are subjects nothing here covered and have files of their own in the table below; the other seven belong to subjects already published and were written into those files, one of them into a reading in the *first* table.
A reading found this way is not a weaker reading.
Three implementations — one reading the English transcription, one the Japanese, one the English while holding the Japanese cell for cell in its own tests — answering every request identically have agreed about something JLReq does not state, and what they agreed about belongs here rather than in an engine's README.

Seven more stayed in that engine's README after the nine were published, and are now four files near the foot of the second table.
A fifth file, [emphasis-inside-a-warichu](emphasis-inside-a-warichu.md), is a policy the second engine's source attributed to its README without the README stating it.
Checking each one against the product on the way found two things a census could not.
One of the seven had become JLReq's own statement: a Western word space at the line head offers Appendix D's first stage nothing, as §D.2 note 4 says, since [ADR 0032](../adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md) corrected all three engines.
And several of them reach coordinates no census addresses — a grouped numeral, a unit symbol, the ideographic iteration mark, a construct beside a character a level relaxes, a warichu subline's end, an emphasis run inside a warichu — where the reference engines answer differently.
[line-edge-word-space](line-edge-word-space.md), [line-break-relaxation-reach](line-break-relaxation-reach.md) and [emphasis-inside-a-warichu](emphasis-inside-a-warichu.md) name those coordinates with the input that reproduces each.
Where §B.2 note 13, §C.3 or §3.3.9 settles the difference, the file says so and says which engine's answer is to be corrected.
Two were recorded for a while as disagreements and not published as readings — the iteration mark under `kinsoku.relaxation_mechanism = reclassify` and the boundary just inside a warichu's brackets — and [line-break-relaxation-reach](line-break-relaxation-reach.md) now settles both, from §C.2 note 1 and from §3.1.7, §3.1.8 and §3.4.2.
A later sweep found three more there — what makes two occurrences one character, a character a list names standing in a class a construct gives it, and the halfwidth katakana middle dot — and the same page settles them, from the Japanese text of §C.3's lists and Appendix A's opening note.
Three censuses were then added to reach what those pages had named by hand: `magnitude` at the edges of the integer contract, `construct-breaks` inside every construct, and `relaxation`, which is the sweeps made a census.
They found three more: what a layout reports where a number passes the largest one a response holds and which whole number an amount in ems becomes, which [integer-contract-edges](integer-contract-edges.md) settles; the diagnostic for a full-em frame with no room for its space, which only one engine reported and [frame-normalization](frame-normalization.md) now states precisely; and how a warichu's part on a line is measured where a subline ends with a character that has space after it, which [stacked-structure-geometry](stacked-structure-geometry.md) now states precisely.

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

Every reading in the second table applies to the layout round in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs) — except [inexpressible-advance-remarks](inexpressible-advance-remarks.md) and [warichu-bracket-listing](warichu-bracket-listing.md), which apply to [`spec`](../../crates/jlreq-core/src/spec.rs) — and to the corresponding round of [`engines/ocaml/lib/`](../../engines/ocaml/lib/pipeline.ml) and of [`engines/racket/`](../../engines/racket/README.md).
Each file names the first two by module; the files added since the third engine's convergence name all three.

Two coordinates the same work turned up were for a while in neither table, because they were not readings this project published: they were places the reference engines answered differently, and the rule is to settle a disagreement by returning to JLReq and to `spec/` rather than by copying one engine's answer into another.
Both concerned a tab sign standing inside a structure that does not set its text along the line, both were reported as issues on this repository, and both are now settled — from §3.6.3 and from the geometry §3.2.5,
§3.4.2 and §3.7.2 give those structures, rather than from what any engine answered.
The reading is [tab-line-correspondence](tab-line-correspondence.md) in the second table above,
and [engines/ocaml/README.md](../../engines/ocaml/README.md) records what each engine had answered before it.
The third engine had reached the same answer as the second from the specification rather than from the second engine, and that changed nothing about how the reading arrived: a reading arrives here once one of them is settled against the document,
and never by a majority among implementations.

These are Markdown and not TOML.
An earlier revision of `docs/design/api-spine.md` named them `*.toml`, on the model of the other machine-read files in this repository; they are prose, and the reason is visible in every one of them.
A reading is an argument from the specification's own words, with the alternatives and the reasons they are worse — the four headings above are its shape, not a schema — and a TOML file either flattens that into one quoted string or invents a record format for paragraphs.
Nothing reads these mechanically:
the `conform` gate's overlay keys name a reading by the stem of its file, which is the same whichever extension follows it, and `attest` names the recorded defects rather than the readings.
The spine now says Markdown, and says so here as well as there.
