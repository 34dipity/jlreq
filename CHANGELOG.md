# Changelog

The changelog follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Version 0.1.0 introduces two Rust libraries and a command-line tool.
Use the [source checkout](docs/guide.md#work-from-source) until publication.

### Added

`jlreq` lays out Japanese and mixed-script UTF-8 text using fonts you provide.
It returns glyphs in visual order, physical coordinates, source ranges, and the font resources for drawing.
Use Rust 1.88 or later and enable `system-fonts` for optional font discovery.

`DocumentBuilder` lets you add ruby, emphasis marks, and tab stops to horizontal or vertical text.
Use `PageFormat` for page composition or `TextLayout::flow` to divide continuous text into regions.
Editors can query caret positions and selection rectangles.

`jlreq-core` accepts shaped clusters, integer advances, and break opportunities.
It applies Japanese line breaking and spacing rules without external dependencies.
The library supports `no_std` with `alloc` on Rust 1.85 or later.

`jlreq-conformance` checks layout engines through two NDJSON protocols.
Use `jlreq.conformance.paragraph/1` for a paragraph and `jlreq.conformance.document/1` for a document.
The [runner](crates/jlreq-conformance/README.md) requires Rust 1.85 or later and includes a sample engine.

Use `DocumentTrace` to inspect font selection and line breaks.
Save the input with `jlreq::replay::write` and supply the original fonts to reproduce the layout.
The [error reference](docs/error-codes.md) explains failures and diagnostics.

- The line-break search no longer skips the arrangement of least cost where a line's head is narrower than the characters on it.
  After weighing a start for a line end, the search stops weighing earlier starts once a floor on their width runs further past the measure than the best arrangement found so far, and that floor was the sum of the own advances of the line's clusters but the last, which left out two heads that set a line narrower than that.
  Under `spacing.line_head_opening_bracket = pattern-3`, a first-line indent below half the em of an opening bracket at the paragraph's head puts the first line's head indent below zero; and under Table 3, a line that starts with a Western word space leaves the half em before an opening bracket, or the quarter em before a middle dot, for reduction to take although the line never set it.
  The paragraph `「亜以宇` under `pattern-3` with no first-line indent, `「` on the proportional frame at 100 and the rest at 100, 1,100 and 100 on a measure of 1,000, fits on one line 900 wide and was set as `「亜以` | `宇`, 200 and 900 short.
  [line-break-cost](docs/decisions/line-break-cost.md) now states the floor a search may prune on: each start's own-advance floor less its allowance, the amount the pulled first line and the line-head word space take below it, with why nothing skipped on it could have been kept.
  The search prunes on that floor and `Fact::SearchBoundStop::minimum_width` reports it; the OCaml and Racket engines weigh every contender and already answered as the full search does.
  A test-only switch runs the search without pruning, and a unit test holds the pruned search to it candidate by candidate over that paragraph and six thousand generated ones mixing narrow and enlarged brackets, line-head word spaces, middle dots, every profile, bracket pattern and reduction table, hanging and both preferences; the generated paragraphs alone fail it at either head without its allowance.
  `3.8.1/line-break-cost/pruning-keeps-a-first-line-narrower-than-its-clusters` pins the paragraph above, in milestone M1 of both reference engines, 126 becoming 127, and no existing case's expected answer moved.
  Behavior lock, conformance half: the new case is one new item, and no existing item moved; facade half: no item moved, so no locked request, trace or work count prunes differently.
  The eleven-kind census of the time, run again, records zero differences among the three engines over every one of its requests, as before.
- The conformance runner no longer blames an engine for a panic of its own.
  Its no-progress watchdog judges an engine by one activity mark, which the runner moves after every request it writes and every response it reads, and a runner thread that panicked while holding that mark poisoned the lock around it.
  From then on the writer and the reader silently stopped moving the mark, and the watchdog read a mark it could not lock as a whole timeout old, so `run` stopped at once with `engine made no stdin/stdout progress for N second(s)` about an engine that may well have been answering.
  Every reader and every writer of the mark now stops the run on a poisoned lock with a typed failure of its own, and `run` exits with status 2 and `runner fault: a runner thread panicked while holding the watchdog's activity mark, so the engine's progress can no longer be judged`.
  The exit status is the one it was and only the message is new; `docs/design/conformance.md` and the runner's README now count a fault in the runner itself among the causes of status 2.
  A unit test poisons the mark and holds the writer's, the reader's and the watchdog's reading of it to that failure.
  No behavior-lock item and no suite expectation changed, because the protocol carries neither the watchdog nor the runner's own messages.
- A proportion stated for a ruby size or a glyph scale is held as its nearest 720th of the em, as `RubyScale::try_new` always said, and a tie takes the larger.
  `RubyScale::try_new` and `GlyphScale::try_new` truncated the `f32` product of the proportion and 720 instead, so every proportion whose product ended in a half or more was held one 720th small.
  A third written as `0.3333333` was 239 units of 1/720 em rather than the 240 of `RubyScale::THIRD`, and `0.99999994`, the largest `f32` below one, narrowed by a 720th a character `GlyphScale::NONE` leaves alone.
  The rule is now `max(1, floor(720 × v + 1/2))` on the exact value `v` of the `f32`, published as the reading [em-fraction-rounding](docs/decisions/em-fraction-rounding.md), which argues it and the tie from §3.3.3.
  It is taken on the exact value and not on the rounded `f32` product, which lands on a half the exact value lies below at 404 of the `f32` values from above zero to one: `0.5534722` is 398.4999990 units and is held as 398, where rounding its `f32` product would give 399.
  The ties are the sixteen odd thirty-seconds, and 1/32 is now 23 units rather than 22.
  A Kani harness in `crates/jlreq/src/units/kani_laws.rs` proves the rule for every `f32` above zero and at most one, and that a tie and a corrected product are among the inputs it is proved for.
  The conformance protocol carries no stated proportion, so no suite case, milestone or reference engine changes, and the behavior lock was re-blessed with `JLREQ_BLESS=1` without either lock file changing: no locked item states a proportion whose 720th moved, since its one ruby scale is the constant `RubyScale::THIRD` and the replay bundles state their scales in 1/720 em units already.
- A positive length that rounds to no subpixel is refused where it is passed.
  `LayoutOptions::try_new`, and every other constructor or setter taking a length that must be positive — the line extent, the font size of a document or of a span, a tab stop, a region's extent — refused zero and below and accepted every value above zero, including the ones below half a 26.6 subpixel, `1/128` of a unit, from the smallest subnormal `f32` up to `0.0078124995`.
  Such a length was held as `0`, read back as `0.0` from the getter, and failed only at layout time, as the core's `input.invalid-size` or as a line extent error, far from the option that caused it.
  It is now `LayoutError::InvalidOption` naming that option, with the message the same check already gave for zero; `1/128` itself rounds up to one subpixel and is accepted, and nothing the behavior lock holds changed.
  Kani found it, and `just kani`, a required CI job from now on, keeps it found: a harness in `crates/jlreq/src/units/kani_laws.rs` proves for every `f32` that an accepted positive length is at least one subpixel and that exactly the values from `1/128` to the 26.6 ceiling are accepted, and `xtask kani` holds Kani's report to every assertion and cover the harness states.
- A system font match whose synthetic skew no renderer can draw is refused where it is registered.
  `FontLibrary::register_system_family` (the `system-fonts` feature) quantized the skew angle fontique asks the renderer to apply to 26.6 degrees with no check, and fontique reports that angle through an `i8`, so anything from −128 to 127 degrees could reach `FontSynthesis::skew` — a right angle, whose shear has no value, or an angle past one, which a renderer draws as a different slant (`100` as `-80`) — and only fontique's choice of `i8` kept out a non-finite angle, or one of `2^26` or more, which the conversion would have held as an unrelated value.
  The angle held, the nearest 1/64 degree, must now be strictly inside a right angle either way: a reported angle is accepted exactly when its magnitude is below `90 - 1/128`, the largest held angle is `89.984375` degrees, and one below half a sixty-fourth is held as no skew.
  Any other skew refuses the match with `LayoutError::InvalidOption` naming the new `OptionKind::SyntheticSkew`, under the existing `layout.invalid-option` code — the refusal a variation value from the same match already gets — rather than clamping it or dropping it and registering a face drawn other than the match described.
  fontique 0.11 asks for `14` degrees for every italic or oblique it synthesizes for this library's requests, which is held as before, so no match this library could register before is refused now.
  [docs/decisions/synthetic-skew.md](docs/decisions/synthetic-skew.md) publishes the reading: JLReq composes on the character frame (§2.1.2) and never asks for a slanted face, so a skew changes no advance, space or break, and the domain is where the renderer's shear exists.
  The conformance protocol carries no font and the behavior lock leaves out the host-dependent `system_fonts` example, so no suite expectation and no lock item changed, and no reference engine has anything to correct.
  `kani_laws::a_held_skew_is_strictly_inside_a_right_angle` proves for every `f32` that exactly those angles are accepted and that each is held strictly inside a right angle, which also closes the one caller of the 26.6 conversion no check guarded.
- An eleventh census kind, `policy`, and the two defects it found on its first run.
  The other ten compose under `jlreq-2020`, so nothing they ask reaches an answer no profile selects — which is exactly where the two Racket defects found by hand this cycle lived.
  `policy` asks every ordered class pair under every permitted answer the profile does not already give, set, broken and justified: 49,197 requests, and the whole cross product rather than a sample, because a question that changes nothing anywhere is as cheap to ask at five hundred coordinates as at one and a question that changes something at exactly one coordinate is the case a sample misses.

  It found that the Racket engine returned a different optimum from the other two whenever
  two arrangements cost the same. Two of the three relax a backward search over nodes and
  state the tie rule as "the earliest start that reaches a break at equal cost wins"; the
  third searched forward over suffixes and took the earliest *first* break, which is a
  different rule. Under `spacing.line_head_opening_bracket = pattern-2` a closing bracket
  followed by an opening one on a measure of one em is an exact tie, and it split a
  paragraph that fits on one line. Its search is now the same shape as the other two, and
  `docs/decisions/adjustment-preference.md` states the rule for all three: the arrangement
  whose last line begins earliest, which is the one with fewer lines.

  The census, eleven kinds at the time, found zero differences among
  the three implementations.
- The Racket engine never read `adjustment.preference`, so it answered every paragraph as `least-adjustment` while the other two honored `even-texture`.
  Nothing could see it: no conformance case named the question and no census kind selects anything but `jlreq-2020`.
  It now reads it, and seven new cases name the three questions that had none.

  Those three had been recorded in `docs/decisions/policy-answers-without-a-case.md` as "a
  behavior and no input found" after a generated sweep turned up nothing. The sweep was
  wrong three different ways, and the page now records each: two of the questions were asked
  at coordinates their answers never reach (a grouped numeral is cl-24 only on the half-em
  frame with the role stated), the Japanese/Latin ceiling needs a **second** expansion site
  on the line before `half-em` and `third-em` can differ at all — §3.8.4 step (d)'s own
  "a，b，cに加え" hands the remainder straight back to the boundary step (b) just capped —
  and `adjustment.preference` cannot be swept for, because doubling every non-last square
  scales two arrangements equally and the two answers only order them differently across a
  charge the doubling does not scale. The decision trace is what turned the second one from
  a sweep into a derivation.

  The suite now names twenty-two of the twenty-three inventoried policy questions.
  The one that remained, `kinsoku.relaxation_mechanism`, had an input its two answers set differently and no case; the iteration-mark cases at the head of this section now name it, and [policy-answers-without-a-case](docs/decisions/policy-answers-without-a-case.md) records how.
  The enum that selected no behavior was given one later in this cycle, under `adjustment.expansion_order` above.
- §3.1.6's one em after a sentence-final dividing punctuation mark is one em however it was written.
  The section's own first Note says implementations use a full-width ideographic space (cl-14) *for* that em; the composer charged its own em beside such a character and set **two**, at a coordinate the specification states one for.
  The character is now read as the em it is, and §3.1.6's own line-end rule — "do not carry over the one em space usually appended after the dividing punctuation marks to the line head of the next line;
  the line in this case should be set tentsuki" — is now a statement about that character too, so a wrap after the mark no longer indents the next line by an em.
  The reading is published as `docs/decisions/sentence-final-one-em-realization.md`, all three engines were moved by it, and `3.1.6/sentence-terminator-one-em-is-the-authors-ideographic-space` and `3.1.6/sentence-terminator-one-em-is-not-carried-to-the-next-line-head` measure both halves.
- The Racket engine had answered seven coordinates of §3.1.6 differently from the other two since the day it was written, and nothing could see it: the census stated no cluster role,
  so not one of its requests ever put a sentence-final mark against a class.
  It withheld §3.1.6's one em wherever Table 1's cell already carried a term, which the specification's own exception disproves — JLReq withdraws the em before a closing bracket (cl-02), whose cell is blank, so a rule that only spoke at blank cells would fire at exactly the coordinate the section names as the place not to.
  The `spacing` census now states both of §3.1.6's roles on every ordered class pair and the `break` census states the sentence-final one at all four kinsoku levels; and three engines answer every census request identically.
- A line no longer gives back a space it never set.
  JLReq does not set a Western word space at the line head, and the composer already returned zero for its advance, but the reduction ladder went on offering that same space's full width as room to give back.
  A line short of its measure took the width twice: the cursor stepped behind the line's own origin, the cluster after the space was placed **before** it, and the line then reported exactly the measure — so `layout.overfull` stayed silent about a line whose text ran past it.
  The expansion side had refused to expand a line-head space since it was written; the reduction side now says the same — in the ladder, in the search index, and in both independent reference engines, which had the same gap.
  The Racket engine had it in writing, restoring the space's original width before asking what could be reduced; the three-engine census is what found it, after the other two were corrected.
- `input.furiwake-empty-subline` could not be produced by any input.
  The split-count guard ran first, and a split is a break that has already been held to a cluster boundary, so "exactly one split between adjacent sublines" implied "every subline holds a character" and the second guard was dead.
  Asked in the other order both are reachable and the caller gets the better sentence first: three columns over two characters is the mistake, and a split count that does not match is its consequence.
  Found by the new reachability witness.
- Three trace events cited the wrong rule.
  A warichu and a furiwake both cited §3.3.2,
  "Choice of Base Characters to be Annotated by Ruby", and a tate-chu-yoko cited §3.2.4, the method for full-width Latin letters; the correct sections — §3.4.1, §3.7.2 and §3.2.5 —
  were what the conformance suite had been citing the whole time.
  `xtask vocabulary` held every trace address to one the specification numbers, which catches an address that resolves to nothing and not one that resolves to the wrong rule.
  `crates/jlreq-core/tests/trace_addresses.rs` is the check that does: an event naming a construct must cite a section whose own heading in `spec/derived/rules.tsv` names that construct.
- A caller's declared frame now reaches the geometry and not only the classification.
  §3.1.2 makes commas (cl-07), full stops (cl-06), opening brackets (cl-01), closing brackets (cl-02) and middle dots (cl-05) half-width and states the amount added beside each to make them "appear as if they were intrinsically full-width", so a font reporting one em has that amount **inside** the advance.
  The composer added a second one: a systematic half em at the five commonest punctuation classes in Japanese, on every input declaring the ideographic frame.
  Composition now works in the geometry §3.1.2 states —
  the amount is subtracted, split across the sides that section puts it on, and reported through `Line::trims` — so the same text declared on either frame reaches identical placements, identical trailing and identical extent.
  A frame that contradicts its own advance is now reported as `layout.frame-contradicts-advance` instead of being silently absorbed; a caller's measurement is still never rewritten to fit a declaration.
  Three consequences moved with it, each found by the three-engine census: a ruby overhang is bounded by the character it hangs over rather than by the caller's advance, which is §3.3.8's own "must not go beyond the … itself" and had no implementation in two of the three engines; §3.5.4's widow is now bought by shortening the line before it, in a second arrangement taken only where it satisfies the minimum with the same number of lines, so a paragraph no longer buys a widow off past its own measure; and a structure's members are normalized like the ordinary text they are.
  The reading is published as `docs/decisions/one-geometry-and-the-widow.md`, and all three implementations agree at every census request afterwards.
- The mutation ledger's own first paragraph is now a gate.
  `[baseline]` and `[[release_result]]` were read by nothing, so "release gates require both counts to be zero" was a sentence rather than a check, and the facade had no release result at all —
  its two equivalent-mutant exclusions sat without an audit behind them.
  Three statements are held now: every package `just mutants` runs over carries a result, every result reports no missed and no timed-out mutant, and each result's `equivalent_excluded` is the number this ledger proves for that package, which ties an audit to the exclusions it ran with.
- The facade's audit, run to satisfy it, found a real gap: `Report::is_sound -> bool with true` survived the whole suite.
  Fifteen assertions read `is_sound()` and every one read it in the true direction, so all fifteen would have passed vacuously against a broken one.
  `an_unsound_layout_says_so_in_both_directions` is the witness.
- A rendered decision trace can be read back.
  `jlreq.trace/1` was a write-only format, so a golden that moved reported itself as two differing blobs and left a reader to diff a wall of text by eye — where a reordered adjustment ladder and one different surcharge look alike.
  Both golden suites now say which families moved, how many events each gained or lost, and the first line of each that changed, before printing anything.
- `SpanStyle::with_scale` narrows or flattens a span's characters against the size they are declared at — the two shapes the trade calls 長体 and 平体.
  JLReq names neither, and `GlyphScale` states that in its own documentation: this is the two-number channel ADR 0033 built for ruby, offered on an ordinary span.
  ADR 0027 excluded it until that contract change was designed on its own terms, and it now is; nothing downstream needed a new rule,
  because the advance narrows with the em and Appendix B's amounts are already taken "with respect to the corresponding character size".
- `DocumentBuilder::ruby` with `RubyOptions::with_scale` sets one reading at a size of its own.
  `LayoutOptions::ruby_scale` answers once per document, and §3.3.3 names two sizes — the half em it calls the principle, and 三分ルビ — so a document that mixed them could not say so.
  A run that declares no size is still the policy's, which is ADR 0019's third precedence rule; ADR 0033 recorded this as the next thing to do.
- `spacing.inseparable_kind` is a twenty-third published policy question, with `InseparableKind` as its typed enum.
  §E.2 note 4 opens a quarter em "between two consecutive inseparable characters (cl-08) which are of different kinds" and never defines 種類 over a six-member set whose members are visibly not alike; the two answers part at exactly six ordered pairs, and `docs/conformance-deferrals.toml` recorded that those cells could not be published until a policy-selectable home existed.
  It is asked where the partition is computed rather than at each of the two sites that turn on the word, so that §E.2 note 4's expansion and §C.3's very-loose relaxation read 種類 the same way.
- §E.1's own Table 5 exception is implemented.
  "A quarter em space by default, which is expandable … to a maximum of a half em space.
  **However if Table 5 … is adopted as the method of inter-character spacing reduction for line adjustment, this quarter em space shall not be expanded.**" No engine implemented it, and `docs/decisions/expansion-ladder-scope.md` had proposed adding a row to the policy inventory; a `shall not` is behavior rather than a policy, so it is a cap on the expansion ceiling instead.
  The cap is applied to the *resolved* ceiling, because §3.8.4 step (b)'s Japanese/Latin choice replaces the table's own ceiling rather than narrowing it — a cap on the table value alone is silently ignored at exactly the nine coordinates step (b) names.
  It also settled a question the three engines had never had to agree about: §E.1's fourth step does not level its residue over a boundary whose own ceiling is already reached.
- §3.1.4's two halves are recorded as a defect.
  The English includes the mid-line half em after a full stop and then excepts every full-stop amount, naming one space on both sides of one `except`; the Japanese scopes it by position instead — excluding the mid-line amount, including the line-end one — and is what the captured reduction tables agree with.
  `docs/conformance-deferrals.toml` had named this as work for a later round.
- The Racket reference engine read `spacing.line_end_full_stop_comma = jis` as solid after a full stop as well as after a comma.
  §B.2 note 6 states the alternative in so many words — JIS X 4051 keeps a half em after the full stop (cl-06) and sets only the comma (cl-07) solid — so the answer is a different rule for each class rather than one rule over both.
  The census never reached it because every census kind that existed then composed under `jlreq-2020`; the first conformance case to use another preset found it, and the `policy` census added later in this cycle is the one that asks other answers at scale.
- A warichu or furiwake in a bidi-reordered line no longer lays its lanes end to end and runs past the measure.
  The facade walks a line's cells in visual order with a cumulative cursor and a lane restarts *behind* its predecessor, which the cursor can only take while the two cells are still adjacent in the walk — and reordering cell by cell is free to separate them.
  The reordering now runs over **units**: a run of consecutive cells belonging to one construct is one object on the line, takes one bidi level, and has its own cells expanded in logical order inside it, which is what an atomic inline object means in the bidi algorithm.
  A line holding no construct is one unit per cell and reorders exactly as before.
  `docs/adr/0031` had concluded from two failed attempts that this needed the cursor model replaced by absolute placement; it did not, and the facade fuzz target's exemption for the shape is gone.
- A line's annotation is drawn inside the room that line reserved for it.
  The room used to be reserved after the line's text while the annotation was drawn before the line's origin,
  which is self-consistent only while consecutive lines carry equal annotation extent — the arrangement every fixture and every conformance case happened to be in.
  A bare line followed by an annotated one had the second line's ruby, emphasis dots, reference mark or superscript **drawn over the first line's characters**, with no workaround available to a caller, and the first line's own annotation fell outside `TextLayout::bounds`.
  The reading is published as `docs/decisions/annotation-inside-the-line-box.md`, all three implementations were moved by it separately, and the three-engine census agrees at every request afterwards.
  `jlreq_core::verify` gains `attachment-escapes-its-line`,
  which states it for every layout rather than for the combinations a sweep reaches.
- The construct §3.7.2 calls *furiwake* (振分け) is spelled `furiwake` everywhere.
  It had been spelled `furawake` — a romanization JLReq uses nowhere — in the public API, in five documented error codes, in the published protocol schema, in two conformance case identifiers, in a golden's file name, and in both independent reference engines, while `spec/derived/anchors.tsv` and `spec/derived/rules.tsv`, generated from the same vendored snapshot, carried `furiwake_processing` and `FURIWAKE_PROCESSING` throughout.
  The renamed public items are `DocumentBuilder::furiwake`, `InlineConstruct::Furiwake`,
  `jlreq_core::Construct::furiwake`, the `"furiwake"` kind and `furiwake.block` trace event;
  the renamed codes are `document.invalid-furiwake-columns`, `input.invalid-furiwake-columns`,
  `input.invalid-furiwake-line-gap`, `input.furiwake-split-count` and `input.furiwake-empty-subline`.
- Three surfaces that publish a construct's name published three different vocabularies.
  `jlreq_core::Construct::kind` returned `"emphasis"` where the protocol schema said `"emphasis-dots"`, and `xtask`'s retired corpus reader carried a fourth scheme entirely (`tate_chu_yoko`, `reference_marks`, `formulae`, `ornaments`).
  One construct now has one name in all of them, and `xtask vocabulary` holds them equal.
- Japanese orthography follows the specification's own: 添え字 rather than 添字, and the typed-document example sets 振分け and 字取り rather than the two-character forms.

### Security

- Malformed fonts and arbitrary text are explicit threat-model inputs.
  Finite-range checks precede deterministic 26.6 quantization, and bounded work returns no partial result.
- The conformance runner bounds messages, suites, case counts, stderr retention, inactivity,
  and child-process cleanup.

[Unreleased]: https://github.com/P4suta/jlreq/compare/v0.1.0...HEAD
