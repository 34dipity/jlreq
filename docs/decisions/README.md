# Published readings

Use the records here to see how the library answers a question that JLReq leaves open.
Each record links to the [detailed readings](../readings/README.md) for source passages, calculations, and competing interpretations.
The [conformance suite](../design/conformance.md) needs a case that distinguishes each permitted answer.

## Identify the character

Start with [ambiguous listings](ambiguous-context.md) and [unlisted characters](unlisted-code-point.md).
The classification depends on [frame restrictions](inexpressible-advance-remarks.md), [compatibility ideographs](compatibility-ideographs.md), and [grouped numeral qualification](grouped-numeral-qualification.md).
A [European numeral](european-numeral-by-code-point.md) uses its character key for the relevant break rule.
A [warichu bracket](warichu-bracket-listing.md) needs a matching listing.

## Measure a line

Check [frame normalization](frame-normalization.md) before applying the [integer bounds](integer-contract-edges.md).
The rules for [edge spaces](line-edge-word-space.md) and [opening brackets](line-head-opening-bracket.md) keep the [first visible character](nothing-before-the-line-head.md) within the line.
For dividing marks, determine the [sentence role](sentence-terminator-inference.md) before choosing [medial spacing](sentence-medial-dividing-mark.md) or the [final em](sentence-final-one-em-realization.md).

[Expansion stages](expansion-ladder-scope.md) distinguish [inseparable marks](inseparable-character-kind.md) and [Western pairs](western-character-fourth-order-expansion.md).
[Proportional distribution](proportional-distribution-remainder.md) assigns indivisible units.
For tate-chu-yoko, check the [source of each space](tate-chu-yoko-spacing-sources.md) and its [behavior at a wrap](tate-chu-yoko-space-at-a-wrap.md).

## Choose breaks

The [relaxation levels](line-break-relaxation-reach.md) and [construct restrictions](construct-break-refusal.md) determine the legal boundaries.
The [line cost](line-break-cost.md) then compares them under the selected [spacing preference](adjustment-preference.md).
The [tolerance fallback](tolerance-exhaustion.md) describes a retired search.

The [widow threshold](widow-threshold.md) can trigger a [second pass](one-geometry-and-the-widow.md).
A missing [alignment](unstated-alignment.md) affects how the composer fills the shortened line.
The [policy cases](policy-answers-without-a-case.md) explain how tests distinguish alternatives.

## Place tabs and constructs

Read the [tab counting rule](tab-line-correspondence.md) before [character alignment](specified-character-tab-alignment.md) and [stop selection after reduction](tab-targets-after-reduction.md).
Jidori combines [available room](jidori-room-and-solid-boundaries.md), [inserted spaces](jidori-inserted-space-locale-split.md), and [tab reservation](jidori-tab-reservation.md).
The [stacked structures](stacked-structure-geometry.md) and [formula pairs](formula-math-token-adjacency.md) have their own internal spacing.

## Place readings and marks

Use [ruby size rounding](em-fraction-rounding.md) to compare the reading with its base.
The [distribution rules](ruby-distribution-and-rounding.md) cover group spacing and the [single flush character](group-ruby-flush-single-character.md).
Check [overhang](ruby-overhang-permission.md) and [mono ruby separation](mono-ruby-separation-split.md) at neighboring characters.

Jukugo placement depends on [declared groups](jukugo-ruby-unset-group.md), [compound spacing](jukugo-group-layout-distribution.md), and [phonetic order](phonetic-jukugo-arrangement.md).
The [line box](annotation-inside-the-line-box.md) holds annotations for [ornamented characters](ornamented-complex-geometry.md) and [emphasis inside warichu](emphasis-inside-a-warichu.md).
[Synthetic skew](synthetic-skew.md) changes drawing alone.
