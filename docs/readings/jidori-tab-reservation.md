<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: jidori room and absolute tab positions

- Applies to: jidori and tab placement in the Rust, OCaml, Racket, and Haskell engines.
- Standing: `Unstated`.
- JLReq: §3.6.3 and §3.7.3.
- Observed by: the regressions for [#50](https://github.com/34dipity/jlreq/issues/50) and the independent Haskell engine in [#47](https://github.com/34dipity/jlreq/issues/47).

## The silence

§3.6.3 places a target string at an absolute tab position.
§3.7.3 sets a run to a declared length by adjusting character spacing.
Neither section states how these operations interact when a tab occurs inside the run.

The [jidori reading](jidori-room-and-solid-boundaries.md) measures natural extent as the run would stand on the line.
The [tab reading](tab-line-correspondence.md) resolves a line tab from its actual cursor.
The [spacing reading](tate-chu-yoko-spacing-sources.md) gives the tab the complete distance to its target and excludes tab boundaries from character adjacency.

## The reading

The [existing integer contract](integer-contract-edges.md) defines the admitted step and construct extents for this reading.

A jidori run's natural extent includes tabs resolved at the run's actual position on the line.
An unresolved shaped tab advance contributes no estimate of that distance.
Spare room is the nonnegative difference between the declared length and this natural extent.
A naturally wider run remains unreduced.
The natural pass records this extent and its character-spacing shares before later runs add their spacing.
Final tab placement uses those fixed shares and each run's recorded width floor, even if a preceding ordinary tab moves the run's final origin.

Spare room divides over legal character boundaries that do not touch a tab of the line.
Off-line tabs retain their shaped advances and ordinary character boundaries.
Tabs resolve again from the cursor and field widths produced by the adjusted character spacing.
No separate jidori amount follows a resolved tab distance.

A future jidori containing a line tab contributes its unadjusted natural prefix to an earlier tab field until its actual position is known.
A jidori without line tabs contributes its already reserved width, which does not depend on its origin.
After a later run adds character spacing to an earlier field, the earlier run retains its measured floor while its tab alignment uses that final field.
The run order follows source positions and does not depend on the request's declaration order.

Room absorbed by a tab remains reserved after the run's last character.
The resulting run occupies at least its declared length and is never reduced below its natural extent.
When no spare room exists, its natural placement remains unchanged.

A target ending inside the run excludes the reserved space after its last character from its alignment width.
A target continuing outside the run includes that space in the distance to the outside characters.
End, center, and character alignment must account for this distance before choosing the tab advance.
An unattainable alignment uses the existing nonnegative clamp rather than moving text backward.
An ordinary tab advance that already satisfies the reservation remains unchanged.
Otherwise, if integer rounding admits more than one reservation solution, the smallest nonnegative tab advance places the text first and leaves the remaining space after it.

When the run ends with a line tab, its reserved space precedes the outside target even for start alignment.
The tab distance and this reservation are computed together.
If the declared length passes the stop, the alignment gap clamps to zero and the reserved length determines where the outside text can begin.

## Published cases

Run `jlreq-conformance run ENGINE` with the path to the engine executable in place of `ENGINE`.
The [suite](../../crates/jlreq-conformance/suite.ndjson) records the input and expected response for each case.
The [rule assignments](../design/rule-cases.tsv) use the same identifiers to link the input and required observations to §§3.6.2, 3.6.3, and 3.7.3.

In `3.7.3/tabbed-jidori-keeps-the-reachable-start-stop`, the run `a\tb` occupies six cells of 1,000 units each.
The tab starts at 1,000 and advances 2,000 units to the stop at 3,000.
The letter `b` has a natural advance of 1,000 units.
The last cluster includes the remaining 2,000 units of reserved space, so it advances 3,000 units and the line ends at 6,000.

Compare `3.7.3/tabbed-jidori-cursor-at-first-stop` with `3.7.3/tabbed-jidori-cursor-before-first-stop`.
The adjusted cursor reaches 4,000 in both cases.
A stop at 4,000 sends the tab to 12,000, while a stop at 4,001 leaves a gap of one unit.

## Why

A shaped tab advance cannot predict the distance to an absolute stop.
Using it to measure spare room can make the adjustment itself pass a previously reachable stop.
Resolving a stop before adding more space can instead move the target away from that stop.
Measuring the natural run on the line and resolving the adjusted run at its actual cursor avoids both causes.

Reserved space preserves the jidori length when an absolute tab absorbs an adjustment.
Its effect on alignment depends on whether it stands after the target string or between that string's characters.
This distinction follows the positions of the text rather than the order in which the engine computes them.

## What would change it

A revision defining the priority of jidori spacing and tab positions would settle this reading.
A statement making tab boundaries ordinary character adjacencies would change the adjustment sites.
Until then, the absolute target position and the declared run length govern the result together, subject to the existing nonnegative tab clamp.
