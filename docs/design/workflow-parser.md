<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Fixed-shape workflow reader assurance

[`Workflow::parse`](../../xtask/src/workflow.rs) reads the repository's workflow indentation and preserves job order, declaration lines, dependencies, conditions, and step inputs.
It is a structural reader for the source gates, rather than a YAML validator.
The required actionlint check validates the actual GitHub Actions workflows separately.

The [fuzz target](../../fuzz/fuzz_targets/workflow.rs) checks that each returned declaration refers to its physical source line and the supported job indentation.
It projects the original source from each declared job into a new `jobs:` section and reparses that projection.
Job names, conditions, dependencies, step count, queried scalar and block values, and source annotations must survive that roundtrip.
This is a source projection roundtrip, rather than a printer for arbitrary YAML.

The [required corpus replay](../../xtask/tests/workflow_corpus.rs) requires the complete named [reviewed corpus](../../fuzz/corpus/workflow/).
Independent expectations cover two-job workflows, dependencies, multiline scripts, annotated actions, checkout credential settings, Unicode, malformed job boundaries, and input without a jobs section.
The corpus distinguishes dropped jobs from a self-consistent but incomplete projection.
A production mutation that retains only the first job fails the independently stated declaration assertion and the dependency witness.
The unmodified production parser must pass again after restoring that mutation.

The workspace test gate replays the corpus.
The ordinary Unix and required Linux fuzz recipes replay it before running the target with sanitizers.
Windows compiles the target and executes the native corpus replay.
Runtime fuzz corpora stay under `target/fuzz-corpus/workflow/`.

The finite replay and bounded fuzz execution do not establish a theorem for arbitrary YAML or every workflow string.
String slicing, iteration, and formatting use the pinned Rust standard library.
Changing the supported grammar or adding recovery requires reassessing the parser's proof obligations, rather than extending an undocumented fallback.
