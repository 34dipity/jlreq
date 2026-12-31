<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Fuzzing

Each of the nine harnesses covers its own part of the project, so time spent on one harness isn't spent on another.
The comment at the top of each file in [`fuzz_targets/`](fuzz_targets/) states how the harness reads its input and which properties it checks.

`input_validation` builds paragraphs from malformed ranges and advances, and `composition` composes accepted paragraphs and inspects every layout.
Both call `jlreq-core`.
`high_level_layout` lays out arbitrary text and documents through the `jlreq` façade, and `region_flow` divides layouts into regions.
`font_name_table` and `replay_bundle` read files that other people wrote: fonts and bug reports.
`protocol_parser` validates messages of the conformance protocol.
`rust_source` and `workflow` read the source files that the repository gates inspect.

## Run a harness

`just fuzz-check` runs every harness for 30 seconds on Linux or macOS.
`just _fuzz-target composition 600` runs one harness for the given number of seconds.
`just fuzz-layout` runs only `high_level_layout` for 15 minutes.
All three recipes use the nightly toolchain that the `Justfile` names.

The manual **Extended fuzz** workflow runs each harness for 15 minutes in a separate job.
A failed job keeps its input as an artifact for 30 days.

## Keep an input

Keep the inputs for every harness in [`seeds/`](seeds/), under the name of the harness.
The recipes copy them to `target/fuzz-corpus/` before a run, so a run never changes the source tree.

`just fuzz-replay <harness> <input>` prints an input as the harness decodes it and then runs it.
The [geometry test](../crates/jlreq/tests/geometry.rs) reproduces the [layout from issue #45](https://github.com/34dipity/jlreq/issues/45).
Replay the original input from the repository root.

```sh
just fuzz-replay high_level_layout fuzz/seeds/high_level_layout/scheduled_geometry_capture
```

`just fuzz-tmin <harness> <input>` shrinks an input that makes the harness fail.
Commit the shrunk input beside the reviewed ones, together with a named test of the behavior that it exposed.
