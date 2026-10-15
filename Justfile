# SPDX-FileCopyrightText: 2026 jlreq contributors
#
# SPDX-License-Identifier: MIT OR Apache-2.0

set shell := ["sh", "-cu"]
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

export RUSTDOCFLAGS := "-D warnings"

# The layout core must stay free of std, I/O, and font access (docs/adr/0001).
core_crates := "-p jlreq-core"

# A developer must be able to inspect an archive before committing; CI packages a clean
# checkout and therefore deliberately omits Cargo's dirty-tree escape hatch.
package_dirty := if env_var_or_default("CI", "") == "true" { "" } else { "--allow-dirty" }

# Where dune builds the reference engines in engines/, which is deliberately not its
# default `_build/` at the repository root. Dune copies every file a rule depends on into
# its build directory and the engines' rules depend on spec/captured/table*.tsv, so a
# default build leaves copies of the transcription outside spec/captured/ — where
# `just attest` reports them, because it confines the capture to the one directory a
# reviewer can read as one and skips only `.git` and `target` while it looks
# (docs/adr/0009). Building inside `target/` keeps the capture confined and the engines
# buildable at once. Dune takes a build directory outside the project root only as an
# absolute path, hence `justfile_directory()`.
dune_build_dir := "target" / "dune"
export DUNE_BUILD_DIR := justfile_directory() / dune_build_dir

# The engine executable the conformance runner is handed. `.exe` is dune's name for a
# native executable on every platform, Unix included.
ocaml_engine := dune_build_dir / "default/engines/ocaml/bin/jlreq_ocaml_engine.exe"

haskell_engine := "target/haskell/jlreq-engine-haskell"

# The independent Racket reference engine (engines/racket/README.md). `raco exe` writes a
# real executable rather than a script, which is the shape the runner needs on every
# platform: it starts the engine with `Command::new(path)` and no interpreter of its own.
# Both this path and the `compiled/` directories `raco make` writes are gitignored.
#
# `racket` and `raco` are deliberately not resolved here. The engines' toolchains are
# outside mise (the version of record is the RACKET_VERSION in .github/workflows/ci.yml
# and engines/racket/README.md), so a developer who has installed Racket puts it on PATH
# and one who has not gets the loud SKIPPED line from `conform-engines`.
racket_engine := "engines" / "racket/bin/jlreq-engine-racket"

# The development probes (engines/ocaml/probe/). They are not the engine and no gate
# builds them: `diffcase` explains one case's difference field by field, and `census`
# generates the synthetic pair suites a milestone is debugged against.
diffcase_probe := dune_build_dir / "default/engines/ocaml/probe/diffcase.exe"
census_probe := dune_build_dir / "default/engines/ocaml/probe/census.exe"

# The Rust engine both probes compare against. `cargo build -p jlreq-conformance --bins`
# is what puts it here, and the recipes below run that first.
sample_engine := "target" / "debug/jlreq-sample-engine"

# Where a census run leaves its requests, each engine's answers, and the diffs.
# Ignored with the rest of `target/`, and nothing but the next run of the same census reads it.
census_dir := "target" / "census"

# Generated, reviewable result of the exhaustive census, one column for each pair of complete engines.
census_summary := "docs/generated/conformance-summary.md"

# Where Kani unpacks its bundle, CBMC included: the directory of the release `xtask kani` holds every proof to, which mise.toml pins and the kani job of .github/workflows/ci.yml installs.
# xtask/src/kani.rs holds this path, the pin and the job's cache key to that release.
kani_bundle := "~/.kani/kani-0.68.0"

# List the available development commands.
default:
    @just --list

# Convert the completed Unreleased notes into a dated release only after maintainers choose
# the real publication date. This edits CHANGELOG.md but never uploads, tags, or releases.
finalize-release date:
    sh scripts/finalize-release.sh {{ quote(date) }}

# Format the workspace.
fmt:
    cargo fmt --all

# Check formatting without modifying files.
fmt-check:
    cargo fmt --all --check

# Check TOML formatting.
toml-check:
    taplo fmt --check --diff

# Run Clippy with and without default features across every target, then hold the lint regime the workspace is moving to.
lint: && strict-clippy
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo clippy --workspace --all-targets --no-default-features -- -D warnings

# Lint the workspace under the regime it is moving to (xtask/strict/lints.toml and xtask/strict/clippy.toml), in the shadow of the one `lint` enforces.
# Every finding is counted by file and lint into docs/strictness/clippy.toml, and a count may only fall.
# A setting nothing is counted against any more has to be in force in Cargo.toml, clippy.toml or its crate root.
# `--files <path>...` lists every finding in those paths instead, and `--bless` records a fall and never a rise.
# A toolchain bump reseeds the ledger and its ceiling instead, the way xtask/src/strict.rs describes.
strict-clippy *arguments:
    cargo run --quiet -p xtask -- strict-clippy {{arguments}}

# Run the workspace suite. Nextest runs ordinary harnessed tests process-per-test. Cargo
# separately runs the harness-free synthetic transport executable and doctests, neither of
# which nextest currently executes.
test:
    cargo nextest run --workspace --all-features
    cargo nextest run -p jlreq-core --lib -- --ignored --exact pipeline::tests::ten_thousand_cluster_standard_paragraph_stays_below_the_search_budget
    cargo nextest run --release -p jlreq-core --lib -- --ignored --exact pipeline::tests::zero_width_pathological_paragraph_stops_at_the_default_search_budget
    cargo test -p jlreq-conformance --test transport --all-features
    cargo test --workspace --doc --all-features

# Ask every soundness invariant of every layout this workspace can build.
#
# `jlreq_core::verify` and `jlreq::verify` state what a layout may never be — a cluster
# outside its line, an attachment outside its own annotation or its line's box, coverage
# that does not partition the source, a block progression that reverses. Those are cheap to
# state and expensive to witness, so this is the recipe that witnesses them: every published
# conformance case, every recorded trace scenario, and every geometry and construct corpus
# the facade builds. `docs/public-api.toml` expects the invariant list to grow, and this is
# what makes a new one arrive with hundreds of witnesses rather than one.
#
# It also holds the behavior lock, both halves of it: one digest per item of the conformance suite, the trace scenarios, the workload shapes, the examples' inputs and the seeds of four fuzz harnesses, taken over everything the library answers for each (CONTRIBUTING.md).
# A change that leaves both locks where they were changed nothing a caller can observe, which is the claim a refactoring has to be able to make.
#
# Witness every soundness invariant and hold every item of the behavior lock.
verify:
    cargo nextest run --all-features \
        -p jlreq-conformance --test suite_soundness --test behavior_lock \
        -p jlreq-core --test trace_goldens --test annotation_box \
        -p jlreq --test geometry --test construct_geometry --test construct_matrix --test behavior_lock

# Run the complete test suite with the non-fail-fast CI profile.
test-ci:
    cargo nextest run --profile ci --workspace --all-features
    cargo nextest run -p jlreq-core --lib -- --ignored --exact pipeline::tests::ten_thousand_cluster_standard_paragraph_stays_below_the_search_budget
    cargo nextest run --release -p jlreq-core --lib -- --ignored --exact pipeline::tests::zero_width_pathological_paragraph_stops_at_the_default_search_budget
    cargo test -p jlreq-conformance --test transport --all-features
    cargo test --workspace --doc --all-features

# Build public documentation with warnings denied.
doc:
    cargo doc --workspace --all-features --no-deps

# Compile every documentation example and run the runnable ones against the fixture font.
examples:
    cargo run --quiet -p xtask -- examples

# Build and verify all three public crate archives. Temporary crates.io patches validate the
# exact-version core dependency before the initial release reaches the registry.
package:
    cargo fetch --locked
    cargo package -p jlreq-core --locked {{package_dirty}}
    cargo package -p jlreq --locked {{package_dirty}} --offline --config .cargo/initial-release-patch.toml
    cargo package -p jlreq-conformance --locked {{package_dirty}} --offline --config .cargo/initial-release-patch.toml
    sh scripts/verify-crates.sh

# Ask Cargo to execute its complete crates.io publication preflight while retaining the
# upload locally. The patch validates jlreq and jlreq-conformance before their first
# dependencies have appeared in the index; published metadata still carries only version 0.1.0.
publish-dry-run:
    cargo publish --dry-run --locked {{package_dirty}} -p jlreq-core
    cargo publish --dry-run --locked {{package_dirty}} -p jlreq --config .cargo/initial-release-patch.toml
    cargo publish --dry-run --locked {{package_dirty}} -p jlreq-conformance --config .cargo/initial-release-patch.toml

# Compile no-default, every individual feature, and representative feature pairs.
feature-matrix:
    cargo hack check --workspace --all-targets --each-feature
    cargo hack check {{core_crates}} --feature-powerset --depth 2

# Prove that the layout core remains no_std. This is the mechanical half of
# docs/adr/0001; `just purity` is the declarative half.
no-std:
    rustup target add thumbv7em-none-eabi
    cargo build {{core_crates}} --target thumbv7em-none-eabi --no-default-features

# Prove the core builds for the browser, which no font- or IO-coupled layout
# engine can do (docs/adr/0003).
wasm:
    rustup target add wasm32-unknown-unknown
    cargo check {{core_crates}} --target wasm32-unknown-unknown --no-default-features

# Prove the core *behaves* the same with no operating system under it.
#
# `just wasm` and `just no-std` say the target accepts the crate, which is a compile-time
# claim; a crate can compile for a target and still be wrong on it — an integer width a host
# happens to share, an allocation pattern a host happens to tolerate. This runs the whole
# core suite inside a WebAssembly sandbox, and the answers must be the same answers, because
# composition is integer arithmetic over in-memory text and nothing else
# (docs/adr/0005).
#
# The sandbox is given the filesystem read-only because two suites read `spec/derived/` and
# `docs/` to hold the crate against the specification's own generated data. Nothing in the
# core itself opens a file; `just purity` is what states that.
wasm-run:
    rustup target add wasm32-wasip1
    CARGO_TARGET_WASM32_WASIP1_RUNNER="wasmtime --dir=/" \
        cargo test {{core_crates}} --target wasm32-wasip1 --all-features

# Hold every fuzz harness to the lint table the workspace is held to.
#
# `fuzz/` is a workspace of its own, so neither `just lint` nor the root `[workspace.lints]` reaches it.
# `fuzz/Cargo.toml` therefore carries the root table as its own `[lints]`, `xtask/tests/fuzz.rs` fails when the two tables differ, and this recipe is what makes the table bind: Clippy over every harness, with warnings denied.
# It runs the release rust-toolchain.toml pins, as `just lint` does, and not the nightly the harnesses are fuzzed with.
# The harnesses need nightly only for the flags cargo-fuzz compiles them with, and a lint a later nightly brings would turn this red with nothing in the tree changed.
fuzz-clippy:
    cargo clippy --manifest-path fuzz/Cargo.toml --bins -- -D warnings

# Exercise input validation, composition/arithmetic, protocol parsing, the whole facade,
# and the handwritten SFNT table readers separately under libFuzzer. Each target is its own
# failure domain, so a budget spent on one is not spent on another. Curated seeds are copied
# below target/ so a run never dirties the source tree.
fuzz-check:
    cargo test --locked -p xtask --test rust_source --test workflow_corpus
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bin workflow" } else { "just _fuzz-target workflow 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bin rust_source" } else { "just _fuzz-target rust_source 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bins" } else { "just _fuzz-target input_validation 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bins" } else { "just _fuzz-target composition 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bins" } else { "just _fuzz-target protocol_parser 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bins" } else { "just _fuzz-target high_level_layout 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bins" } else { "just _fuzz-target font_name_table 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bins" } else { "just _fuzz-target replay_bundle 30" } }}
    {{ if os() == "windows" { "cargo +nightly check --manifest-path fuzz/Cargo.toml --bins" } else { "just _fuzz-target region_flow 30" } }}

# The install-action cargo-fuzz binary is itself built for musl. cargo-fuzz 0.13.2
# otherwise mistakes that build triple for the fuzz target, but ASan requires the
# dynamically linked GNU target used by GitHub's Ubuntu runner.
fuzz-check-linux-ci:
    cargo test --locked -p xtask --test rust_source --test workflow_corpus
    just _fuzz-target-linux workflow 30
    just _fuzz-target-linux rust_source 30
    just _fuzz-target-linux input_validation 30
    just _fuzz-target-linux composition 30
    just _fuzz-target-linux protocol_parser 30
    just _fuzz-target-linux high_level_layout 30
    just _fuzz-target-linux font_name_table 30
    just _fuzz-target-linux replay_bundle 30
    just _fuzz-target-linux region_flow 30

# Keep tools from scanning build output.
[private]
_target-dir:
    @mkdir -p target
    @test -f target/CACHEDIR.TAG || printf 'Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n# For information about cache directory tags see https://bford.info/cachedir/\n' > target/CACHEDIR.TAG

# A single bounded fuzz target with reviewed inputs and disposable runtime corpora.
[private]
_fuzz-target target seconds: _target-dir
    mkdir -p target/fuzz-corpus/{{target}}
    {{ if target =~ "^(rust_source|workflow)$" { "cp fuzz/corpus/" + target + "/* target/fuzz-corpus/" + target + "/" } else { "cp fuzz/seeds/" + target + "/* target/fuzz-corpus/" + target + "/" } }}
    cargo +nightly fuzz run {{target}} target/fuzz-corpus/{{target}} --fuzz-dir fuzz {{ if os() == "linux" { "--target x86_64-unknown-linux-gnu" } else { "" } }} -- -max_total_time={{seconds}} -timeout=10

[private]
_fuzz-target-linux target seconds:
    just _fuzz-target {{target}} {{seconds}}

# Scheduled sanitizer budget: fifteen minutes for each independent failure domain.
fuzz-scheduled:
    just _fuzz-target-linux workflow 900
    just _fuzz-target-linux rust_source 900
    just _fuzz-target-linux input_validation 900
    just _fuzz-target-linux composition 900
    just _fuzz-target-linux protocol_parser 900
    just _fuzz-target-linux high_level_layout 900
    just _fuzz-target-linux font_name_table 900
    just _fuzz-target-linux replay_bundle 900
    just _fuzz-target-linux region_flow 900

# Each handwritten product must independently stay above both release thresholds. Generated
# tables, test fixtures, xtask, and independent engines are covered by their own gates. The
# transport regression deliberately kills its stalled synthetic engine, so LLVM may see that
# one incomplete profile; `all` still rejects a run in which no valid profile can be merged.
coverage:
    cargo llvm-cov -p jlreq-core --all-features --ignore-filename-regex '(/src/generated/|/tests/)' --fail-under-lines 90 --fail-under-regions 85 --summary-only
    cargo llvm-cov -p jlreq --all-features --exclude-from-report jlreq-core --ignore-filename-regex '(/tests/)' --fail-under-lines 90 --fail-under-regions 85 --summary-only
    cargo llvm-cov -p jlreq-conformance --all-features --exclude-from-report jlreq-core --ignore-filename-regex '(/tests/)' --failure-mode all --fail-under-lines 90 --fail-under-regions 85 --summary-only
    # `xtask` is thirty thousand lines of gate, and a gate with an untested branch is a gate
    # that can pass by not running. Its threshold is lower than a product's because it is
    # allowed to have argument plumbing and error rendering a product would not, and it is
    # set at today's measurement rather than below it: the only direction it may move is up.
    cargo llvm-cov -p xtask --ignore-filename-regex '(/tests/)' --fail-under-lines 82 --fail-under-regions 83 --summary-only

# Run the core and the SFNT readers under Miri, which interprets the program and reports
# undefined behavior an ordinary run hides.
#
# The core is integer arithmetic over `&str` and `Vec` and has no `unsafe` of its own, so
# what Miri actually holds here is the *standard-library* boundary: an out-of-bounds slice
# index, an invalid `str` reconstruction, an aliasing mistake inside a `&mut` walk. The SFNT
# readers are the other half worth interpreting — they are handwritten parsers over
# caller-supplied bytes, which is where a real font file arrives.
#
# Miri cannot run the facade's shaping: HarfRust and ICU4X reach code Miri refuses. So this
# is scoped to the two crates whose whole point is that they need nothing from the machine.
#
# Scoped to the library tests of each crate: Miri interprets every instruction, so the
# integration suites that compose thousands of clusters or read the whole specification
# snapshot cost hours and interpret the same code paths the unit tests already reach.
#
# Even scoped it is an audit rather than a gate. The core's 124 library tests take about
# eleven hours under the interpreter on a developer machine, which is why this is outside
# `just ci`: run it when the arithmetic or the slicing has moved, and let it run overnight.
# It has been run over this tree and reports no undefined behavior.
#
# Narrowing it further does not help, which is worth knowing before trying: the seventy
# tests outside `pipeline::` take eight of those hours on their own. The cost is the
# interpreter's, spread across the whole crate, not one slow module's.
miri:
    rustup toolchain install nightly-2026-10-01 --component miri
    cargo +nightly-2026-10-01 miri test -p jlreq-core --lib --all-features
    cargo +nightly-2026-10-01 miri test -p jlreq --lib sfnt

# Interpret the selected arithmetic, region, and SFNT tests under the pinned Miri and require every named test to pass.
miri-check:
    cargo run --quiet -p xtask -- miri-check

# Prove the production cost expressions over the admitted shortfall domain with the pinned Z3.
smt:
    cargo run --quiet -p xtask -- smt

# Require the actual solver to prove production and reject a source mutation that removes the squared shortfall.
smt-selftest:
    cargo nextest run --locked -p xtask --lib --no-tests=fail --ignore-default-filter -- --ignored --exact smt::tests::the_solver_proves_production_and_rejects_a_changed_multiplication

# Shrink each fuzz corpus to the smallest set of inputs that reaches the same coverage.
#
# A corpus grows monotonically while fuzzing and most of it is redundant; `cmin` is what
# keeps the next run's budget spent on new shapes rather than on re-reaching old ones.
fuzz-cmin target: _target-dir
    mkdir -p target/fuzz-corpus/{{target}}
    {{ if target =~ "^(rust_source|workflow)$" { "cp fuzz/corpus/" + target + "/* target/fuzz-corpus/" + target + "/" } else { "cp fuzz/seeds/" + target + "/* target/fuzz-corpus/" + target + "/" } }}
    cargo +nightly fuzz cmin {{target}} target/fuzz-corpus/{{target}}

# Report what a fuzz corpus actually reaches, as an HTML line-and-region profile.
#
# A target that has run for hours and reaches one branch is worth knowing about, and nothing
# else in this workspace can say so: `just coverage` measures the tests.
fuzz-coverage target:
    cargo +nightly fuzz coverage {{target}} target/fuzz-corpus/{{target}}
    cargo cov -- show target/*/coverage/*/release/{{target}} \
        --instr-profile=fuzz/coverage/{{target}}/coverage.profdata \
        --format=html --output-dir=target/fuzz-coverage/{{target}} \
        --ignore-filename-regex='(/rustc/|/.cargo/registry/)'

# Replay one recorded input against its target, which is what a crash artifact is for.
#
# `cargo fuzz fmt` prints the input as the target itself decoded it, so a reproduction can
# be read before it is run.
fuzz-replay target input:
    cargo +nightly fuzz fmt {{target}} {{input}}
    cargo +nightly fuzz run {{target}} {{input}}

# Shrink a crashing input to the smallest one that still crashes.
fuzz-tmin target input:
    cargo +nightly fuzz tmin {{target}} {{input}}

# Reject std, I/O, and font dependencies in the layout core (docs/adr/0001).
purity:
    cargo run --quiet -p xtask -- purity

# Reject unwritten bodies and suppressed lints in the layout core (CONTRIBUTING.md).
placeholder:
    cargo run --quiet -p xtask -- placeholder

# Hold jlreq and jlreq-core to the exact 0.1.0 export surface and all typed Style mappings.
api:
    cargo run --quiet -p xtask -- api

# Before the initial release, hold the local 0.1.0 control in both directions. For every
# later 0.1.x candidate, additionally compare both public libraries' complete rustdoc APIs
# with their latest published releases and reject patch-incompatible changes.
semver:
    sh scripts/check-semver.sh

# Require the private implementation modules to follow the one-way architecture in
# ARCHITECTURE.md.
direction:
    cargo run --quiet -p xtask -- direction

# Read the vendored specification snapshot into spec/derived/. Stage 1 of the pipeline
# (docs/design/generation.md).
derive:
    cargo run --quiet -p xtask -- derive

# Prove that rereading the snapshot would change no byte of spec/derived/. This is the
# gate; `just derive` is the writer.
derive-check:
    cargo run --quiet -p xtask -- derive --check

# Emit the specification data from spec/ (docs/design/generation.md).
generate:
    cargo run --quiet -p xtask -- generate

# Prove that regenerating the specification data would change no byte. This is the gate;
# `just generate` is the writer.
generate-check:
    cargo run --quiet -p xtask -- generate --check

# Attest the transcribed specification data against its double entry, its provenance, and
# the cross-table invariants (docs/adr/0009). `--digests` additionally hashes every recorded
# document present on disk, which is what anchors the derived files' digest chain to the
# upstream digests spec/PROVENANCE.toml records; the weaker form would leave that chain a
# closed loop agreeing with itself.
attest:
    cargo run --quiet -p xtask -- attest --digests

# Validate the conformance suite and the rule coverage it declares
# (docs/design/conformance.md).
conform:
    cargo run --quiet -p xtask -- conform --check

# Hold every Japanese term this repository writes to the specification's own spelling of it,
# every coinage to a declaration naming what it stands for, and the construct vocabulary to
# one vocabulary across all the layers that publish it (docs/vocabulary.toml).
vocabulary:
    cargo run --quiet -p xtask -- vocabulary

# Hold the prepared 0.1.0 state without performing publication, reject CRLF in tracked UTF-8
# files, and reject broken local Markdown links (CONTRIBUTING.md).
repository:
    cargo run --quiet -p xtask -- repository

# Hold every figure and transcription locale a document, data file or source comment restates to the file the tree derives it from, every census table to the census summary, and every path an accepted ADR or design document names to the tree, and refuse a milestone or spec/derived/ table anywhere but docs/generated/engines.md (CONTRIBUTING.md).
facts:
    cargo run --quiet -p xtask -- facts

# Write docs/generated/engines.md from every engine's engine.toml, its milestone files and spec/.
engines:
    cargo run --quiet -p xtask -- engines

# Prove that rewriting docs/generated/engines.md would change no byte. This is the gate; `just engines` is the writer.
engines-check:
    cargo run --quiet -p xtask -- engines --check

# A harness is a `#[kani::proof]` function in a `kani_laws.rs` module declared under `#[cfg(kani)]`, and the runnable list is read from the source.
# The gate runs `cargo kani` once per crate that has one, audits the JSON export it asks for, and fails on a harness that did not succeed, an assertion never reached, a cover no input satisfies, or a loop past its unwinding bound (xtask/src/kani.rs).
# Kani runs on Linux and macOS only; on Windows this skips loudly and the required `kani` job in CI is the enforcing gate.
#
# Prove every Kani harness the source states, and hold what Kani reports to it.
kani:
    {{ if os() == "windows" { "Write-Output 'SKIPPED kani: Kani does not run on Windows (CI enforces it)'" } else { "cargo run --quiet -p xtask -- kani" } }}

# Audit one selected core or tooling proof within fixed cached-container resource limits.
kani-container image harness:
    {{ if os() == "windows" { "Write-Error 'Invoke xtask kani-container directly on Windows; this recipe supports POSIX quoting only.'" } else { "cargo run --quiet -p xtask -- kani-container " + quote(image) + " " + quote(harness) } }}

# Prove and audit the conformance transport's production bounds and completion decisions.
kani-runner:
    {{ if os() == "windows" { "Write-Output 'SKIPPED kani-runner: Kani does not run on Windows (CI enforces it)'" } else { "cargo test -p xtask --lib kani::tests::conformance_proofs_run_through_the_required_gate -- --ignored --exact --nocapture" } }}

# Kani's first run unpacks its bundle into `kani_bundle` and installs through rustup the nightly toolchain the bundle names in its `rust-toolchain-version`; `cargo kani setup` does both ahead of that run, and a developer needs neither.
# The kani job in CI caches the bundle and not rustup's toolchains, so a runner that restored the bundle has no toolchain for it; this installs that toolchain alone, by the name the bundle records, rather than unpacking the bundle again.
# Kani runs on Linux and macOS only; on Windows this skips loudly, as `kani` does.
#
# Put in place the Kani bundle and the toolchain `just kani` proves with.
kani-setup:
    {{ if os() == "windows" { "Write-Output 'SKIPPED kani-setup: Kani does not run on Windows (CI enforces it)'" } else { "if [ -d " + kani_bundle + " ]; then rustup toolchain install \"$(cat " + kani_bundle + "/rust-toolchain-version)\"; else cargo kani setup; fi" } }}

# The Lean theorem layer: proofs/lean/README.md says what it proves and what it trusts, and docs/adr/0038-the-lean-theorem-layer.md why it is shaped this way.
# Lean is outside mise, like the engines' toolchains: elan installs the release proofs/lean/lean-toolchain names the first time `lake` runs, and `xtask lean` holds both packages to that release.
# A developer without elan still passes `just ci`, where `lean` and `lean-selftest` skip loudly.
# The required `lean` job of .github/workflows/ci.yml is the enforcing gate, and it runs `lean-gate` and `lean-selftest-gate`, which never skip: a runner without `lake` fails them, as a runner without `dune` fails `ocaml-gate`.
# The recipes are POSIX shell, so on Windows `lean` and `lean-selftest` skip loudly as well.
#
# Build, audit and replay the Lean proofs, hold them to THEOREMS.toml, and hold the Rust functions to their vectors; skips loudly without `lake`.
lean:
    {{ if os() == "windows" { "Write-Output 'SKIPPED lean: the Lean recipes are POSIX shell (CI enforces them on Linux)'" } else { "just _lean" } }}

# The POSIX half of `lean`: `lean-gate`, or a SKIPPED line naming the CI job that runs it when no `lake` is on PATH.
[private]
_lean:
    #!/bin/sh
    set -eu
    if ! command -v lake > /dev/null 2>&1; then
        echo 'SKIPPED lean: no lake on PATH (install elan; the lean job of CI runs `just lean-gate`, which never skips)'
        exit 0
    fi
    just lean-gate

# Build and audit the proofs, regenerate their vectors, and run the vector tests.
# The opt-in cfg keeps proof data out of packaged crates; mutation recipes also set it.
lean-gate:
    #!/bin/sh
    set -eu
    just lean-audit
    (cd proofs/lean && lake env leanchecker Jlreq)
    cargo run --quiet -p xtask -- lean --audit target/lean/audit.tsv
    cargo run --quiet -p xtask -- native-sum
    just lean-vectors-check
    RUSTFLAGS="${RUSTFLAGS:-} --cfg jlreq_lean_vectors" cargo clippy --target-dir target/lean-vectors -p jlreq-core -p jlreq --lib --tests -- -D warnings
    RUSTFLAGS="${RUSTFLAGS:-} --cfg jlreq_lean_vectors" cargo nextest run --target-dir target/lean-vectors -p jlreq-core -p jlreq --lib lean_

# Refine the actual allocator sums, ceiling comparison, and conditional level transition through source-derived typed Lean expressions.
native-sum:
    cargo run --quiet -p xtask -- native-sum

# The report is one line for each exported theorem, four columns separated by tabs: its name, the axioms it rests on, its type as the kernel holds it, and its witnesses; it is what `xtask lean` holds proofs/lean/THEOREMS.toml to.
# The audit exits 1 when any declaration of the library rests on an axiom other than propext, Classical.choice and Quot.sound, or an exported theorem's conclusion binds a hypothesis no witness applies, and names each on standard error.
#
# Build the Lean library and both executables, and write the axiom audit's report to target/lean/audit.tsv.
lean-audit: _target-dir
    cd proofs/lean && lake build
    mkdir -p target/lean
    cd proofs/lean && lake exe jlreq-audit > ../../target/lean/audit.tsv
    cat target/lean/audit.tsv

# Each file is named for the Rust function whose model it evaluates, and a test beside that function reads it (proofs/lean/README.md).
#
# Evaluate the proved models over their fixed inputs and write the vectors into proofs/lean/vectors, where they are committed.
lean-vectors:
    cd proofs/lean && lake exe jlreq-oracle vectors

# This is the gate; `just lean-vectors` is the writer.
#
# Write the vectors again under target/lean/vectors and require the committed ones to be the same files, byte for byte.
lean-vectors-check: _target-dir
    rm -rf target/lean/vectors
    cd proofs/lean && lake exe jlreq-oracle ../../target/lean/vectors
    diff -r proofs/lean/vectors target/lean/vectors

# proofs/lean-canary holds one theorem proved with `sorry`, one proved with `native_decide`, and one whose conclusion holds a hypothesis of its own, and nothing else shows that the audit can fail: an audit that passed everything would pass `lean` as well.
# The canary builds into target/lean-canary, and the audit reads it from there.
#
# Build the audit's canary and require the audit to reject each of its three theorems, each for its own reason; skips loudly without `lake`.
lean-selftest:
    {{ if os() == "windows" { "Write-Output 'SKIPPED lean-selftest: the Lean recipes are POSIX shell (CI enforces them on Linux)'" } else { "just _lean-selftest" } }}

# The POSIX half of `lean-selftest`: `lean-selftest-gate`, or a SKIPPED line naming the CI job that runs it when no `lake` is on PATH.
[private]
_lean-selftest:
    #!/bin/sh
    set -eu
    if ! command -v lake > /dev/null 2>&1; then
        echo 'SKIPPED lean-selftest: no lake on PATH (install elan; the lean job of CI runs `just lean-selftest-gate`, which never skips)'
        exit 0
    fi
    just lean-selftest-gate

# Like `lean-gate`, it has no SKIPPED branch, so the lean job of CI fails it on a runner without `lake`.
#
# Every step of `lean-selftest`, failing rather than skipping where there is no `lake`: the recipe the lean job of CI runs.
lean-selftest-gate: _target-dir
    #!/bin/sh
    set -eu
    (cd proofs/lean-canary && lake build)
    (cd proofs/lean && lake build jlreq-audit)
    status=0
    (cd proofs/lean && LEAN_PATH={{ quote(justfile_directory() / "target/lean-canary/lib/lean") }} lake exe jlreq-audit Canary) > target/lean-canary/audit.tsv 2> target/lean-canary/audit.err || status=$?
    cat target/lean-canary/audit.err
    if [ "$status" -ne 1 ]; then
        echo "lean-selftest: the audit exited $status over the canary, where a rejection exits 1" >&2
        exit 1
    fi
    grep -qx 'jlreq-audit: REJECT Canary.unfinished: sorryAx (an unfinished proof)' target/lean-canary/audit.err || { echo 'lean-selftest: the audit did not reject the theorem proved with sorry' >&2; exit 1; }
    grep -q '^jlreq-audit: REJECT Canary.compiled: Canary.compiled._native.native_decide.* (trust in compiled code)$' target/lean-canary/audit.err || { echo 'lean-selftest: the audit did not reject the theorem proved with native_decide' >&2; exit 1; }
    grep -qx 'jlreq-audit: REJECT Canary.hypothetical: a hypothesis inside its conclusion (no witness shows it can hold)' target/lean-canary/audit.err || { echo 'lean-selftest: the audit did not reject the theorem with a hypothesis inside its conclusion' >&2; exit 1; }
    echo 'lean-selftest: the audit rejects the canary theorem proved with sorry, the one proved with native_decide and the one with a hypothesis inside its conclusion'

# The comments already in the tree are counted file by file in docs/comment-debt.toml, where a count may fall and never rise, and `cargo run -p xtask -- comments --bless` writes the lower counts (docs/design/comments.md).
#
# Hold every source file to its documentation, its SPDX header and the directives a tool reads.
comments:
    cargo run --quiet -p xtask -- comments

# Spell-check the repository.
typos:
    typos

# The rules are committed.toml's, which the commit-msg hook holds a message to as it is written; this holds commits already made to them, so one made without the hook, or past it, is caught before it merges.
# The range is every commit `head` has and `base` does not, counted from the commit the two share: by default a branch's own commits against `origin/main`, and in CI's `committed` job a pull request's own against its base branch.
# A merge commit is held to the same rules, so a branch brought up to date by merging `main` into it fails here where one rebased onto `main` passes.
# Given no base, as the job is on a push, a merge group or a manual run, there is no range to read, and this says SKIPPED and succeeds.
#
# Check the message of every commit a branch adds against the Conventional Commits rules.
committed base="origin/main" head="HEAD":
    {{ if base == "" { "echo 'SKIPPED committed: no base, so no range of commits to check (CI names the base branch on a pull request)'" } else { "committed " + quote(base + ".." + head) } }}

# Check dependency advisories, bans, licenses, and sources.
deny:
    cargo deny --all-features check advisories bans licenses sources

# Reject unused, misplaced, and unlinked Cargo dependencies or source files.
shear:
    cargo shear --deny-warnings

# Check REUSE/SPDX compliance.
reuse:
    uvx --with charset-normalizer==3.4.9 reuse==6.2.0 --no-multiprocessing lint

# Validate GitHub Actions workflows.
actionlint:
    actionlint -color

# Validate every repository-owned shell entry point, including release packaging, the census driver and the pre-push hook, which is the one written for bash rather than POSIX sh.
# Scripts are listed explicitly: the Windows fallback shell does not expand globs, and an unlisted new script failing the gate loudly beats a glob skipping it silently.
shellcheck:
    shellcheck engines/census-all.sh scripts/check-semver.sh scripts/finalize-release.sh scripts/install-rust-mutants.sh scripts/package-binaries.sh scripts/pre-push-check.sh scripts/verify-crates.sh scripts/verify-release-state.sh

# Reject high-severity GitHub Actions and Dependabot security findings without
# granting the auditor network or repository credentials.
zizmor:
    zizmor --offline --persona regular --min-severity high .

# Verify each workspace crate at its own declared MSRV (facade 1.88, core 1.85).
# Lints are capped at warnings here: an older compiler's lints are not the ones this workspace answers to, `lint` holds the pinned toolchain's, and a lint `[workspace.lints]` denies must not turn a finding only an old release makes into a failure of a job that asks whether the crates compile (the note on `-D warnings` in .github/workflows/ci.yml).
msrv $RUSTFLAGS="--cap-lints=warn":
    cargo msrv verify --path crates/jlreq
    cargo msrv verify --path crates/jlreq-core
    cargo msrv verify --path crates/jlreq-conformance
    cargo msrv verify --path xtask

[private]
_mutation-install:
    sh scripts/install-rust-mutants.sh

mutation-setup: _mutation-install
    cargo fetch --locked

[private]
_mutants package shard="" run="":
    RUSTFLAGS="${RUSTFLAGS:-} --cfg jlreq_lean_vectors" rust-mutants run --package {{ quote(package) }} {{ if shard == "" { "" } else { "--shard " + quote(shard) } }} {{ if run == "" { "" } else { "--run-id " + quote(run) } }}

[private]
_mutants-smoke package base shard="" run="":
    RUSTFLAGS="${RUSTFLAGS:-} --cfg jlreq_lean_vectors" rust-mutants run --package {{ quote(package) }} --changed-from {{ quote(base) }} {{ if shard == "" { "" } else { "--shard " + quote(shard) } }} {{ if run == "" { "" } else { "--run-id " + quote(run) } }}

mutants:
    just _mutants jlreq
    just _mutants jlreq-core
    just _mutants jlreq-conformance

mutants-smoke base:
    just _mutants-smoke jlreq {{ quote(base) }}
    just _mutants-smoke jlreq-core {{ quote(base) }}
    just _mutants-smoke jlreq-conformance {{ quote(base) }}

mutants-merge runs output="mutation-report.json":
    rust-mutants merge --runs {{ quote(runs) }} --output {{ quote(output) }}

# The panicking index and slice budget. `clippy::indexing_slicing` is deliberately not
# enabled -- every site in the layout core is bounded by construction, and rewriting one as
# `.get(..)` with a fallback would put a default value where a cluster belongs and produce a
# wrong layout no diagnostic reports, instead of an abort a caller can see. The count is
# held instead, so the next site is a decision somebody makes rather than one that arrives
# unannounced. `--bless` raises the budget; read the diff first.
panics:
    cargo run --quiet -p xtask -- panics

# Run with `--list` to print every finding, `--bless` to lower the ledger to what the tree holds, or `--introduce <kind>` to record the debt of a kind on the change that enforces it.
# Refuse the Rust shapes docs/design/strictness.md catalogues, and hold the debt each enforced kind still has to docs/strictness/lints.toml and its total to xtask/ceilings/lints.txt.
lints:
    cargo run --quiet -p xtask -- lints

# Build the independent OCaml reference engine (engines/ocaml/README.md).
# The engines are outside the Cargo workspace, so the recipes below are the only things that build, test or run them.
# They are POSIX shell scripts; `conform-engines` is the one `just ci` calls and the one that knows about Windows.
#
# Every engine is described by its engines/<engine>/engine.toml, which names the recipes of its own that build, test, gate and census it (docs/generated/engines.md).
# `_engine-milestone`, `census-engine`, `conform-engines` and `census-all` read those manifests rather than naming the engines, so another engine joins by adding its directory and those recipes of its own, and none of these four changes.
#
# Dune creates DUNE_BUILD_DIR itself but refuses to create its parent, so a clean checkout
# with no `target/` yet (CI, before any cargo build has made one) fails before dune gets a
# chance to build anything. Creating it first makes this recipe work on its own.
ocaml-build: _target-dir
    mkdir -p {{DUNE_BUILD_DIR}}
    dune build engines/ocaml

# Build the OCaml engine and run its own unit tests: the startup census of the
# specification tables, and the cross-check of the English transcription against the
# Japanese one this engine reads.
ocaml-test: ocaml-build
    dune runtest engines/ocaml

# Run the whole built-in suite against the OCaml engine. Before milestone M9 this is
# expected to report differences and exit 1 — a wrong answer is what the engine is still
# being written to fix. Exit 2 is different and is a real failure: it means the transport,
# the JSON or the specification tables are broken. `ocaml-gate` is what gates a merge, and
# at M9 it becomes this recipe by construction.
conform-ocaml: ocaml-build
    cargo run --quiet -p jlreq-conformance -- run {{ocaml_engine}}

# Run the cases of milestones M1 through M<m> against the OCaml engine: everything the
# engine claims to answer bit for bit, and nothing it does not. `m` is `0` until M1 lands,
# where no case is claimed yet and the unit tests are the whole gate.
ocaml-milestone m: ocaml-test
    just _engine-milestone ocaml {{ quote(m) }}

# The engine gate CI runs, and the one place that says how much of the suite the engine is
# held to today. engines/ocaml/milestones/CURRENT names that milestone, so advancing it is
# one digit in one file, reviewed in the pull request that earns it, and no workflow has to
# be edited to keep up.
ocaml-gate:
    just ocaml-milestone "$(sed -e 's/#.*$//' -e '/^[[:space:]]*$/d' engines/ocaml/milestones/CURRENT)"

# Build the independent Racket reference engine (engines/racket/README.md).
#
# `raco make` compiles the module graph to bytecode and `raco exe` embeds it in an
# executable. The specification tables are pasted into the bytecode at compile time
# rather than opened at run time (engines/racket/embed.rkt), so the result is the
# argument-free, path-free executable docs/design/conformance.md's runner contract
# requires — `raco distribute` is deliberately not in the chain, because there is no
# runtime-path file left for it to gather.
build-engine-racket:
    mkdir -p engines/racket/bin
    raco make engines/racket/main.rkt
    raco exe -o {{racket_engine}} engines/racket/main.rkt

# Build the Racket engine and run its own unit tests: the integer contract, the TSV reader, the envelope, the startup census of the specification tables, and the cross-check of the Japanese transcription against the English one this engine reads.
# The executable is built first, as `ocaml-test` builds the OCaml one, so that this is the one recipe engines/racket/engine.toml names for both.
#
# The tests directory and not the whole engine: `raco test` on a directory runs every
# module it finds, and running `main.rkt` means starting the NDJSON loop on this
# terminal's stdin.
test-engine-racket: build-engine-racket
    raco test engines/racket/tests
    raco test -s native engines/racket/tests/test-western-ruby.rkt
    raco test -s native engines/racket/tests/test-character-tabs.rkt
    raco test -s native engines/racket/tests/test-annotation-priority.rkt

# Run the whole built-in suite against the Racket engine. Before milestone M9 this is
# expected to report differences and exit 1 — a wrong answer is what the engine is still
# being written to fix. Exit 2 is different and is a real failure: it means the transport,
# the JSON or the specification tables are broken. `racket-gate` is what gates a merge,
# and at M9 it becomes this recipe by construction.
conform-racket: build-engine-racket
    cargo run --quiet -p jlreq-conformance -- run {{racket_engine}}

# Run the cases of milestones M1 through M<m> against the Racket engine: everything the
# engine claims to answer bit for bit, and nothing it does not. `m` is `0` until M1 lands,
# where no case is claimed yet and the unit tests are the whole gate.
racket-milestone m: test-engine-racket
    just _engine-milestone racket {{ quote(m) }}

# The Racket engine gate CI runs, and the one place that says how much of the suite that
# engine is held to today. engines/racket/milestones/CURRENT names that milestone, so
# advancing it is one digit in one file, reviewed in the pull request that earns it, and
# no workflow has to be edited to keep up.
racket-gate:
    just racket-milestone "$(sed -e 's/#.*$//' -e '/^[[:space:]]*$/d' engines/racket/milestones/CURRENT)"

# Prove the actual Haskell classifier and tab gap with broken-source negative controls.
haskell-proof:
    {{ if os() == "windows" { "Write-Output 'SKIPPED haskell-proof: the required Lean CI job enforces the pinned GHC and Lean source proof'" } else { "cargo run --quiet -p xtask -- haskell-proof" } }}

# Prove the native OCaml and Racket tab reservation fragments with the pinned Lean kernel.
reference-tab-proof:
    {{ if os() == "windows" { "Write-Output 'SKIPPED reference-tab-proof: the required reference proof CI job enforces the pinned native compilers and Lean'" } else { "cargo run --quiet -p xtask -- reference-tab-proof" } }}

# Build the independent Haskell reference using only the compiler's bundled packages.
haskell-build: _target-dir
    mkdir -p target/haskell/engine
    ghc --make -O1 -Wall -Wcompat -Werror -Wincomplete-uni-patterns -Wincomplete-record-updates -Wmissing-export-lists -odir target/haskell/engine -hidir target/haskell/engine -iengines/haskell/src -o {{haskell_engine}} engines/haskell/app/Main.hs

# Compile and run the Haskell protocol, specification, and layout checks.
haskell-test: haskell-build
    mkdir -p target/haskell/test
    ghc --make -O1 -Wall -Wcompat -Werror -Wincomplete-uni-patterns -Wincomplete-record-updates -Wmissing-export-lists -odir target/haskell/test -hidir target/haskell/test -iengines/haskell/src -iengines/haskell/test -o target/haskell/jlreq-haskell-tests engines/haskell/test/Main.hs
    target/haskell/jlreq-haskell-tests {{haskell_engine}}

# Run the complete public protocol suite against the independent Haskell engine.
conform-haskell: haskell-build
    cargo run --quiet -p jlreq-conformance -- run {{haskell_engine}}

# Require the cumulative Haskell milestone cases after the engine's own tests.
haskell-milestone m: haskell-test
    just _engine-milestone haskell {{ quote(m) }}

# Run the Haskell milestone this engine claims.
haskell-gate:
    just haskell-milestone "$(sed -e 's/#.*$//' -e '/^[[:space:]]*$/d' engines/haskell/milestones/CURRENT)"

# Compare one census against the independent Haskell engine.
census-haskell kind:
    just census-engine haskell {{ quote(kind) }}

# One value engines/<engine>/engine.toml states.
# `xtask engines` and `xtask repository` hold every manifest to one `key = "value"` to a line and nothing else, which is the form this reads, so the two readers read the same file the same way.
[private]
_manifest engine key:
    @sed -n 's/^{{ key }} = "\(.*\)"$/\1/p' engines/{{ engine }}/engine.toml | grep . || { echo "engines/{{ engine }}/engine.toml states no {{ key }}" >&2; exit 1; }

# Run the cases of milestones M1 through M<m> against one engine, at the executable its manifest names.
# The body of every `<engine>-milestone`, which builds and tests the engine first.
# The milestone files partition the suite, so the selection must find exactly as many cases as it named — an identifier matching nothing (a typo, or a case renamed in the suite) would otherwise shrink the gate without saying so.
# The selection is written under target/<engine>-milestone/, and nothing reads it but the run that just wrote it.
[private]
_engine-milestone engine m: _target-dir
    #!/bin/sh
    set -eu
    engine={{ quote(engine) }}
    milestone={{ quote(m) }}
    case $milestone in
        '' | *[!0-9]*) echo "a milestone is a number, and $milestone is not one" >&2; exit 2 ;;
    esac
    if [ "$milestone" -eq 0 ]; then
        echo 'milestone 0: no conformance case is claimed yet'
        exit 0
    fi
    executable=$(just _manifest "$engine" executable)
    directory=target/$engine-milestone
    mkdir -p "$directory"
    : > "$directory/ids.txt"
    i=1
    while [ "$i" -le "$milestone" ]; do
        sed -e 's/#.*$//' -e 's/[[:space:]]*$//' -e '/^$/d' -e 's|.*|"id":"&",|' "engines/$engine/milestones/M$i.ids" >> "$directory/ids.txt"
        i=$((i + 1))
    done
    grep -F -f "$directory/ids.txt" crates/jlreq-conformance/suite.ndjson > "$directory/suite.ndjson"
    test "$(wc -l < "$directory/ids.txt")" -eq "$(wc -l < "$directory/suite.ndjson")" || { echo "a milestone identifier names no case in the built-in suite" >&2; exit 1; }
    cargo run --quiet -p jlreq-conformance -- run "$executable" "$directory/suite.ndjson"

# Every engine's gate as `just ci` runs them, one for each engines/<engine>/engine.toml.
# None is a hard dependency on its toolchain: a developer working on the Rust side has no opam switch and no Racket, and a local gate that fails for that reason is a gate that gets routed around.
# Each skip is loud, and names the required CI job that actually enforces the gate.
# On Windows every engine is skipped, loudly too: the engine recipes are POSIX shell, and the jobs that enforce them run on Linux.
#
# Run every engine's gate, or say loudly which ones this machine cannot.
conform-engines:
    {{ if os() == "windows" { "Get-ChildItem engines/*/engine.toml | ForEach-Object { Write-Output ('SKIPPED ' + $_.Directory.Name + ': the engine recipes are POSIX shell (CI enforces them on Linux)') }" } else { "just _conform-engines" } }}

# The POSIX half of `conform-engines`: each manifest's gate, or a SKIPPED line naming its CI job when the command its manifest names as the toolchain is not on PATH.
[private]
_conform-engines:
    #!/bin/sh
    set -eu
    for manifest in engines/*/engine.toml; do
        engine=${manifest#engines/}
        engine=${engine%/engine.toml}
        toolchain=$(just _manifest "$engine" toolchain)
        gate=$(just _manifest "$engine" gate)
        job=$(just _manifest "$engine" ci_job)
        if command -v "$toolchain" > /dev/null 2>&1; then
            just "$gate"
        else
            echo "SKIPPED $job: no $toolchain on PATH (CI enforces it)"
        fi
    done

# Explain one conformance case's difference field by field, which `DIFF <case-id>` does
# not. The comparison is structural, so a key order is never reported and a missing key
# always is; the reference side is the suite's own `expected`, or `--rust` for the Rust
# sample engine's live answer on the same request.
#
#   just diffcase quick-start/two-lines
#   just diffcase quick-start/two-lines --rust
#   lines[1].clusters[0].inline: expected 0, got 250
#
# POSIX shell only, like every recipe in this block.
#
# Explain one case's difference by JSON path; exits 1 when the answers differ.
diffcase case *arguments: ocaml-build
    cargo build --quiet -p jlreq-conformance --bins
    {{diffcase_probe}} {{case}} --engine {{ocaml_engine}} --reference {{sample_engine}} --suite crates/jlreq-conformance/suite.ndjson {{arguments}}

# The Rust sample engine every census and probe compares against, where `sample_engine` says.
# `xtask engines --census-args` names this recipe as the one that builds it.
[private]
_sample-engine:
    cargo build --quiet -p jlreq-conformance --bins

# Generate one synthetic census, run it through the Rust sample engine and one reference engine, and report how many answers disagree.
# `engine` is a directory under engines/, and its manifest names the recipe that builds it and the executable that answers.
# `kind` is one of the names the probe's own `kinds` subcommand prints; the registry behind it is `kinds` in `engines/ocaml/probe/census.ml` and nothing else knows the list, which is why this comment does not repeat it.
#
#   just census-engine racket spacing
#   census spacing against racket: 3174 request(s), 0 differing response(s) -- target/census/spacing.racket.diff
#
# The generator and the canonicalizer are `engines/ocaml/probe/census.ml` whichever engine is asked, reused rather than reimplemented: a census is a stream of requests and a normalizer for the answers, neither of which is an implementation of JLReq, so writing a second one would test two probes against each other instead of two engines.
# The independence rule is about the layout logic (docs/design/conformance.md), and this borrows none of it — which is why this recipe needs the OCaml toolchain whichever engine it asks.
#
# The two answer streams are canonicalized before `diff` sees them, because the engines write the same object with different key orders -- the Rust side's serde_json sorts the keys, the OCaml side writes `lines` before `diagnostics` -- and a raw textual diff would report every line as different.
# Canonicalization parses arbitrary protocol JSON, so an in-band `refusal` is compared by the same path rather than being mistaken for a missing layout.
# `diff` compares the Rust answer against the engine's, so a `<` line is what was expected and a `>` line is what the engine said.
#
# Generate one synthetic class-pair census and diff one engine's answers against the Rust ones.
census-engine engine kind: ocaml-build _sample-engine
    #!/bin/sh
    set -eu
    engine={{ quote(engine) }}
    kind={{ quote(kind) }}
    build=$(just _manifest "$engine" build)
    executable=$(just _manifest "$engine" executable)
    just "$build"
    mkdir -p {{ census_dir }}
    requests={{ census_dir }}/$kind.requests.ndjson
    {{ census_probe }} generate "$kind" > "$requests"
    "$executable" < "$requests" > "{{ census_dir }}/$kind.$engine.raw"
    {{ sample_engine }} < "$requests" > "{{ census_dir }}/$kind.rust.raw"
    {{ census_probe }} normalize < "{{ census_dir }}/$kind.$engine.raw" > "{{ census_dir }}/$kind.$engine.ndjson"
    {{ census_probe }} normalize < "{{ census_dir }}/$kind.rust.raw" > "{{ census_dir }}/$kind.rust.ndjson"
    diff "{{ census_dir }}/$kind.rust.ndjson" "{{ census_dir }}/$kind.$engine.ndjson" > "{{ census_dir }}/$kind.$engine.diff" || true
    echo "census $kind against $engine: $(wc -l < "$requests" | tr -d ' ') request(s), $(grep -c '^<' "{{ census_dir }}/$kind.$engine.diff" || true) differing response(s) -- {{ census_dir }}/$kind.$engine.diff"

# `census-engine` against the OCaml engine, under the name every document that quotes a census uses.
#
#   just census spacing
#   census spacing against ocaml: 3174 request(s), 0 differing response(s) -- target/census/spacing.ocaml.diff
#
# Generate one synthetic class-pair census and diff the OCaml engine's answers against the Rust ones.
census kind:
    just census-engine ocaml {{ quote(kind) }}

# The choice is made out of Appendix A alone: fewest classes listing the key first, then a
# single scalar over a sequence, then an empty Remarks cell, then document order.
#
# Print the representative code point a census addresses each character class by, as TSV.
census-classes: ocaml-build
    {{census_probe}} classes

# `census-engine` against the Racket engine.
#
#   just census-racket spacing
#   census spacing against racket: 3174 request(s), 0 differing response(s) -- target/census/spacing.racket.diff
#
# Generate one synthetic class-pair census and diff the Racket engine's answers against the Rust ones.
census-racket kind:
    just census-engine racket {{ quote(kind) }}

# Run every census in the generator registry through the Rust sample engine and every reference engine whose milestones/CURRENT claims the whole suite.
# `xtask engines --census-args` writes them to target/census/engines.txt, one to a line after the recipe that builds and tests it, the Rust sample engine first as the reference.
# engines/census-all.sh takes each of them as LABEL=EXECUTABLE in that order, and keeps an engine's answers under target/census/ by its label, lower-cased.
# It compares every engine pair and verifies the generated summary.
# The summary has one column for each pair, in the order the engines are named, so its header is derived from the engines rather than written for a number of them.
# Any difference is fatal.
#
# Compare every complete engine with every other at every generated census request.
census-all: ocaml-build _target-dir
    mkdir -p {{census_dir}}
    cargo run --quiet -p xtask -- engines --census-args {{census_dir}}/engines.txt
    while read -r recipe _; do just "$recipe" < /dev/null || exit 1; done < {{census_dir}}/engines.txt
    sh engines/census-all.sh {{census_probe}} {{census_summary}} $(cut -d ' ' -f 2 {{census_dir}}/engines.txt)

# The gates that hold the design itself, all of them reading the tree and none of them needing the network (ARCHITECTURE.md, "Mechanical enforcement").
design: purity placeholder api direction derive-check generate-check attest conform vocabulary repository facts engines-check comments panics lints
    @echo "design gates passed"

# Fast deterministic checks used during the edit/commit loop.
check: fmt-check toml-check typos lint design shear reuse shellcheck actionlint zizmor
    @echo "fast local checks passed"

# Every practical CI gate available on a developer machine.
ci: fmt-check toml-check typos lint feature-matrix test-ci verify doc examples package no-std wasm wasm-run fuzz-clippy fuzz-check coverage design kani smt smt-selftest miri-check lean lean-selftest haskell-proof reference-tab-proof semver deny shear reuse shellcheck actionlint zizmor msrv conform-engines
    @echo "local CI passed"

# Release acceptance performs no publication, tag, GitHub Release, or external settings
# change. It intentionally requires a clean tracked tree so generated and packaged output
# is reproducible from the candidate commit.
release-check:
    test -z "$(git status --porcelain --untracked-files=no)" || { echo "release-check requires a clean tracked tree" >&2; exit 1; }
    just ci
    just publish-dry-run
    just census-all
    just mutants
    sh scripts/verify-release-state.sh
