<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0047: Source member metrics for annotations

- Status: proposed
- Date: 2026-10-14
- Extends [normalized geometry](0017-normalized-line-geometry.md) and [construct ordinal precedence](0046-construct-class-precedence.md).

## Context

A parallel construct can charge its full inline extent to one member and zero to later members while retaining every member in the rendered result.
That line charge does not measure the body of an individual member.
Using it for a nested Ruby base can turn a visible base into a zero-width interval, misplace the reading, and create unnecessary separation.
Summing source advances also counts the same inline region more than once when members occupy parallel lanes.
Collapsing members before selecting annotations can lose a later member's annotation and structural class altogether.

The existing Ruby distribution reading requires measurements of the actual base body.
For a body of 1,000 units and a reading of 500 units, the default JIS distribution places 250 units on either side.
Neither a zero aggregate charge nor the number of source members changes that measurement.
The relevant serial rules are recorded in [Ruby distribution](../decisions/ruby-distribution-and-rounding.md) and [single-character group distribution](../decisions/group-ruby-flush-single-character.md).

## Decision

Keep source body projection separate from the charge that advances the containing line.
The Rust [measurement owner](../../crates/jlreq-core/src/pipeline/adjustment.rs) represents shaped, formula, turned, and line-tab bodies with `SourceMemberBody`.
A shaped body retains its advance after the existing frame trim, a mathematical formula body uses its inline em, and a turned body projects its block em onto the parent's inline axis.
A tab identified by the paragraph as a sign of the line has no visible body and projects to zero.
Its resolved cursor displacement remains separate from that body projection.
A tab inside a consumed parallel unit retains its ordinary member projection, as required by the [tab correspondence reading](../decisions/tab-line-correspondence.md).
An annotation whose only base member is a line tab retains a zero-width interval at that member's actual site.
Discarding the interval would silently discard the accepted annotation.
The selector preserves the existing machine-integer saturation policy.
Its variants carry `InlineExtent` or `BlockExtent`, and turning explicitly projects the member's block axis onto the enclosing inline axis.
Body and unit-charge intervals carry `WideOffset<Inline>`; reading extents and clearance carry `WideExtent<Inline>`.
The private wide-extent clamp operations own the native arithmetic, while recorded adapters connect the existing integer apportionment and spacing interfaces.
The aggregate line-charge operation retains its separate purpose.

Measure a Ruby base from the envelope of its natural projected member intervals.
Keep that body envelope distinct from the enclosing parallel unit and its external boundaries.
Both the [Ruby planner](../../crates/jlreq-core/src/pipeline/ruby.rs) and [placement](../../crates/jlreq-core/src/pipeline/placement.rs) must consume source body measurements.
Source adjacency alone does not create an expansion slot between parallel members.
For an accepted nested annotation in a fixed parallel construct, retain the existing member placement and provide any required clearance outside the containing unit.
This is a project policy for parallel nesting, rather than an additional rule attributed to JLReq's serial distribution text.
Serial Ruby distribution, frame normalization, and rounding retain their existing behavior.
For a single serial base, its normalized body remains distinct from the charge of the selected line.
An ordinary suppressed line-head member and an ordinary line-end member use that selected-line charge for their owner interval.
The actual shared reading plan supplies any reading excess outside the owner, while the existing serial remainder policy remains a lower bound on clearance.
The singleton owner rule does not determine multi-member retained geometry.
For a multi-member serial base, `RubyBodyContext` selects the actual line and caches its serial or fixed-parallel topology before measuring members.
The typed retained-member boundary suppresses the body and following internal Table 1 boundary of a suppressed line-head member, and suppresses the body of a terminal Western word space.
It preserves the preceding boundary, interior word spaces, structural roles, and the immutable body of singleton and fixed-parallel bases.
Invalid source, base, member or line metadata returns the existing `ClusterSourceInvalid` category.
Natural Group allocation and the final body-envelope consumer use this same selected-line boundary.
The Group allocation remains seeded from the natural retained extent rather than the final envelope after Ruby gaps have been painted.
Adding a body and its following boundary preserves the two existing wide clamp stages in their original order.
These supplied-metric decisions require their own source-bound proofs; finite line-enclosure cases do not establish arbitrary whole-layout refinement.

`RubyBaseTopology` distinguishes serial bases from fixed parallel bases.
A base containing rendered parallel geometry uses the fixed topology, including a range that also covers ordinary members.
The serial phonetic solver and internal distribution plan require serial topology.
Fixed parallel jukugo uses the existing materialization policy: per-run placement when each run has at most two annotation clusters, otherwise group placement with JIS distribution.
This explicit routing retains the readings while applying the fixed-geometry policy; it does not claim that the serial phonetic model establishes parallel placement.

The clearance producer identifies the containing unit's boundaries and the member that carries its line charge.
Ruby measurement and composition use the same rendered-unit resolver, its precedence, and its line-clipped consumed range.
Selecting an owner independently from a member's innermost declaration can disagree with the unit the compositor actually consumes.
The [composition consumer](../../crates/jlreq-core/src/pipeline/composition.rs) must apply that charge when it advances past the unit.
Moving clearance to an internal source boundary that the structural renderer does not consume is invalid.

Reference grouping must retain the source members' annotation ownership, normalized body data, and leading and trailing classes.
Collapsing a group must preserve the data needed to paint annotations belonging to every member.
Painting retains the existing line annotation side and original construct ordinals.

## Assurance

The pure body selector requires a production-importing proof over every machine-integer input and each body variant, reachable assertions, and satisfiable branch and saturation witnesses.
Broken production projection must fail its named assertion and pass after byte restoration.
Envelope, clearance, and placement properties require their own source-bound obligations and actual producer-to-consumer connections.
Finite native cases cover head, tail, and whole-range annotations, short and oversized readings, parallel construct variants, and supported writing modes.
They retain ordinary normalization and distribution controls.
An independent reference disagreement requires tracing the measurements and governing contract; agreement by itself does not choose the correct geometry.

Compiler and standard-library semantics remain explicit trust boundaries.
Scalar proofs and finite cases do not establish complete segmentation, classification, annotation traversal, or whole-engine equivalence.
No completed body-selector receipt certifies an unfinished envelope or clearance consumer.
The Rust selected-line consumer relies on the existing candidate filter excluding every interior Furiwake break.
Arbitrary-span measurement can retain a clipped lookup range, while Furiwake rendering retains its complete source range.
Their agreement on actual selected lines is an additional invariant beyond the scalar unit-step proof.
The private geometry `Option` compresses the current single `ClusterSourceInvalid` failure category; adding another resolver error category requires reconsidering that boundary.

The admitted Ruby and line-tab regressions expose an additional planning boundary.
The previous natural Ruby calculation used unresolved tab advances, while attachment placement saw sites after absolute tabs resolved.
Tab resolution can also overwrite Ruby clearance carried by the tab's ordinary advance.
The zero-body projection does not repair either consumer mismatch.
Treating the unresolved tab as zero displacement is also insufficient: a reading that fits the naturally resolved span must not acquire unnecessary clearance or become overfull.
The [tab resolver](../../crates/jlreq-core/src/pipeline/placement.rs) now exposes a pure entry point with an explicit origin, preserving its existing stop and field calculations.
It avoids calling Ruby planning back while resolving geometry for a candidate.
The [joint producer](../../crates/jlreq-core/src/pipeline/composition/joint.rs) now retains the candidate's resolved displacement, reservation, projected body envelope, and materialized reading plans together.
It preserves the distinction between a terminal field reservation and an annotation tail before later field content.
It rechecks the actual geometry after the existing line reductions and expansions.
Paragraph validation admits equal and nested Ruby ranges, so the proof cannot assume a single annotation per field or unit.

The tab field now measures Character alignment from the actual rendered source site, including a member in a parallel lane.
End and Center alignment use the actual field cursor and the terminal reservation's meaning.
The resolver advances through the same consumed units as the renderer and applies only the adjustment at each unit's consumed tail.
A retained source-index adjustment inside a parallel unit is not an additional movement of the containing line.
Candidate evaluation and final placement now use the same adjusted and resolved body-plan producer for lines containing tabs.
Evaluation uses the actual reduced width after hanging and refuses a physically overfull candidate's claim to fit, while retaining the existing natural shortfall policy for fitting candidates.
Positive expansion now carries an `ExpansionWindow` from the same natural tab resolution into the ordinary and joint producers.
When a line tab resolves to Start alignment and its actual charged field origin reaches the selected target, the ladder excludes every preceding boundary and retains only the suffix's legal sites.
A selected Start stop whose reservation or wide pressure carries the field origin beyond its target adds no new exclusion window.
The resolver intersects each observed window with the already retained window, preserving earlier Start exclusions across later non-Start, unresolved, or unattained tabs.
The intersection retains the larger native cutoff and does not reopen an excluded boundary.
This operation composes observed constraints; its commutativity does not permit reordering actual tabs or stop selection.
The selector compares the actual cursor after ordered tab displacement, wide pressure, and consumed-tail adjustment with the selected target.
An attained Character field also retains its first matching source member as an explicit marker boundary.
Its window excludes boundaries before that marker only when the actual marker position at the charged field origin reaches the selected stop.
The resolver renders that observation from the actual field origin through the same field-body consumer, preserving the existing zero-origin offset calculation separately.
Ordered saturating coordinates do not admit a general translation law: a zero-origin marker offset can saturate while the marker rendered from a negative origin remains away from the stop.
A found marker at zero offset remains distinct from an absent marker; absence retains the existing End fallback and can lawfully leave a short line.
The native offset selector preserves Start zero, Center truncation toward zero, and the complete End or Character extent.
The native unit-advance helper preserves the existing ordered body, wide-pressure and consumed-tail clamp stages.
Proofs of those scalar helpers do not establish the complete renderer traversal or the inverse alignment calculation for arbitrary saturated private inputs.
An `ExpansionPlan` now couples the retained window with its physical spacing response through the ordinary and joint line-adjustment boundary.
For a naturally attained terminal Center field, the observer retains the full anchor extent before halving and the removable gap above the actual reservation and pressure floor.
The Center response is admitted only for a nonnegative floor, nonnegative field advances, unchanged actual-origin content extent and an actual centered point at the selected stop.
The actual field body must also end within the paragraph's finite measure; an oversized private body retains its previous linear response instead of receiving a false positive-growth witness.
This does not refuse existing negative-origin or oversized private inputs.
For a positive effective deficit, the response chooses the least physical spacing from the Center parity branch and the tab-floor branch before applying the existing Table 6 ladder.
Crossing that floor can make the Center target unattainable, following the existing nonnegative tab-distance behavior rather than adding artificial tail padding.
Native scalar integration requires the actual ordered tab, unit and terminal-reservation helpers to reach the finite measure with no smaller spacing, including odd terminal reservation meanings.
The current integration harnesses cover the nonnegative pretab-cursor frame and retain an exact bridge from its admitted wide inputs to finite carriers.
Negative pretab coordinates with cancelling wide pressure require a separate actual-origin refinement; the observer's nonnegative floor does not prove that its pretab cursor is nonnegative.
General rendered-unit consumption, multiple-site allocation and joint pressure after the natural observation remain separate connection obligations.
Positive expansion visits the same consumed units as tab resolution and painting, and assigns a site only to each nonterminal unit's consumed tail.
An internal source boundary of a parallel unit therefore cannot receive an adjustment that the containing line never consumes.
Invalid consumed-tail indices return the existing typed invariant error instead of receiving an expansion site.
Its stages, bounded ceilings, residual membership, and remainder policy operate on those retained sites.
This prevents prefix expansion from being charged toward line completion when the absolute Start tab absorbs it.
A suffix without legal expansion capacity retains the existing lawful shortfall instead of acquiring artificial tail padding.
The pure selector, projection, window intersection and its projected composition, ordered tab-span qualification, and consumed-tail bounds require native proofs, and the single unbounded effective-site connection requires its separate finite production-importing allocation and tab-distance law.
Full consumed-site refinement, multiple effective-site completeness, general effective justification under End, Center or Character, missing stops, and subsequent joint pressure remain separate obligations.
The tab trace records the final rendered source sites after spacing decisions, so its event order follows that computation rather than the earlier provisional resolution.

A Jidori reservation also has separate meaning and consumption slots.
An allocation outside a parallel unit records its reservation at that consumed unit's last member, including when the requested source member is internal.
The requested source range remains separate from this consumption boundary.
The consumed unit's head carries the advance, so a reservation at a parallel tail is included in the actual cursor before terminal field exclusion.
The slot adapter uses the same actual consumed-unit resolver as rendering and returns an invariant error for an invalid index or owner range.
Natural measurement does not append an ordinary serial body for a parallel unit's last member or subtract an ordinary serial tail allowance from that member.
The shared candidate checks frozen Jidori floors from the actual selected source site through the charged end of its last consumed unit.
This floor check does not establish minimal padding or correct natural measurement for every partial or enclosing Jidori range.

A partial Jidori can start inside a parallel unit whose aggregate advance belongs to an earlier member outside the selected range.
Summing only selected advances can therefore report zero natural width for a visible later-row body and reserve unnecessary space.
Untabbed Jidori preparation now renders its immutable ordinary baseline once when the first such run needs it, and shares that body across the line's untabbed runs.
It measures from the selected source site's actual position through the charged end of the last consumed unit, including an offset inside that unit.
The legacy explicit-range adapter and final joint floor checker use the same validated consumed-span geometry boundary.
Natural serial terminal measurement retains its existing effective body value, while the final checker retains its existing ordered terminal correction.
The native integer contract preserves each offset and extent clamp stage, rather than assuming that translation cancels for saturated coordinates.
Whole lookup and rendering refinement, shared-unit allocation between multiple Jidori runs, and arbitrary-prefix compatibility remain separate obligations.

Jidori preparation now accepts an immutable supplied baseline before deciding whether a tab origin is needed.
Its typed preparation result either contains the finished untabbed plan or an opaque tabbed state that requires an explicit origin for completion.
The legacy entry consumes these same transitions and preserves the order of baseline calculation, untabbed preparation, and first necessary Ruby-origin evaluation.
The transition proof alone does not establish its consumer or repair every partial Jidori range.

Exterior Ruby pressure requires exact storage separate from ordinary narrow advances.
An admitted reading can sum several valid cluster advances beyond the narrow coordinate range.
The body renderer therefore has an explicit wide-pressure entry that applies a nonnegative charge once at a consumed unit's head and rejects a charge at a skipped internal member.
An empty pressure slice preserves the ordinary renderer's behavior.
Requested pressure growth alone does not establish actual geometric progress or convergence.

The neighbor policy now accepts supplied retained spacing while preserving the existing nominal-spacing entry.
For a joint plan, the leading bound is the previous rendered unit's body end plus retained Table 1 spacing minus the allowance calculated from that retained spacing.
The trailing bound is the next rendered unit's start minus retained spacing plus its corresponding allowance.
Retained spacing is capped by both nominal Table 1 spacing and the nonnegative actual gap.
Additional blank created by tabs or line adjustment remains available without counting Table 1 spacing twice.

The shared route starts from an immutable ordinary baseline with unresolved line-tab charges set to zero.
It freezes Group distribution from the initially resolved body and keeps that allocation separate from later exterior pressure.
Every original construct and materialized span retains its own identity, including equal or nested ranges.
Only serial phonetic Jukugo uses the supplied-geometry solver; fixed parallel geometry retains the existing per-run or Group materialization policy.
Each successful phonetic result supplies every run's absolute reading start.
The final checker also verifies the materialized reading hulls, their supplied bounds, and their nonoverlap beyond the solver's finite proof bound.
Each positive repair consumes a search transition, and an unrepresentable wide reservation returns `InlineReservationOverflow`.
Deficits measured against the same immutable body are joined by their complete physical pressure site before application.
The join retains the largest nonnegative deficit for Leading or the exact consumed-head and meaning-tail pair, preserving every annotation and independent site.
Each positive joined growth consumes one transition and is checked-added once to the previous pressure; a later body snapshot supplies fresh deficits.
The charge and reservation destinations and both sums are validated before either component is changed.
Frozen Group allocations remain separate instructions, and the sharing rule does not establish geometric monotonicity or convergence through tabs and absolute reading anchors.
The existing shared-boundary minimum remains a maximum, as recorded in [Mono Ruby separation](../decisions/mono-ruby-separation-split.md).
Legibility between different Ruby constructs is a separate policy; the nonoverlap check above applies to the serial phonetic construct's own readings.
An empty complete repair traversal constructs the private checked candidate that final placement consumes.
Saved structure events and actual Ruby events describe that same body and those same reading plans.
These transitions establish the implemented checking boundary, not a proof of arbitrary-input convergence, globally minimal padding, or complete justification.

## Alternatives

Replacing every base measurement with the placed advance can mix boundary adjustment into the body measurement.
Summing every original advance duplicates parallel inline regions.
Changing only the final reading position leaves incorrect separation in planning and line composition.
Reflowing fixed structural lanes to consume source-index distribution gaps would introduce a separate layout policy.

## Consequences

Annotations retain the original source body's geometry while the containing unit owns the charge used by line composition.
The type and consumer boundaries distinguish those two quantities and require evidence for both.
The tabbed Ruby route now checks and consumes the same planned measurements and clearance.
The complete Rust assurance scope remains unfinished, including general natural measurement, arbitrary-run proof coverage, convergence, and complete effective justification.
