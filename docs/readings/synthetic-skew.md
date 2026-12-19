<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: which synthetic skew a matched face may ask for, and what it changes

- Applies to: `units::skew_angle`, `FontSynthesis::try_new` and `FontLibrary::register_system_family` in [`crates/jlreq/src/font.rs`](../../crates/jlreq/src/font.rs) and [`crates/jlreq/src/units.rs`](../../crates/jlreq/src/units.rs), under the `system-fonts` feature.
  Neither [`engines/ocaml/`](../../engines/ocaml/README.md) nor [`engines/racket/`](../../engines/racket/README.md) resolves system fonts, and the conformance protocol carries no font at all, so no reference engine holds anything this reading changes; the last section says what one that adds a font matcher must do.
- Standing: `Unstated`
- JLReq: §2.1.2, §2.1.3, §3.3.9, §4.1.1, §4.1.3, §4.1.9 (silence)
- Observed by: no census and no case, since the protocol has no font input.
  `kani_laws::a_held_skew_is_strictly_inside_a_right_angle` in [`crates/jlreq/src/units/kani_laws.rs`](../../crates/jlreq/src/units/kani_laws.rs) proves the domain below for every `f32`, and the unit tests in `units.rs` and `font.rs` hold each value in the table below.

## The silence

§2.1.2 states what composition measures:

> Ideographic (cl-19), hiragana (cl-15) and katakana (cl-16) characters are the same size, and have square character frames of equal dimensions.
> Aligned with the vertical and horizontal center of the character frame, there is a smaller box called the letter face, which contains the actual symbol.
> Character size is measured by the size of the character frame […]
> "Character advance" is a term used to describe the advance width of the character frame of a character.

Every quantity the rest of JLReq composes with — a character advance, the space Table 1 puts between two characters, what Appendix D reduces and Appendix E expands, the length of a line — is stated on the character frame.
The letter face appears only as what the frame contains, and once as what §2.1.3's letter face kerning measures between, a way of reducing spacing this library does not implement.

Where JLReq changes how the characters of a run are drawn, it changes the typeface.
Of the ways §3.3.9's first Note lists to emphasize a run — emphasis dots, a different color, brackets, a line alongside — the one that changes the characters themselves is "selecting a different typeface (for example, Mincho face for normal text and Japanese gothic face for emphasis)".
§4.1.3 says of headings that "Both mincho and Japanese gothic are usually used.
Other type face designs are seldom used."
§4.1.9 sets a run-in heading's number "with Japanese gothic face or bold face".
The one slant JLReq mentions is a whole heading's, and §4.1.1's Note sets it outside books: "Even inclined headings can sometimes be seen.
However, in common books, only vertically written headings are used in vertical writing mode."

So JLReq never asks for a mechanically slanted face and says nothing about one: which angles exist, which way the sign runs, or whether slanting a face changes what composition measures.

The question arrives anyway, from a caller.
`FontLibrary::register_system_family` given `FontSlant::Italic` or `FontSlant::Oblique` asks fontique for a face, and when the installed family has neither a slanted design nor a slant axis, fontique answers with an upright face and a skew angle for the renderer to apply.
It asks for 14 degrees for every italic or oblique request this library makes, and reports the angle through an `i8`, so anything from −128 to 127 can arrive in principle.
0.1.0 quantized that angle to 26.6 and passed it on without asking whether a renderer could draw it.

## The reading

**A synthetic skew changes no composition.** Every advance, space, line break and line of a layout is the same with the skew as without it.
The skew is an instruction to the renderer about the letter face inside a frame composition has already placed, which is why `FontSynthesis` travels beside the glyphs as renderer-side state and nothing in the layout reads it.

**The angle is in degrees, with fontique's sign.** The renderer shears each glyph's outline along the glyph's own horizontal axis by the tangent of the angle per unit of height — with the glyph's y axis pointing up, `x' = x + y · tan(angle)`, `y' = y` — so a positive angle leans the glyph's top toward its right.
fontique asks for `+14` when it synthesizes an italic.

**The domain is the open interval from −90 to 90 degrees, and it bounds the angle as held.** The held angle is the nearest multiple of 1/64 of a degree, a half rounding away from zero: the 26.6 quantization every number the facade holds takes.
A held angle must be strictly less than 90 degrees in magnitude, which is at most 5 759 sixty-fourths, 89.984 375 degrees.
Stated on the reported value `v`: a finite `v` is accepted exactly when `|v| < 90 − 1/128`, that is `|v| < 89.992 187 5`; at exactly 89.992 187 5 the half between 5 759 and 5 760 sixty-fourths rounds away onto 90 degrees, and is refused.
A value below half a sixty-fourth in magnitude, `|v| < 1/128`, is held as 0, which means no skew: upright is inside the domain, and `FontSynthesis::skew` reports it as `None`.

**Outside the domain the match is refused — not clamped, and not dropped.** `register_system_family` returns `LayoutError::InvalidOption` with `OptionKind::SyntheticSkew`, under the stable code `layout.invalid-option`, and registers nothing.
That is the refusal a variation value the same match reports already gets, as `OptionKind::Variation`.

| Reported angle | Held, in 1/64 degree | Answer |
| --- | --- | --- |
| 14 | 896 | held, 14 degrees |
| −14 | −896 | held, −14 degrees |
| 0.007 812 499 5 (the largest `f32` below 1/128) | 0 | held as no skew |
| 0.007 812 5 (1/128) | 1 | held, 1/64 degree |
| 89.984 375 | 5 759 | held |
| 89.992 18 (the largest `f32` below 89.992 187 5) | 5 759 | held |
| 89.992 187 5 | — | refused |
| 90, −90 | — | refused |
| 100 | — | refused |
| 127, −128 (the most fontique can report) | — | refused |
| 2^26 | — | refused; the 26.6 conversion alone would have wrapped it to 0 |
| NaN, +∞, −∞ | — | refused |

## Why

**Composition is on the frame, so a skew is not a composition input.** §2.1.2 measures character size and character advance on the frame and puts the letter face inside it.
A shear along the glyph's horizontal axis moves the letter face and leaves the frame where it was: the horizontal advance a horizontal line composes with and the vertical advance a vertical line composes with are both unchanged.
For composition to consult the skew it would need a rule JLReq does not state, and the one method that measures letter faces, §2.1.3's letter face kerning, is not one this library implements.

**The domain is where the drawing exists.** The tangent maps the open interval from −90 to 90 degrees one-to-one onto every shear there is, so inside it each held angle names exactly one slant and every slant is named once.
At a right angle the tangent has no value.
Past one it repeats: a renderer asked for 100 degrees draws `tan(100°) = tan(−80°)`, a backward slant of 80 degrees, which is not the slant the angle names.
So an angle outside the interval is either one a renderer cannot draw or one it draws as a different angle, and a registration holding it would describe a face other than the one the renderer shows.
OpenType bounds the angle of its registered `slnt` axis the same way, "greater than -90 and less than +90"; that agrees with the argument and is not the argument.

**The bound is on the held angle, because the held angle is what the renderer receives.** 89.995 is less than 90, and its nearest sixty-fourth is 90 exactly; accepting it on the reported value would hand a renderer a right angle.
That is why the reported-value form of the bound is 90 − 1/128 and not 90.
The facade refuses a positive length that rounds to no subpixel on the same ground: a value is validated as the facade will hold it.

**Zero stays in.** A value below half a sixty-fourth rounds to upright, which is drawable and is the drawable angle nearest to it.
Unlike a length, where zero is not a length, zero is an angle, and "no skew" is how fontique itself reports an upright match.

**Refused rather than clamped or dropped, because both would draw something the caller did not ask for.** Clamping to 89.984 375 would register a face slanted differently from the one the matcher said the request needs.
Dropping the skew would register an upright face for a caller who asked for an italic.
Either returns a layout whose drawing differs from the request with nothing saying so, which is what every other boundary of the facade refuses: a variation value from the same match is refused rather than clamped, and a caller's own values are refused as the option that caused them.
The refusal names the option, and uses the stable code the facade already publishes for every refused option rather than a new one.

## What would change it

A revision of JLReq that composes slanted faces — one that stated an advance, a space or a break on the slanted letter face rather than on the frame — would make the first half of this reading wrong.

A fontique release that reports the skew as something other than a signed angle in degrees, a shear factor or the opposite sign, would change the translation into this reading and not the domain; the bound would be restated in the new unit.
A renderer contract that states a narrower domain than the drawable one would be a reason to narrow this one.

**For an engine.** The protocol carries no font, so no reference engine answers anything this reading governs, and nothing under `engines/` is to be corrected.
An engine that adds a system-font matcher holds the synthetic skew its matcher reports to this reading: it quantizes the angle to the nearest 1/64 degree with a half rounding away from zero, holds it when the result is at most 5 759 sixty-fourths in magnitude, refuses the match otherwise with the invalid-option refusal naming the synthetic skew, and changes no advance, space or break because of it.
