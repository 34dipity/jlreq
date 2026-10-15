# Reading: what §3.5.4 leaves open about widow adjustment of paragraphs

- Applies to: `Paragraph`'s widow minimum (`Widow::MinimumClusters`), `Composer::buy_off_a_widow`, `pipeline::placement::widow_penalty` and the `layout.widow` diagnostic in [`crates/jlreq-core/src/`](../../crates/jlreq-core/src/), and the `layout.widow` diagnostic of [`engines/ocaml/`](../../engines/ocaml/README.md) and [`engines/racket/`](../../engines/racket/README.md)
- Standing: `Unstated`
- JLReq: §3.5.4 (silence)

> **Question 4's first mechanism has since been superseded, and questions 1 through 3 stand.**
> This reading first answered "what should composition do when the minimum cannot be met" with one search: steer with a shortfall-proportional charge, and report the arrangement finally chosen where it still falls short.
> Under [ADR 0017](../adr/0017-normalized-line-geometry.md)'s normalized geometry that answer became reachable in a way it had not been before — a paragraph could buy its widow off **past its own measure** and then report `layout.overfull` about the result.
> §3.5.4's own figures buy a short last line off by shortening the line above it, so the paragraph is now arranged twice: once without the minimum, then again with it, and the second arrangement is taken only where it satisfies the minimum and has the same number of lines.
> [one-geometry-and-the-widow](one-geometry-and-the-widow.md) states that replacement and argues it, and [line-break-cost](line-break-cost.md) now compares how far an arrangement runs past the measure before anything else, so not even the second search can trade the measure for the minimum.
> Everything below about *what a character is*, *whether a one-line paragraph can have a widow* and *the charge's shortfall-proportional shape* is unchanged and still in force.
>
> **Question 5 was added later, because the report cited the wrong rule.**
> `layout.widow` carried the address `3.1.9` in the Rust engine, in the conformance suite's expectation and, copied from there, in both reference engines, while the trace cited §3.5.4 for the very decision the diagnostic reports.
> It now cites `3.5.4` in every engine, and the reading below says why and states the diagnostic exactly enough to correct an engine from this page.

## The silence

§3.5.4's body, in full, `spec/derived/rules.tsv`'s own row for this address:

> The intent of widow adjustment of paragraphs is to avoid that the last line of a paragraph contains less than a given number of characters.
> This is also called "widow" processing.

Its grammar is the argument this reading is built from, not a preamble to it.
It states an *intent* ("the intent of...
is to avoid"), not a prohibition — contrast §3.1.7 and §3.1.8's own flat "shall not".
It says *avoid*, not *must not* or *shall not*, the same softer verb the section title itself uses ("adjustment", not "prohibition").
It supplies no count — "a given number" is a parameter the specification hands the caller, which is what a paragraph's widow minimum is.
And it says nothing at all about what an implementation should do when the intent cannot be met for a given paragraph.
Four questions follow directly from what is missing:

1. **What counts as "a character."** The word is unqualified, and the break search does not work in code points; it works in shaped clusters.
2. **Whether a paragraph that occupies a single line can have a widow at all.** The sentence carries no exemption for one, read literally, but its own point — a short *stub* following fuller lines — presupposes an earlier line to be short *relative to*.
3. **The charge's own shape** once a minimum cannot be met on some line no arrangement can rescue: flat (every shortfall costs the same) or proportional (a smaller shortfall costs less than a larger one).
4. **What "cannot be met" itself means for composition to do** — JLReq states no fallback, and [ADR 0010](../adr/0010-prohibition-is-not-a-penalty-value.md) already narrows the space of legal answers considerably.

A fifth question is about this project's report rather than about §3.5.4's text.
JLReq defines no diagnostics, so it cannot say which of its sections a report of a short last line cites, while [ADR 0013](../adr/0013-rules-are-addressed-by-specification-address.md) requires every answer to carry the address of the rule that produced it:

5. **Which rule `layout.widow` cites.**

## The reading

**1. "A character" is a cluster: the number of the paragraph's shaped clusters on the last line.** [ADR 0008](../adr/0008-classification-is-a-function-of-an-occurrence.md) makes classification — and by extension everything else composition counts or compares — a function of an *occurrence*, and the occurrence composition works in is the caller's shaped cluster.
The last line's count is the number of clusters whose ranges fall between the line's two break offsets, so a ligature of two code points is one character and a cluster of an annotation stream is none.

The one wrinkle is stated rather than left for a reader to wonder about: a last cluster that hanging punctuation lets hang past the measure is still a character *on* that line, not excluded from this count.
The hung cluster is always the line's own last cluster, inside the line's range and never past it — a character rendered beyond the visual measure is still one of the characters the line carries, and nothing about hanging removes it from the count.

**2. A one-line paragraph can have a widow; the reading is literal.** §3.5.4's own sentence states no exemption for a paragraph whose only line is its last, and the exempting reading would add a condition the specification does not state — precisely the invention `docs/decisions/README.md` exists to forbid.
The reading costs nothing extra to take.
A one-line paragraph that falls short of its minimum can be rescued only by an arrangement of one line, which is itself, so the second search either finds the same arrangement or finds one of a different number of lines, which is not taken; the paragraph is composed as it would have been, and `layout.widow` reports the shortfall.
The caller who set a minimum such a paragraph cannot reach receives an honest report and the lines it would have had anyway, the same shape ADR 0010 already uses for every other unsatisfiable constraint composition reports rather than silently drops.

**3. The charge is shortfall-proportional, not flat: a fixed amount for each cluster the last line falls short of the minimum.** [line-break-cost](line-break-cost.md) states the amount — 51,840,000,000 for each cluster, what a line that is not the last costs a little over thirty-one ems short under `least-adjustment` and a little over twenty-two under `even-texture` — and states that it is charged in the second of the two searches only, on the last line only, in the part of the cost compared after how far the lines run past the measure.
When no arrangement of the paragraph's natural line count can meet the minimum, every such arrangement would score identically under a flat charge, and the search's choice among them would be handed to whichever other term happens to differ — an accident of the cost, not a fact about which arrangement came closer to what §3.5.4 asks for.
A proportional charge keeps the search preferring the last line that falls short by *less* over one that falls short by *more*, all the way down to the last unsatisfiable case.

**4. Graceful degradation and an honest report, together: the second search steers where a choice exists, and `layout.widow` reports the arrangement finally composed where it still falls short.** This is not a third option invented for this rule, but the pattern [tolerance-exhaustion](tolerance-exhaustion.md) already uses for a different unsatisfiable-constraint case, restated here because the same three candidates were open and the same one survives:

- *Refusal* — declining to produce lines for a paragraph whose minimum cannot be met — is dead on arrival.
  ADR 0010 states plainly that composition never refuses to produce lines because every real adopter must render something, and nothing about §3.5.4's soft "intent" wording licenses an exception for this rule.
- *Relaxation* — lowering the effective minimum until some arrangement satisfies it — reintroduces exactly the schedule-and-step-size problem [tolerance-exhaustion](tolerance-exhaustion.md) already rejected by name for a structurally identical situation: how much to relax by, and how many times to retry, are both magic constants this reading would have to invent with nothing in JLReq to justify either number.
- *A report, with graceful degradation underneath it*, is what remains, and it is ADR 0010's own pattern applied rather than a new one: no break kinsoku forbids is ever taken to chase the minimum, the charge steers the second search toward the arrangement that comes closest whenever there is more than one to choose between, and `layout.widow` reports the arrangement finally composed where it still falls short, so a caller — and a conformance case — has something JLReq-shaped to check.

That final clause is not incidental.
The cost is this project's own objective; JLReq specifies no such thing, and a conformance case may never assert a cost as if it were the specification's own answer.
Charging the shortfall with no report beside it would leave nothing JLReq-shaped to assert for the unsatisfiable case, so the report is the point and not a garnish on the charge.

**5. `layout.widow` cites §3.5.4, and only §3.5.4.** A paragraph with a widow minimum of *k* whose arrangement finally composed — the second one where it was taken, the first otherwise — ends with a line holding fewer than *k* clusters, counted as question 1 counts them, is reported by exactly one diagnostic, and a paragraph without a minimum or whose last line holds at least *k* clusters is reported by none.
On the conformance protocol the diagnostic is this object, with its keys in any order:

```text
{"code": "layout.widow", "severity": "warning", "range": [s, e], "jlreq": "3.5.4"}
```

`[s, e]` is the byte range of the paragraph's last line, the same range that line's own `range` states.
`jlreq` is the string `3.5.4` exactly: the section number alone, with no `§`, no note ordinal and no second address.
Nothing else about the diagnostic changed with this question; an engine that wrote `3.1.9` corrects that one string and nothing more, and fails `3.5.4/widow-is-never-bought-with-an-overrun` on that field alone until it does.

The same reading gives every other diagnostic its one address, and none of them moved: `layout.overfull` cites `3.8.1` and `layout.frame-contradicts-advance` cites `3.1.2`.
`docs/error-codes.md` publishes the address of every diagnostic code, and a diagnostic of the block axis, which no reference engine implements, cites none ([ADR 0034](../adr/0034-the-block-axis-is-a-search-with-no-specification.md)).

## Why

**The answer to question 1 follows from ADR 0008 rather than being asserted.** Nothing in composition counts by code point anywhere else — the shaped cluster is the one granularity the caller's text, the break candidates and every generated table share — so treating "a character" as anything but a cluster would be the one place composition quietly changed its unit of measure.

**The literal answer to question 2 is the one `docs/decisions/README.md` requires, and it is free.** A library that added an unstated exemption "because it seems more in the spirit of widow processing" is exactly the invention that document exists to prevent; here it is also unnecessary, because the minimum never changes what a one-line paragraph is composed as — the honest report costs a caller nothing but information.

**The answer to question 3 is the one under which the charge decides anything where it is needed most.** On a paragraph whose minimum can be met, a flat charge and a proportional one choose alike; on one whose minimum cannot be met at its natural line count, only the proportional charge still prefers the arrangement nearer the minimum, which is the case in which a caller most needs the search to discriminate.

**The answer to question 4 is ADR 0010 applied, not re-derived.** ADR 0010 was written before this reading and settles the shape of every "no legal answer satisfies this constraint" case composition has met since; [tolerance-exhaustion](tolerance-exhaustion.md) is the other one on record.
Refusal contradicts ADR 0010's own text directly.
Relaxation was already rejected, by name, for the identical reason in that sibling reading, and nothing about §3.5.4 makes the widow case different enough to deserve a different verdict.
What remains — steer where a choice exists, report where it does not — is the one ADR 0010 already describes, applied to a rule that had not yet needed it.

**The answer to question 5 is ADR 0013 applied: a report cites the rule whose requirement it reports unmet.** What `layout.widow` reports is that the last line of a paragraph holds fewer characters than the number the caller gave, and §3.5.4 is the one section of JLReq that states anything about that number, in its first sentence: "The intent of widow adjustment of paragraphs is to avoid that the last line of a paragraph contains less than a given number of characters."
The minimum the report compares with is that "given number of characters", §3.5.4's first Note names the same processing in section 4.20 of JIS X 4051, and its second Note is about the same outcome, "a single character in the last line of a paragraph".
§3.1.9, "Positioning of Closing Brackets, Full Stops, Commas and Middle Dots at Line End", states that a closing bracket, a comma or a full stop at the line end has half an em after it, that a middle dot there keeps a quarter em on each side, and that line adjustment may set either solid and nothing in between.
That is spacing at the end of any line, the last or not, and it says nothing about how many characters a line holds; a reader who followed the old address to its section found a rule the paragraph had not broken.
The trace's `widow.pass`, which records the decision the diagnostic reports, already cited §3.5.4, so the two projections of one decision disagreed, and the report the protocol carries was the half that was wrong.

**One code, one address.** A caller or an engine matching on a diagnostic reads its code, and a code that cited one rule here and another there would make the address a property of where the report was raised rather than of what it reports.
§3.5.4 is the whole of what `layout.widow` reports, so no second address stands beside it: not §3.8.1, although the second arrangement is bought by adjusting the lines before the last, and not §3.5, the chapter §3.5.4 belongs to.

## What would change it

A revision of JLReq that states a character-counting rule — for instance, one that explicitly excludes a hung character from the count, or that states widow adjustment does not apply to a paragraph of one line — would settle questions 1 and 2 outright, because both readings here are argued from the specification's silence rather than from a stated rule they would then contradict.

Evidence that real adopters treat an unsatisfiable minimum as a hard failure worth refusing composition over — rather than a soft preference reported alongside whatever the search otherwise produces — would not by itself overturn question 4's reading: ADR 0010's "every real adopter must render something" is a stronger, workspace-wide commitment than one rule's own preference, and changing it would mean revisiting ADR 0010 itself, not this reading alone.

A caller-declared willingness to relax the minimum by a stated amount, rather than an implementation-invented step size, would give question 4's rejected "relaxation" candidate a real parameter to relax by, and would be worth revisiting against this reading at that point; nothing in §3.5.4's own text asks for one today.

Question 5 changes only with the specification's own numbering: a revision that moves widow adjustment of paragraphs to another section moves the address with it, as it moves every citation this project makes (ADR 0013).
A revision that states the same outcome in a second place, for instance a rule about the characters on the last line before a page break, would not add a second address to `layout.widow`, which reports a paragraph's last line and not a page's.

The conformance suite carries questions 1 and 4 through `3.5.4/widow-keeps-two-clusters-on-last-line`, where the second search buys the minimum by shortening the line before the last, and `3.5.4/widow-is-never-bought-with-an-overrun`, where the only arrangement that would meet it runs past the measure, so the first arrangement stands and `layout.widow` reports it.
The second case carries question 5 as well: its expected diagnostic is `{"code": "layout.widow", "jlreq": "3.5.4", "range": [6, 9], "severity": "warning"}`.
Question 2 is not carried yet: no case states a minimum a one-line paragraph cannot reach.
Question 3, the charge's shape, is not carried: no policy question selects a flat charge, so no case can compare the proportional reading against a reachable alternative.
