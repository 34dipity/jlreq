<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# jlreq-conformance

`jlreq-conformance` is the binary-only, language-independent black-box conformance runner for JLReq 2020 line-composition engines.
The runner exchanges NDJSON messages with an external engine.
Use `jlreq.conformance.paragraph/1` for one paragraph and `jlreq.conformance.document/1` for a sequence of measured blocks.
Both protocols use the specification identifier `jlreq-2020-08-11+unicode-17.0.0`.
The runner verifies that recorded page dimensions match the request before invoking the engine.

Install with `cargo install jlreq-conformance`.

```text
jlreq-conformance [OPTIONS] list [SUITE.ndjson]
jlreq-conformance [OPTIONS] validate [SUITE.ndjson|-]
jlreq-conformance [OPTIONS] run ENGINE [SUITE.ndjson]
```

Exit status 0 means conformance or valid input, 1 means an observable mismatch, and 2 means an input, protocol, or engine error, or a fault in the runner itself, whose message begins `runner fault:`.
The runner streams requests and responses concurrently, matches responses by unique `id` in any order, enforces bounded messages/suites/case counts, and kills an engine after a configurable period without communication.
The watchdog covers all pipe I/O through completion.
On failure, the runner cancels its pipe I/O before killing and waiting for its direct child, preserving the primary error and bounded diagnostics.
Run `--help` for `--verbose`, timeout, and size-limit controls.

The built-in suite checks both paragraph and document layouts.
Each record in `suite.ndjson` contains a request and its expected response.
The package includes `protocol.schema.json`, `document.schema.json`, and `jlreq-sample-engine`.
Run the resource suite to check how an engine handles limits.
To run the examples from the package directory, install the tools and put the engine on your search path.

```sh
jlreq-conformance run --verbose jlreq-sample-engine
jlreq-conformance run --verbose jlreq-sample-engine document-limits.ndjson
```

Replace `jlreq-sample-engine` with the path to your engine to check its responses.
To check each paragraph inside a document with one block, use the packaged filter with `jaq`.
The Bash example checks the exit status of `jaq`.
It compares the converted IDs with every paragraph ID in the original order before running the engine.

```bash
documents=$(jaq -c -f single-paragraph-documents.jq suite.ndjson) &&
jaq -se --slurpfile suite suite.ndjson '
  [$suite[] | select(.protocol == "jlreq.conformance.paragraph/1") | "paragraph/" + .id] as $ids
  | length > 0 and map(.id) == $ids
' <<< "$documents" &&
jlreq-conformance run --verbose jlreq-sample-engine - <<< "$documents"
```

The crate provides command-line tools only.

See the [protocol design](https://github.com/34dipity/jlreq/blob/main/docs/design/conformance.md) and [main repository guide](https://github.com/34dipity/jlreq) for the 0.1.0 contract.

See the [project contacts](https://github.com/34dipity/jlreq#contact) for bug reports, feature requests, and private inquiries.
