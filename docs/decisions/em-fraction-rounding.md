<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: how a stated fraction of an em becomes an integer length

- Applies to: `RubyScale` and `GlyphScale` in [`options`](../../crates/jlreq/src/options.rs), through `nearest_720th` and `resolve_720th` in [`units`](../../crates/jlreq/src/units.rs)
- Standing: `Unstated`.
  This is the facade's conversion of a number its caller passes, not an answer at a matrix coordinate.
  The conformance protocol states a reading's size as the `size` and the cluster advances of its annotation's shaped text, integers in the caller's own unit, so no request carries a fraction of the em, no case measures this, and no reference engine converts one.
  What is published here is both the integer the facade holds a stated fraction as and the integer length it resolves that rational scale to, precisely enough that any implementation taking a fraction of the em from its caller gives the same result.
- JLReq: §3.3.3; the unit is [ADR 0007](../adr/0007-two-scalars-and-the-fixed-point-unit.md)'s and the two-number size is [ADR 0033](../adr/0033-one-character-size-is-two-numbers.md)'s
- Related: [ruby-distribution-and-rounding](ruby-distribution-and-rounding.md), which rounds lengths inside a line rather than a stated size

Below, a *scale unit* is 1/720 of the em the proportion is stated against, and a count of scale units is always a whole number.
A *length unit* is one unit of the positive integer base em the held scale is applied to; in the facade it is one 26.6 subpixel.

## The silence

§3.3.3 states the size of ruby as a proportion of the size of its base characters, three times, and never on a grid:

> The character size of ruby characters is, in principle, the half size of the base characters (see Figure 114).

> One-third-ruby for vertical layout has the dimension of the half of the base character in width and the one third in height.
> Those for horizontal writing mode have the dimension of half of the base characters in height and one third in width (see Figure 115).

> When ruby is attached to twelve point or larger base characters (usually used for headings), the size of the ruby character is generally smaller than half the size of the base characters, considering the proportion of the sizes of base characters and ruby.

The third names no proportion at all, which is why `RubyScale::try_new` takes one from the caller.
jlreq holds it, per axis, as a count of units.
ADR 0007 chose 720 so that every fraction JLReq names — halves, thirds, quarters, fifths and eighths — is a whole number of units, and ADR 0033 made one character size two such counts, the ruby's first and then any span's, as `GlyphScale`.

A proportion the caller states need not be a whole number of units, and one written as a binary32 `f32` is never one of JLReq's thirds.
`1.0 / 3.0` is 0.3333333432674407958984375, a little above a third, and a third written to seven places, `0.3333333`, is 0.333333313465118408203125, a little below.
So every stated proportion has to land on one of two adjacent counts, and JLReq, which states sizes and never a representation of them, does not say which.

`GlyphScale` has less still to go on.
JLReq describes no 長体 or 平体 at all, as the type's own documentation says, and a glyph scale is only the same two-number channel offered on an ordinary span and held in the same unit.
Whatever answers for ruby answers for it, because the two are one conversion.

JLReq is equally silent about the second conversion.
Once the proportion is held as an exact rational count of scale units, neither §3.3.3 nor the facade's 26.6 drawing contract says which whole length unit represents a result between two integers.

Until this reading the facade truncated: it took the product of the `f32` and 720 in `f32` and dropped what followed the point.
`RubyScale::try_new`'s documentation promised the nearest 720th, and the two disagreed wherever the product's fractional part was a half or more.
`0.3333333` was held as 239 units rather than the 240 of `RubyScale::THIRD`, and `0.99999994`, the largest `f32` below one, was held as 719, which narrowed a character `GlyphScale::NONE` leaves alone.
The first version of this reading corrected that conversion but deliberately left the next one unchanged: applying the held count `n` to a base em `E` used `floor(E × n / 720)`.
That second truncation always chose the smaller length, so a 1,025-unit base at half scale became 512 rather than the equally distant 513, and at third scale became 341 although 342 is nearer.

## The reading

**A stated proportion `v` is held as `n = max(1, floor(720 × v + 1/2))` units, where `v` is the exact value of the binary32 number the caller passed.** That is the 720th nearest the proportion, the larger of the two at a tie, and one unit where the nearest would be none.

**That held count resolves against a positive integer base em `E` as `L = max(1, floor(E × n / 720 + 1/2))` length units.** The product is exact, the nearest whole length is chosen, the larger is chosen at a tie, and an accepted positive scale never becomes a zero-length size.

- **Exact.** `720 × v` is the exact product of the rational number `v` is and 720, not a rounded one.
  An implementation can compute it in binary64, where the product of any binary32 value and 720 is exact because a 24-bit significand times 720, which needs 6 significant bits, fits in 53, or in integers or rationals.
  It must not round the product to binary32 first, because that rounding can land exactly on a half the exact product lies below, and a rounding of the rounded product then answers one unit too many.
  `0.5534722` is 0.553472220897674560546875, which is 398.49999904632568359375 units and is held as 398; its binary32 product is exactly 398.5, which a rounding of that product would hold as 399.
  Of the 1,065,353,216 binary32 values above zero and at most one, 404 are like this.
- **Ties.** `720 × v` is a whole number and a half only where `v` is an odd multiple of 1/32, because a binary32 value is a whole number over a power of two and half a unit is 1/1440 of the em, which is 1/(32 × 45).
  From above zero to one there are sixteen such values, and each is held as the larger count: 1/32 is 22.5 units and is held as 23, 3/32 as 68, and so on in steps of 45 up to 31/32, which is 697.5 units and is held as 698.
- **None is one.** A proportion below 1/1440, whose nearest count is 0, is held as 1, the smallest size the unit states.
  Nothing is clamped at the top, because a proportion of at most one is at most 720 units.
- **What is refused is unchanged.** A proportion that is not finite, is zero or below, or exceeds one is refused before any of the above, as `layout.invalid-option` naming `ruby-scale` or `glyph-scale`.
- **Every axis on its own.** The inline and the block proportion of `RubyScale::try_new` and of `GlyphScale::try_new` are each held by this one rule, independently of the other.
- **Resolution is exact integer arithmetic.** `E × n` is formed before division, and its quotient is increased exactly when the remainder is at least 360.
  Public construction gives `1 <= n <= 720`, and the facade gives `1 <= E <= 536,870,848`, so the product is below 2^39 and the resolved value fits `i32` without saturation.
- **Resolution ties go up.** A remainder of 360 is exactly half a length unit and chooses the larger result, the same tie rule as the conversion into scale units and every positive length the facade quantizes.
- **Resolution keeps a positive floor.** Where `E × n < 360`, zero is the nearest length unit, but zero is not a size and the result is one, as the first conversion does below half a scale unit.
- **A scale does not enlarge its base.** Since `n <= 720`, the positive floor included, `1 <= L <= E`.

Worked values, each a boundary the rule has to get right:

| Stated | Exact value × 720 | Held | Truncation held |
| --- | --- | --- | --- |
| `0.5` | 360 | 360 | 360 |
| `1.0 / 3.0`, which is `0.33333334` | 240.000007152557373046875 | 240 | 240 |
| `0.3333333` | 239.99998569488525390625 | 240 | 239 |
| `0.99999994` | 719.99995708465576171875 | 720 | 719 |
| `0.03125` | 22.5 | 23 | 22 |
| `0.96875` | 697.5 | 698 | 697 |
| `0.5534722` | 398.49999904632568359375 | 398 | 398 |
| `0.0006944444` | 0.4999999701976776123046875 | 1 | 1 |
| `0.0020833332` | 1.4999999105930328369140625 | 1 | 1 |
| `0.0020833334` | 1.5000000782310962677001953125 | 2 | 1 |

The held count is then resolved against the base em in the caller's unit, one axis at a time:

| Base `E` | Held `n` | Exact `E × n / 720` | Resolved `L` | Truncation gave |
| ---: | ---: | ---: | ---: | ---: |
| 1,024 | 240 | 341⅓ | 341 | 341 |
| 1,025 | 240 | 341⅔ | 342 | 341 |
| 1,025 | 360 | 512½ | 513 | 512 |
| 65 | 360 | 32½ | 33 | 32 |
| 1 | 1 | 1/720 | 1 | 1 |
| 2,147,483,647 | 360 | 1,073,741,823½ | 1,073,741,824 | 1,073,741,823 |

## Why

**The proportion is the size JLReq asks for, and the nearest 720th is the size nearest it.** §3.3.3 specifies ruby by proportion — "the half size of the base characters", "one third in width" — and leaves the headings case to a proportion chosen "considering the proportion of the sizes of base characters and ruby".
In each of these the ideal result is ruby set at the stated proportion, and on a grid of units the nearest point is the closest a set size can come to it: never more than half a unit off, where truncation is off by up to a whole unit and always toward the smaller size.
A proportion chosen by eye for a heading is still a proportion, and a representation that shrinks it every time is a representation choosing a proportion nobody chose.

**The nearest held rational must become the nearest drawable length.** The first conversion chooses the scale-unit grid point closest to the caller's proportion.
After that choice, `n/720` is the exact scale the type carries, and choosing the length-unit grid point closest to `E × n/720` is the same requirement in the drawing unit.
Truncation is not neutral: it introduces a second error always toward a smaller character, up to almost one whole subpixel, after the first conversion was deliberately changed to avoid exactly that bias.
At 1,025 units to the em, the former half of 512 is as far from 512½ as 513 but takes the smaller without a reason, and the former third of 341 is twice as far from 341⅔ as 342.

**The same tie rule governs both grids.** The reason §3.3.3 gives for preferring the larger scale-unit count at a tie — avoiding unnecessarily small ruby — applies unchanged when the tie is between two drawable lengths.
Using the facade's existing positive half-up rule at both stages also means that a caller need not learn that a tie grows while a proportion is parsed and shrinks while that same proportion is applied.

**The named sizes have to survive being written as numbers.** ADR 0007 took 720 so that §3.3.3's half and third are exact, and that exactness is worth nothing to a caller who states the third as a number and is held one unit off it.
No binary32 value is a third, so under truncation whether a caller got `RubyScale::THIRD` depended on whether the `f32` nearest what they wrote lay above the third or below it: `1.0 / 3.0` did and `0.3333333` did not.
Under the nearest 720th every binary32 value less than half a unit from the third is the third, from either side.
The declared size of a glyph is the same case: `GlyphScale::NONE` is the scale a renderer leaves alone, and a caller whose "no narrowing" arrives as a proportion a hair below one must not have the character narrowed by a unit.

**The exact value, because a rule stated on a rounded product is a rule about the rounding.** The nearest 720th of the number the caller passed is a property of that number.
The nearest 720th of its binary32 product with 720 is a property of binary32 multiplication, and it differs at 404 inputs.
Stating the rule on the exact value is what lets an implementation in any language, with any arithmetic, give the same integer.

**At a tie, the larger, for two reasons that point the same way.** The two candidates at a tie are equally far from the proportion, so the argument above says nothing, and the choice has to come from elsewhere.
The only sentence of §3.3.3 about a stated size being wrong is its second Note, and it is about a size being too small: ruby at half of very small base characters "will be even more small and illegible".
Taking the larger at a tie never sets a reading smaller than the proportion stated, and costs at most half a unit in the other direction.
And the facade already rounds every length its caller passes to the nearest 26.6 subpixel with a half rounding away from zero, in `units::quantize`; for the positive proportions this conversion accepts that is the same rule, so a caller learns one rule for every number the facade quantizes rather than two.
Half to even is the alternative with an argument of its own, that it leans neither way on average, and it is worse here.
There are only sixteen ties, all at odd thirty-seconds, and half to even would hold 1/32, 3/32 and 5/32 as 22, 68 and 112 units, steps of 46 and 44 between proportions a sixteenth apart, where the larger-at-a-tie rule holds them as 23, 68 and 113, every step the 45 units a sixteenth is.

**One unit at the least, as before.** The floor predates this reading and is kept: a proportion the constructor accepted is above zero, and holding it as zero would build a reading of no extent, which the composer divides by.

## What would change it

A revision of §3.3.3 that stated its sizes on a grid of its own — "to the nearest tenth of the base size", say — would make that grid the answer, and this reading would become the conversion onto it.

A different unit would change the grid and not the rule.
ADR 0007 calls 720 a one-way door; if it were ever walked back through, the stated proportion would be held as the nearest step of the new unit, the larger at a tie, on the exact value.

A drawing contract that required truncation, half-to-even or another named conversion when a rational size reaches its integer geometry would replace the second rule and not the first.

If the conformance protocol ever carries a stated proportion rather than the annotation's integer size and advances, this reading becomes observable, and a case pinning it takes its inputs from the table above.
`0.3333333` tells it from truncation, `0.03125` from half to even and half down, and `0.5534722` from rounding the binary32 product.
