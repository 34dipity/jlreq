# Contributing

## Setup

```sh
mise install            # toolchain and gate tooling
mise run hooks          # install the git hooks
mise exec -- just       # list the available commands
```

`mise install` covers everything ordinary Rust development needs.
Working on an independent reference engine under [`engines/`](engines/) additionally needs that engine's own toolchain: GHC for `engines/haskell/`, OCaml and `dune` for `engines/ocaml/`, and Racket and `raco` for `engines/racket/`.
`mise.toml` deliberately does not manage those toolchains ([ADR 0024](docs/adr/0024-independent-reference-engines.md)).
The pinned version of each is recorded in `.github/workflows/ci.yml`, which is the single source of truth for it; without the toolchain installed, `just conform-engines` (part of `just ci`) prints a `SKIPPED` line for that engine and stays green rather than failing.

Each engine is described by its own `engine.toml`: the command its toolchain is found by, the recipes that build, test, gate and census it, the executable the conformance runner is handed, the transcriptions it reads and cross-checks, and the CI job that runs its gate.
`just conform-engines`, `just census-engine <engine> <kind>` and `just census-all` read those manifests rather than naming the engines, and `just census <kind>` and `just census-racket <kind>` are `census-engine` for one engine each, under the names the documents quote.
`just engines` writes [docs/generated/engines.md](docs/generated/engines.md), each engine's milestones, gate and transcriptions, from the manifests, the milestone files and `spec/`; `just engines-check`, inside `just design`, fails when that file is stale, and `just repository` holds each manifest to the recipes, the CI job and the build files it names.

## The loop

```sh
mise exec -- just check  # fast deterministic gates
mise exec -- just verify # every soundness invariant, over every layout the workspace builds
mise exec -- just ci     # everything CI runs, locally
```

Gates are run as `mise exec -- just <recipe>`, never as a bare `just`.
`mise.toml` pins the version of every gate tool, and `mise exec` is what puts those pinned versions in front of whatever else the shell can see.
Measured on a developer machine: a bare `just` found no `zizmor` at all and reached a stray `typos` binary ahead of the pinned one.
Either way the answer is not the answer CI gets, which makes it worthless in both directions.

The compiler is pinned the same way, to one release rather than `stable`, and the release is named in three places.
`rust-toolchain.toml` names it for rustup; `mise.toml` names it again, because `mise exec` exports `RUSTUP_TOOLCHAIN` for its own `rust` entry and rustup ranks that variable above the file; and every stable job in `.github/workflows/` installs it through its `toolchain:` input.
A toolchain bump is therefore a commit of its own that changes all three together, so that the behavior lock below never has to tell a new compiler's answer from a new line of code.

`just verify` is inside `just ci` and is broken out because it answers one question on its own: is every layout this workspace can build *sound* — no cluster outside its line, no annotation outside the room its line reserved, no trim off a character the line does not carry, coverage that partitions the source.
It runs the published conformance suite in process, which is the only place a `Layout` from the suite exists; see [docs/design/invariants.md](docs/design/invariants.md).

`mise exec -- just ci` is also what the pre-push hook runs, on the commit being pushed rather than on the working tree.
If it passes there it passes in CI; if it fails, fix the cause rather than narrowing the gate.

The hook is [`scripts/pre-push-check.sh`](scripts/pre-push-check.sh), and it holds four things.

- It checks exactly what the push sends.
  Every commit the push sends has to be the checked-out one, and every update has to be a fast-forward from a remote commit this clone already has.
  Anything else is refused before anything runs, and so is a ref list that is empty, incomplete, or only deletes: a gate with nothing to check has not passed.
  Deleting a remote branch therefore takes `git push --no-verify`, which is a decision rather than a default.
- It checks it in a tree nothing else reaches.
  The commit is rendered into a detached worktree at `$TMPDIR/jlreq-pre-push-<hash>/tree`, outside this checkout, so an uncommitted edit, an untracked file or an ignored one here never becomes an input to the answer.
  None of git's variables that name a repository reach the gate either: git exports `GIT_DIR` to a hook run from a linked worktree, and a `git checkout` that inherited it would move the worktree being pushed from instead of the rendered one.
  Each checkout reuses a clean tree with `git checkout --detach`.
  This preserves the path and unchanged file modification times that Cargo fingerprints.
  The hook refuses a dirty tree without moving or removing files.
  This preserves evidence from a failed or interrupted run.
  Inspect and preserve those changes before reusing the tree.
  For the same reason the ignored build output in it, such as the Racket engine's `compiled/` directories, is kept from one push to the next.
  Its `target` is a link to this checkout's `target/pre-push`, which keeps the gate's build apart from the one you work in and within reach of `cargo clean`.
  `CARGO_TARGET_DIR` and `CARGO_BUILD_TARGET_DIR` are cleared before the run, because either one would send the build past that link into a directory other trees build in, where Cargo can take a build of another tree for a fresh build of this commit.
  `git worktree list` includes the tree.
  The next push recreates a clean tree that you remove.
- It keeps time.
  A push runs the complete `just ci` once, including compilation, with its output visible and its failures preserved.
  It warns when that execution takes longer than `JLREQ_PUSH_EXPECTED_SECONDS` (default 3600) and stops it, with every process it started, once it reaches `JLREQ_PUSH_BUDGET_SECONDS` (default 7200).
  These defaults are planning limits, not measurements of a successful end-to-end run.
  The selected Miri suites include several-minute groups, and native Kani proofs depend on solver workload, so the budget reserves time for the complete required checks.
  Build artifacts remain reusable, while the proofs and interpreted tests execute against the current source on every push.
  Revise either limit in a commit that records end-to-end timing and explains the new budget.
- It leaves the tree as it found it.
  After the run the rendered tree must still be at the pushed commit, with `git status --porcelain` empty, because a gate that writes into the tree it is judging has changed the question.

The pre-commit hook only rewrites what it can fix — `cargo fmt`, `taplo fmt` and `typos --write-changes`, each staged back — so a commit never waits on a gate.
Clippy, `just purity` and `just reuse` run once, at the push, inside `just ci`.

CI runs the same recipes, and two test files of `xtask` hold the two to each other.
[`xtask/tests/tasks.rs`](xtask/tests/tasks.rs) requires every required job to run a recipe and nothing but an installer besides, and every recipe `just ci`, `just check` or `just design` names to be run by a required job, or stood in for by one that is, with the reason written beside it.
[`xtask/tests/workflows.rs`](xtask/tests/workflows.rs) requires every action to be pinned to a full commit, every stable Rust toolchain and tool a workflow installs to be the release `rust-toolchain.toml` or `mise.toml` pins, each engine's toolchain to be one version in every workflow, and `ci-required` to pass a skipped job only when that job's own `if:` skipped it.
A new CI job therefore starts as a recipe, and a new tool as a pin.
The repository gate requires the `shellcheck` recipe to name every repository `.sh` file exactly once in path order, including a new nonignored script before it is committed.

`just fuzz-check` compiles the nine separate nightly harnesses on Windows and runs each for 30 seconds with libFuzzer and sanitizers on Unix.
They isolate input validation, composition/arithmetic, protocol parsing, whole-facade layout, the handwritten `name` table readers, replay-bundle parsing, block-axis flow, the Rust source reader, and the fixed-shape workflow reader used by repository gates.
Replay-bundle parsing reads a file someone else wrote, so a panic there can deny a maintainer access to a bug report.
The block-axis flow is the one layout mechanism here that no second engine checks ([ADR 0034](docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md)).
Most curated inputs live under `fuzz/seeds/`; reviewed Rust source and workflow corpora live under `fuzz/corpus/` and are replayed by the workspace test gate.
Runtime corpora live under `target/fuzz-corpus/` and never dirty the source tree.

Four recipes take a corpus further than a timed run: `just fuzz-cmin <target>` shrinks it to the smallest set reaching the same coverage, `just fuzz-coverage <target>` reports what it actually reaches as an HTML profile, `just fuzz-replay <target> <input>` prints a recorded input as the target decoded it and then runs it, and `just fuzz-tmin <target> <input>` shrinks a crashing input to the smallest one that still crashes.

There is no `proptest`, and the properties it would have carried are stated anyway.
Five were wanted: that lines partition the source, that `compose` and `compose_traced` answer identically, that `jlreq::layout` and a reused `LayoutEngine` answer identically, that a resource refusal leaves no partial state and the engine still answers as a fresh one would,
and ADR 0017's own — that the same text declared on either metric frame is one geometry.
Each is asserted inside a fuzz target, over generated inputs, on every push.

What `proptest` would add is a declarative generator vocabulary and automatic shrinking of it.
Shrinking already exists twice here and both are better fitted: `cargo fuzz tmin` for a byte input, and `jlreq::replay::shrink` for a document, which knows that a construct can be dropped and that deleting text means moving every range after it.
And the vocabulary has nowhere to live.
Every crate may declare only what its row of the [crate graph](docs/design/api-spine.md#crate-graph) permits (`just purity`), and the core's row permits nothing, not even a dev-dependency; in the facade it would be a second generator vocabulary beside the fuzz targets', which is two places to keep in step for one job.
`xtask` has its own row, permitting `proc-macro2`, `sha2`, and `syn` as ordinary dependencies and `quote` only as a development dependency.
Native Rust parsing and token spans come from `syn` and `proc-macro2`.
`sha2` binds generated and proof artifacts to their sources, while `quote` is restricted to development-only AST fixtures.
A property that generated inputs cannot settle — one that has to hold for every input in a range, not only for the ones a run happened to try — is a bounded proof, and those come from Kani rather than from a property-testing crate.

`just kani` proves every harness: a `#[kani::proof]` function in a `kani_laws.rs` module its parent declares under `#[cfg(kani)]`, with the runnable inventory read from source.
It fails on a harness that did not succeed, a labeled assertion never reached, a cover no input satisfies, and a loop past its unwinding bound ([`xtask/src/kani.rs`](xtask/src/kani.rs)).
It runs the Kani release `mise.toml` pins, and `just kani-setup` puts in place the bundle and the nightly toolchain Kani builds with; Kani runs on Linux and macOS only, so on Windows both recipes skip loudly and the required `kani` job is the gate.
Only `cargo kani` compiles a harness module, so no test build reaches one, and mutation testing excludes every harness file.
`just kani-runner` proves and audits the conformance runner's byte bounds and completion decisions without running the complete proof inventory.
The gate selects a library or the validated `default-run` binary from Cargo metadata.

`just smt` checks the production cost expressions with the Z3 release pinned in `mise.toml`.
It requires a nonempty input domain, exact squared costs within the admitted shortfall range, the cost ceiling, monotonicity, and rejection of a deliberately false claim.
It reads a restricted Rust AST and refuses unsupported expressions; the translation and solver remain explicit trust boundaries.
`just smt-selftest` requires the actual solver to reject a source mutation that removes the squared shortfall.
`just miri-check` interprets the selected arithmetic, automatic break-boundary, tab-reservation, region, and SFNT tests under `nightly-2026-10-01` and requires every named test to run successfully.
Install that interpreter with `rustup toolchain install nightly-2026-10-01 --component miri`.
These checks run in `just ci` and required CI jobs.
[ADR 0039](docs/adr/0039-complementary-verification.md) records their contracts and limits.

`just haskell-proof` checks the independent Haskell engine's production construct classifier and integer tab gap through its native GHC AST and the pinned Lean kernel.
It requires the exact theorem inventory, source identity, changed-source refusals, broken-implementation controls, and restored proofs.
The local `ci` recipe and required Lean CI job run this gate; Windows skips it explicitly while CI enforces it on Linux.
[The proof contract](engines/haskell/proof/README.md) states the admitted fragment and unfinished wider obligations.

`just reference-tab-proof` checks the production OCaml and Racket Jidori reservation helpers through native compiler and reader bindings and the pinned Lean kernel.
It requires OCaml 5.5.0, Dune, Racket 9.3, and Lean, and runs in the local `ci` recipe and the required Lean CI job.
The gate checks both languages, their native integer domains, exact theorem statements, changed-source refusals, and broken-implementation controls.
[The reference proof contract](proofs/reference-tabs/README.md) describes the scalar guarantee and the remaining layout obligations.

A property that has to hold with no bound at all — for any number of cells, any length of paragraph — is a theorem, and those come from the Lean theorem layer in [`proofs/lean`](proofs/lean/README.md) ([ADR 0038](docs/adr/0038-the-lean-theorem-layer.md)).
`just lean` builds it, audits every declaration down to its axioms and refuses any but Lean's three standard ones, replays it in the kernel, holds [`proofs/lean/THEOREMS.toml`](proofs/lean/THEOREMS.toml) to the audit and to the sources in both directions ([`xtask/src/lean.rs`](xtask/src/lean.rs)), and runs the Rust tests that hold each function to the vectors its proved model wrote.
A new theorem starts as an entry in that file, whose statement and witness are reviewed before the proof is written; the entry freezes the statement, so a proof may change and what it proves may not.
Lean is outside mise, like the engines' toolchains: without elan, `just lean` and `just lean-selftest`, which requires the audit to reject its canary, say SKIPPED.
The required `lean` job is the gate, and it runs the recipes they wrap, `just lean-gate` and `just lean-selftest-gate`, which fail rather than skip without `lake`.

The reference engines carry no coverage instrumentation, and that is a decision rather than an omission.
Neither Racket defect this cycle would have been found by it: one was code that did not exist, which coverage cannot see, and the other was a branch that ran and gave the wrong answer.
What found both was asking the question — a conformance case and a census kind that state an answer no profile selects.
What coverage would add is "this branch is never reached", and that was measured instead: the OCaml library builds with `-w +a`, so an unused definition is already a warning, and of the Racket engine's 341 top-level definitions the only ones referenced nowhere are the six package-metadata fields in `info.rkt` that `raco` reads rather than the code.
Two new toolchain packages under dotfiles management, plus CI changes, to keep measuring a number that is currently zero is not a trade worth making; re-measure by the same means if that stops being true.

`unsafe_code` is **forbidden**, not denied: a `deny` can be switched off one module at a time by the person adding the first block, and there is no `unsafe` anywhere in this workspace's own code today.
That is also why no standalone sanitizer run is wired up.
`cargo fuzz` already builds every target with AddressSanitizer over the whole stack,
including the facade's dependencies — which is where the only `unsafe` in the build lives —
and `just miri-check` interprets selected core and SFNT tests while `just miri` runs the broader audit.
What a `-Zsanitizer` run of the test suite could find that those cannot is undefined behavior in code that line makes impossible to write.

`just panics` holds the budget of panicking indexes and slices.
The lint that finds them, `clippy::indexing_slicing`, is deliberately **not** in force: every one of the sites in the layout core is bounded by construction — a line's own cluster range indexing that line's own cluster vector — and rewriting each as `.get(i)` with a fallback would replace a loud failure with a quiet one, putting a default value where a cluster belongs and producing a wrong layout that no diagnostic reports.
That trade is worth making one site at a time and not by flipping a lint.
So the count is written down in `docs/panic-sites.toml` instead, per file, and the next site fails the build.
A count may fall freely; a rise is a new way for this library to abort somebody's renderer, and the commit message has to say why it cannot.
The final lint regime `just strict-clippy` lints under ([Lints](#lints)) does deny it, and counts its sites in the shadow until the last one is gone.

`crates/jlreq/tests/workload.rs` is the performance gate, and it holds counts rather than times: every break pair the search weighed, every shaping run, every boundary Table 1 answered, taken from the decision trace and therefore a function of the input and the code alone — the same figure on every machine, in debug and in release.
A change that makes the library do more work fails it on the next push, which is the regression a median on a loaded CI runner cannot see.
`examples/benchmark.rs` still answers how long something takes;
it is deliberately not a gate.
Adopt an intended change with `JLREQ_BLESS=1` and say in the commit message why the figure moved.

`crates/jlreq/tests/behavior_lock.rs` and `crates/jlreq-conformance/tests/behavior_lock.rs` are the behavior lock, and `just verify` runs both halves; `cargo test -p jlreq -p jlreq-conformance --test behavior_lock` runs them alone.
Between them they record everything the library answers — each layout or refusal, every diagnostic, the decision traces, what the editing queries return — for every published conformance case, every trace scenario, the workload shapes, the inputs of every example but `system_fonts` (whose input is whatever fonts the host has installed), and the committed seeds of the composition, high-level layout, region flow and replay-bundle fuzz harnesses, and they hold one SHA-256 digest per item in the `behavior.lock` beside each test.
A refactoring proves it changed nothing a caller can observe by leaving both files as they were, and a float is hashed by its bits, so an answer that is merely close is not the same answer.
Adopt an intended change with `JLREQ_BLESS=1`, read which items the failure named, and say in the commit message why they moved.

`just miri` interprets the core and the SFNT readers, which is where a standard-library boundary mistake — an out-of-bounds slice, an invalid `str` reconstruction, an aliasing error inside a `&mut` walk — becomes a reported fault rather than a value that happens to look fine.
It is an audit rather than a gate and is outside `just ci`: the core's library tests take about eleven hours under the interpreter, so run it when the arithmetic or the slicing has moved and let it run overnight.

`just wasm-run` executes the whole core suite inside a WebAssembly sandbox: `just wasm` and `just no-std` say the target *accepts* the crate, and this says it *behaves* the same with no operating system under it.
It is a gate, inside `just ci`, and the required `wasm-run` job runs it in CI under the wasmtime release `mise.toml` pins.

## Performance measurements

Run the checked-in median benchmark in release mode and compare runs on the same machine:

```sh
JLREQ_BENCH_SAMPLES=9 cargo run -p jlreq --release --example benchmark
```

The sample count may be replaced with any odd positive integer.
The runner warms every case,
then reports medians for one-shot and reused high-level layout, fallback and bidi text, many spans, vertical constructs and tabs, result queries, core-only composition, and indexed static constructs.
CI does not compare wall-clock values: unit tests instead pin exact search-transition charging and the number of shaping calls needed by repeated fallback graphemes.

Conformance process throughput is measured separately after a release build so process startup is visible rather than mixed into layout timing:

```sh
cargo build --release -p jlreq-conformance
target/release/jlreq-conformance run target/release/jlreq-sample-engine
```

## Mutation testing

`just mutation-setup` installs the pinned njutest revision.
`just mutants` tests all Rust products; `just mutants-smoke BASE` tests changed files.
Configuration and accepted outcomes belong in [`.rust-mutants.toml`](.rust-mutants.toml).

## Rules that are not negotiable

- **No `allow` and no `ignore`.** Every gate is strict on purpose.
  Make the code pass instead of suppressing the finding.
  If a lint is genuinely wrong for this codebase, change the shared configuration and say why in the commit message.
  `just lints` refuses a new `#[allow]` wherever it is written and an `#[expect]` on a whole module or crate, and `xtask/tests/tasks.rs` requires every `#[expect]` in the tree to say why.

- **The core stays pure.** `jlreq-core` must not gain `std`, I/O, font, or floating-point dependencies.
  `mise exec -- just purity` enforces this; see [ADR 0001](docs/adr/0001-no-std-no-io-no-font-in-core.md),
  [ADR 0005](docs/adr/0005-integer-layout-units.md), and [ADR 0007](docs/adr/0007-two-scalars-and-the-fixed-point-unit.md).
  The gate reads `[dev-dependencies]`, `[build-dependencies]`, and `[target.'cfg(..)'.dependencies]` exactly as it reads `[dependencies]`, so a core crate declares no dev-dependency either and its unit tests live in `#[cfg(test)]` modules inside the crate.

- **A per-OS difference is a bug, never a tolerance.** Layout arithmetic is integer throughout, so `mise exec -- just test-ci` is bit-identical on Linux, Windows, and macOS,
  and the three-OS matrix in CI exists to catch exactly the case where it is not.
  Find the difference.
  An epsilon is not a fix and there is no tolerance to widen.

- **Specification data is generated wherever JLReq is machine-readable.** Appendix A's 1133 keys, the legends, every appendix note, the strictness levels, the adjustment ladders,
  and the rule inventory are produced by a generator from the committed HTML snapshot and the vendored Unicode Character Database extracts.
  A hand edit to a generated file is a bug even when it is correct, because the next specification revision will not carry it forward; `generate --check` catches one by regenerating and comparing bytes.
  Nothing under `crates/*/src/generated/` is ever edited by hand.

- **Where JLReq is not machine-readable, data is transcribed and the transcription is attested.** The cells of Tables 1 through 6 exist only as PDF, and their reduction and expansion priority ordinals are encoded as cell background color whose key is published as a raster image, so roughly 5400 cells have no machine-readable form to generate from.
  They are keyed by hand, and the transcription rather than the PDF is this repository's primary source ([ADR 0009](docs/adr/0009-generated-data-and-attested-transcription.md)).
  Five controls are what make that trustworthy, and none of them is optional:
  1. the transcription lives in one directory, `spec/captured/`, and nowhere else;
  2. every matrix is entered twice, independently, from the English and the Japanese rendering W3C publishes as separate documents, and the two must agree cell for cell;
  3. every cell records the source file, table, row label, and column label it was read from, and a cell without provenance fails the build;
  4. the capture satisfies the cross-table invariants derived from prose that *is* machine-readable, each citing the sentence that justifies it;
  5. every amount in every table, note, and ladder is an exact multiple of 1/720 em, which is the property that unit was chosen for.

  `attest` runs all five and names them for what they are: double entry is a procedural
  control, the invariants are the mechanical one. Scraping the PDF instead is not an
  option, because the ordinal would still be read by eye from an image and the error would
  present itself as machine-derived. [generation.md](docs/design/generation.md) is the
  pipeline.

- **Every observable rule gets a protocol case.** A mechanically observable rule without a request/response case in `crates/jlreq-conformance/suite.ndjson` is incomplete.
  Editorial or non-observable statements belong in [docs/conformance-deferrals.toml](docs/conformance-deferrals.toml) with primary evidence;
  an empty case is not coverage.
  `just conform` checks the inventory in both directions.

## Lints

`just lint` runs Clippy over every target, with and without default features and with warnings denied, under the lint table in force: `[workspace.lints]` in `Cargo.toml`, the root `clippy.toml`, and the lint attributes of the facade's and the core's crate roots.
It then runs `just strict-clippy`, which lints the workspace again under the regime those tables are moving to, [`xtask/strict/lints.toml`](xtask/strict/lints.toml) and [`xtask/strict/clippy.toml`](xtask/strict/clippy.toml), without enforcing it.
Every finding of the final regime is counted by file and by lint in `docs/strictness/clippy.toml`, whose total is `xtask/ceilings/clippy.txt`, and a file that gains one fails the gate.
A setting leaves the shadow in the change that clears its last finding: once nothing it governs is counted, the gate fails until `Cargo.toml`, `clippy.toml` or the crate root holds it.
`cargo run -p xtask -- strict-clippy --bless` records a fall, and code that moved between files with its findings, and refuses a rise; `--files <path>...` lists every finding in the paths a change owns, and a toolchain bump reseeds the ledger the way [`xtask/src/strict.rs`](xtask/src/strict.rs) describes.

`just lints` refuses the Rust shapes no lint table can name — an `allow`, a glob import, an error that is a `String`, a catch-all over an enum this repository declares, and the rest [docs/design/strictness.md](docs/design/strictness.md) catalogues — and holds every tracked Rust file to parsing and to being compiled by some target.
The debt each enforced kind still has is counted file by file in `docs/strictness/lints.toml`, whose total is `xtask/ceilings/lints.txt`.
`cargo run -p xtask -- lints --bless` only lowers, and `--introduce <kind>` records a kind's debt once, in the change that enforces it.
Debt in that ledger and in the comment ledger below moves between files only by hand: a change that moves or renames code carrying it moves the rows with it, leaves the total and the ceiling as they were, and says so in its commit message.

`fuzz/` is a workspace of its own, so neither table reaches it.
`fuzz/Cargo.toml` repeats the root lint table as its own `[lints]`, [`xtask/tests/fuzz.rs`](xtask/tests/fuzz.rs) fails when the two differ, and `just fuzz-clippy` holds every harness to that table with warnings denied, under the release `rust-toolchain.toml` pins rather than the nightly the harnesses are fuzzed with.

## Comments

Source code carries its SPDX header, its documentation and the directives a tool reads, and no other comment, in every language the repository writes code in: Rust, OCaml, Racket, Haskell, Lean and shell.
What a comment would say belongs in a name, in the documentation of what it is about, in the message of an assertion, or in [docs/decisions/](docs/decisions/README.md); commented-out code and notes of work to do are deleted.
[docs/design/comments.md](docs/design/comments.md) gives what each language keeps — `///` and `//!` in Rust, `(** *)` in OCaml, a `;;;` block right before a top-level form in Racket, Haddock in Haskell, `/--` and `/-!` in Lean — and the one form of the SPDX header each syntax writes.

`just comments` holds the policy, and it is a ratchet, because the tree does not keep it yet.
The comments already there are counted file by file in `docs/comment-debt.toml`, whose total is `xtask/ceilings/comment-debt.txt`.
A new comment fails the gate.
A count may fall without touching either file while the file still holds a counted comment; the change that removes its last one also drops its row.
`cargo run -p xtask -- comments --bless` only lowers: it writes the lower counts and drops the rows that budget nothing, and it refuses a count above its row, a file with no row, and a total above the ceiling.
`engines/haskell/` and `proofs/` never have a row.

## Code and comments are in English

The repository — including comments and documentation — is written in English so that the spell checker works and so that adopters outside Japan can read it.
Japanese terms of art (kinsoku, mojikumi, oikomi) are used as loanwords with the kanji in parentheses on first use, because they have no accurate English equivalents.
"First use" means first use *per module*, because rustdoc renders modules in an order the author does not control, so a gloss that lands after the unglossed uses is a gloss nobody reads.
A term introduced by its English translation instead carries the kanji and the romanization — "hanging punctuation (ぶら下げ, burasage)" — and a term introduced as a loanword carries the kanji alone —
"warichu (割注)".

Use `ADR-0013` inside source comments and a Markdown link such as `docs/adr/0013` in prose.

The workspace is prepared at `0.1.0` and both product manifests are publishable.
Release automation remains externally inert: ordinary development must not publish a crate, create a tag or GitHub Release, configure Trusted Publishing, or change repository settings.
`just release-check` performs the full non-publishing acceptance suite on a clean candidate.

Run `just semver` for public API changes.
At 0.1.0 it verifies the network-free release contract in `docs/public-api.toml`; after the initial publication it additionally compares each 0.1.x candidate with the latest published jlreq release in patch-compatibility mode.
Changing `baseline_version` or `compatible_series` is a release-policy change, not a way to waive an individual finding.

Tracked UTF-8 files use LF, including on Windows, and local links in tracked Markdown are part of the repository contract.
Keep links relative so they work in a checkout and run `just repository`; the gate holds the release-ready state and rejects CR bytes, missing targets, and links that escape the repository while leaving binary files, external URLs,
and in-page anchors alone.
Use canonical JLReq addresses from `spec/derived/rules.tsv` in protocol case metadata.

A figure written in prose is a second carrier of something the tree already computes, so `just facts` holds it to the first.
The case, rule, question and census counts, each engine's milestone counts and the transcription each engine reads are derived from the files that carry them and read back out of every tracked Markdown file, every data file and every source comment, in digits or spelled out.
A program's string literals are not read, because a test fixture writes a wrong figure on purpose; a data file's strings, such as a ledger's `why`, are.
A milestone table, and a table of what `spec/derived/` holds, belongs in `docs/generated/engines.md` alone, which `just engines` writes from the files that carry them, and a census table is held row by row to the census summary.
Every path an accepted ADR or design document names in backticks must exist or be listed under a `- Not built:` or `- Retired:` bullet of its header; a path git ignores, such as `spec/upstream/`, is outside the tree by design.
When a sentence restates a figure in a phrasing the gate does not know yet, add the phrasing to `xtask/src/facts.rs` rather than leave the figure to drift.
`CHANGELOG.md` and `DEVELOPMENT-HISTORY.md` are archival, and exempt, as are the verbatim copies of other authors' text under `spec/snapshot/` and `LICENSES/`.

## Commits

Conventional Commits, validated by `committed` against `committed.toml`.
The commit-msg hook checks each message as it is written, and the required `committed` job in CI checks every commit a pull request brings with `just committed`.
`mise exec -- just committed` checks a branch's own commits against `origin/main` before it is pushed.
A merge commit is held to the same rules, so bring a branch up to date by rebasing it onto `main` rather than merging `main` into it.
For example:

```text
feat(class): add cl-01 through cl-05 determination
fix(line): stop hanging a closing bracket past the line end
docs(adr): record the integer-unit decision
```

## Where discussion belongs

Disagreements about what JLReq requires belong in the protocol-v1 suite as a black-box case with the section reference, not only in an issue thread.
Where JLReq permits alternatives,
the answer is a typed caller-visible option, not a default chosen in code review.
