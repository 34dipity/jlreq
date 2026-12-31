<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Breaks between jukugo ruby runs

[Appendix C.2, note 8](../../spec/snapshot/index.html) permits breaks between consecutive base characters in the same jukugo ruby complex or in different complexes.
It keeps a base and its reading together and forbids a break inside the reading for one base.

## The silence

The note leaves the interpretation of an absent group identifier unstated.
Two missing identifiers give no evidence that the corresponding characters belong to one indivisible group.
The same applies when only one identifier is present.

## The reading

The [decision on group identity](../decisions/jukugo-ruby-unset-group.md) requires positive evidence that both sides belong to the same group.
Equal declared identifiers supply that evidence.
Different or missing identifiers leave the boundary open to other break rules.

The Rust [ruby constructor](../../crates/jlreq-core/src/construct.rs) requires runs that partition the base text and its annotation.
Each `RubyRun` gives the two corresponding ranges.
The [paragraph builder](../../crates/jlreq-core/src/paragraph.rs) blocks breaks in the interior of each base range.
A boundary between runs remains eligible unless another rule blocks it.

## Why

Treating two missing identifiers as a shared group would remove a break that the note expressly permits.
The [coverage ledger](../rule-coverage.toml) cites the [paragraph case](../../crates/jlreq-conformance/suite.ndjson) `3.3.1/jukugo-ruby-splits-only-at-run-boundary`.
The case places `日` and its reading `に` on the first line.
The second line carries `本` and both characters of `ほん`.

The Rust test `automatic_candidates_share_nested_and_ruby_run_restrictions` offers every boundary of `abcd`.
With base runs `ab` and `cd`, the paragraph keeps only the internal break between `b` and `c` and the mandatory break at the end.

## What would change it

Revisit the group rule if JLReq conditions a break between adjacent bases on a shared group identifier.
Recheck the behavior for absent and mixed identifiers if an input format makes the identifiers optional.
