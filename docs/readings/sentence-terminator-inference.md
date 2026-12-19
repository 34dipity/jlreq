<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: which of §3.1.6's two occurrences an unannotated dividing mark is

- Applies to: [`engine` / `shaping`](../../crates/jlreq/src/engine/shaping.rs) (`classify_role`, `sentence_ends_at`, `sentence_boundaries`)
- Standing: `Unstated`.
  This is a facade-level inference over caller text, not an answer to a matrix coordinate: the conformance protocol carries `role` as a stated input, so no case measures it and the three reference engines are not party to it.
  What is published here is the default a caller gets when they state nothing, and the two ways to state something else.
- JLReq: §3.1.6, §3.1.6 note 1, §3.1.6 note 3; UAX #29 §4 (sentence boundaries)
- Related: [sentence-final-one-em-realization](sentence-final-one-em-realization.md),
  [sentence-medial-dividing-mark](sentence-medial-dividing-mark.md)

## The silence

§3.1.6 states two different rules for the same character class, told apart by one word:

> Basically, add no spacing before dividing punctuation marks (cl-04) **at the end of a
> sentence** and add one em spacing after them.

> Note: There are some cases where dividing punctuation marks (cl-04) are used **in the
> middle of a sentence**, not at the end. In those cases, either add no spacing or a
> quarter em spacing before and after the dividing punctuation mark.

JLReq nowhere says how to tell one from the other.
It is not a property of the character —
`？` is the same code point in both — and it is not a property of the class, because Table 1 has one cl-04 row for both.
It is a property of the *sentence*, and JLReq is a composition specification that takes its input already segmented.

`jlreq-core` does not infer it at all: `ClusterRole::SentenceTerminator` and `ClusterRole::SentenceMedial` are stated by the caller, and the conformance protocol carries them as request fields.
The silence this file fills is one layer up — what the `jlreq` facade should do with a `？` in a caller's UTF-8 when the caller asserted no role.

## The reading

**A dividing punctuation mark ends its sentence unless the sentence's own text still stands between it and the next UAX #29 sentence boundary.** Concretely, for a mark ending at byte `at`, let `b` be the first sentence boundary at or after `at` (or the end of the text).
The mark is `SentenceTerminator` when every character in `at..b` is neither alphanumeric nor itself a dividing punctuation mark, and `SentenceMedial` otherwise.

The marks are Appendix A's own cl-04 keys in both of the widths `spec/derived/folding.tsv` folds together: `!`, `?`, `！`, `？`, `‼`, `⁇`, `⁈`, `⁉`.

Two consequences worth stating as part of the reading rather than leaving to be discovered:

- **A closing bracket after the mark does not make it medial.** UAX #29 puts the boundary after the closing run, so `「本当？」と言った` leaves only `」` between the mark and the boundary and the mark is final — which is the shape §3.1.6's own main body describes when it says a closing bracket may come "right after the dividing punctuation mark".
- **The last mark of a run is the one that ends the sentence.** In `本当！？そうです`, the boundary falls after `？`, and `！` has a dividing mark between itself and that boundary,
  so `！` is medial and `？` is final.
  Without that clause the boundary rule alone would call both final.

**A caller who disagrees says so, and two different disagreements have two different spellings.** `TextRole::SentenceTerminator` and `TextRole::SentenceMedial` assert the answer directly; `TextRole::Plain` suppresses the inference entirely and states ordinary prose, so the boundary is Table 1's and neither §3.1.6 rule fires.

## Why

**The polarity is the part that matters, and JLReq states it.** The main body is the rule and the medial case is a Note that opens with "there are some cases where" — the exception,
in the specification's own framing.
A default that called every mark medial unless it ended the text, which is what this crate did before, inverted that: ordinary Japanese prose —
`本当ですか？そうです。` — got no space where §3.1.6 states one em, and the only way to a correct line was for the author to annotate every sentence.

**UAX #29 is the right oracle, and the facade already carries it.** ADR 0027 makes the facade the layer that owns Unicode segmentation so that a consumer needs no parallel Unicode stack, and `TextLayout` already answers sentence selection with `icu_segmenter::SentenceSegmenter`.
Asking the same segmenter a second question adds no dependency, no table and no second authority.
It is also not a coincidence that UAX #29 agrees with §3.1.7 here: the characters UAX #29 calls `SContinue` — comma, colon, the dashes — are JLReq's cl-07, cl-05 and cl-03, three of the ten classes §3.1.7 prohibits at a line start.
Both documents are saying that those characters cannot begin, and a mark followed by something that cannot begin has not ended anything.

**The "no text in between" test is what makes the boundary usable.** UAX #29's boundary sits after the whole terminating run, so a naive "is there a boundary exactly here" test would call `？` medial in `「本当？」` — the commonest sentence-final shape in Japanese quoted speech.
Reading the span up to the boundary and asking whether it holds any of the sentence's own text answers `」` (no) and `、と思った` (yes) with one rule, and needs no character table of its own: `char::is_alphanumeric` and the cl-04 keys above are the whole of it.

**Some occurrences cannot be inferred at all, and the reading says so rather than pretending otherwise.** `週刊！ニュース` is a medial mark inside a title, and no character-level rule separates it from `本当ですか？そうです` — both are a mark followed by ordinary Japanese text.
This reading gets it wrong, deliberately, in the direction that is right for prose, and `TextRole::SentenceMedial` on that span is the answer.
The same is true of `え？っと`, where UAX #29 breaks after the mark even though a small kana (cl-11) follows and §3.1.7 says a small kana cannot begin a line: JLReq's line-start prohibition and UAX #29's sentence boundary are different questions, and this reading follows the latter rather than hand-merging the two.

## What would change it

A revision of §3.1.6 that named a machine-checkable signal for the medial case — the way it already names the closing bracket for the final one — would replace this inference with a rule read from the specification, and this file would become a record of what was done before there was one.

Evidence that UAX #29's Japanese sentence boundaries disagree with Japanese publishing practice at a *prose* coordinate, rather than at the title-and-interjection coordinates named above, would be the direct evidence for adopting a different oracle.
It would need to be evidence about boundaries, not about §3.1.6: a reading that changed which spacing rule fires without changing where the sentence ends would be a disagreement with [sentence-final-one-em-realization](sentence-final-one-em-realization.md) instead.

If a policy question is ever added for this — a `spacing.sentence_terminator_inference` with `conservative` and `boundary` answers, say — the answer this file publishes becomes one of two selectable readings and a conformance case can carry both.
Nothing in `spec/derived/questions.tsv` reaches it today, which is why the alternative is stated here rather than in a case's `permitted` entries.
