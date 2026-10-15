<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0040: cancellable engine pipes

- Status: proposed
- Date: 2026-10-13

## Context

The conformance runner's no-progress watchdog must cover the complete engine transport lifecycle.
Killing its direct child does not close pipe handles held by another process.
Joining blocking I/O workers after a failure can therefore wait beyond the watchdog timeout.
The same problem affects successful responses followed by a retained diagnostic pipe.

Tokio 1.53.2 uses nonblocking process pipes on Unix, but its Windows child pipes use blocking workers internally.
Dropping an asynchronous wrapper around blocking I/O does not establish cancellation.
The workspace forbids unsafe implementation code.

## Decision

Use a current-thread Tokio runtime at the runner's synchronous boundary.
Poll the request writer, response reader, diagnostic reader, child status, and watchdog as scoped futures.
Yield after bounded I/O work so a continuously ready stream cannot consume another stream's polling budget.
Require every stream to finish before reporting successful completion.
On failure, cancel the scoped I/O before killing and explicitly waiting for the direct child.
Keep the primary error and the bounded diagnostic bytes collected before cancellation.
Do not detach blocked workers or rely on runtime shutdown to cancel blocking operations.

Use Tokio's nonblocking child pipes on Unix.
Use overlapped named-pipe server endpoints on Windows and pass ordinary file endpoints to the child through `Stdio`.
Disconnect the Windows server endpoints during cancellation so outstanding writes do not depend on a client's lifetime.
Create one local instance of each pipe and reject remote clients.
Platform-specific setup stays in [the pipe adapter](../../crates/jlreq-conformance/src/runner/process/pipes.rs).

Synchronous and asynchronous NDJSON readers share the production byte-limit decision.
An overflowing byte count is a limit error.
Native Kani harnesses establish the pure bounds and termination decisions.
Real process fault tests exercise cancellation, framing, diagnostics, and child cleanup under the host's operating-system semantics.

## Alternatives

Detaching standard-library I/O workers permits the CLI process to exit but leaves a reusable runner with blocked workers and open resources.
Putting those workers in a blocking task pool preserves the same cancellation problem.
Process groups or job objects can stop descendants but cannot close an unrelated process's copy of a pipe handle.
A full temporal model would still need an explicit refinement to the platform I/O adapter.

## Consequences

The binary-only runner gains a pinned runtime dependency; neither layout library gains an I/O dependency.
This extends the conformance dependency row from [ADR 0015](0015-the-crate-graph-and-the-inline-line-seam.md) without changing the direction of the crate graph.
The Windows adapter requires native Windows regression checks as well as cross-compilation.
The operating system, Tokio, and Mio remain trusted for readiness, cancellation, process termination, and handle reclamation.
These contracts bound waiting caused by retained pipes; they do not promise a hard upper bound for operating-system scheduling or process reaping.
