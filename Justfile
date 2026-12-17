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
# mise.toml pins the Racket release for local checks.
# The manual release workflow installs the same version and the build collections.
racket_engine := "engines" / "racket/bin/jlreq-engine-racket"

document_peers := "$PWD/" + haskell_engine + ":$PWD/" + ocaml_engine + ":$PWD/" + racket_engine

# The OCaml probes explain individual differences and generate census requests.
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

# Kani unpacks its bundle under the release that mise.toml and release-check.yml pin.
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
    cargo run --quiet -p xtask -- strict-clippy {{ arguments }}

# The nested Nextest process builds xtask with a different dependency set on Arm.
# Cargo also gives coverage tests a separate target directory.
# Finish compilation before the fixture starts its ten-second readiness timer.
[private]
_nextest-leak-fixture:
    cargo test --locked -p xtask --test nextest_leaks --no-run

# Run the workspace suite. Nextest runs ordinary harnessed tests process-per-test. Cargo
# separately runs the harness-free synthetic transport executable and doctests, neither of
# which nextest currently executes.
test: _nextest-leak-fixture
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
test-ci: _nextest-leak-fixture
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
    cargo package -p jlreq-core --locked {{ package_dirty }}
    cargo package -p jlreq --locked {{ package_dirty }} --offline --config .cargo/initial-release-patch.toml
    cargo package -p jlreq-conformance --locked {{ package_dirty }} --offline --config .cargo/initial-release-patch.toml
    sh scripts/verify-crates.sh

# Ask Cargo to execute its complete crates.io publication preflight while retaining the
# upload locally. The patch validates jlreq and jlreq-conformance before their first
# dependencies have appeared in the index; published metadata still carries only version 0.1.0.
publish-dry-run:
    cargo publish --dry-run --locked {{ package_dirty }} -p jlreq-core
    cargo publish --dry-run --locked {{ package_dirty }} -p jlreq --config .cargo/initial-release-patch.toml
    cargo publish --dry-run --locked {{ package_dirty }} -p jlreq-conformance --config .cargo/initial-release-patch.toml

# Compile no-default, every individual feature, and representative feature pairs.
feature-matrix:
    cargo hack check --workspace --all-targets --each-feature
    cargo hack check {{ core_crates }} --feature-powerset --depth 2

# Prove that the layout core remains no_std. This is the mechanical half of
# docs/adr/0001; `just purity` is the declarative half.
no-std:
    rustup target add thumbv7em-none-eabi
    cargo build {{ core_crates }} --target thumbv7em-none-eabi --no-default-features

# Prove the core builds for the browser, which no font- or IO-coupled layout
# engine can do (docs/adr/0003).
wasm:
    rustup target add wasm32-unknown-unknown
    cargo check {{ core_crates }} --target wasm32-unknown-unknown --no-default-features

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
        cargo test {{ core_crates }} --target wasm32-wasip1 --all-features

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
    mkdir -p target/fuzz-corpus/{{ target }}
    {{ if target =~ "^(rust_source|workflow)$" { "cp fuzz/corpus/" + target + "/* target/fuzz-corpus/" + target + "/" } else { "cp fuzz/seeds/" + target + "/* target/fuzz-corpus/" + target + "/" } }}
    cargo +nightly fuzz run {{ target }} target/fuzz-corpus/{{ target }} --fuzz-dir fuzz {{ if os() == "linux" { "--target x86_64-unknown-linux-gnu" } else { "" } }} -- -max_total_time={{ seconds }} -timeout=10

[private]
_fuzz-target-linux target seconds:
    just _fuzz-target {{ target }} {{ seconds }}

# The extended manual run gives each target 15 minutes.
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
coverage: _nextest-leak-fixture
    cargo llvm-cov -p jlreq-core --all-features --ignore-filename-regex '(/src/generated/|/tests/)' --fail-under-lines 90 --fail-under-regions 85 --summary-only
    cargo llvm-cov -p jlreq --all-features --exclude-from-report jlreq-core --ignore-filename-regex '(/tests/)' --fail-under-lines 90 --fail-under-regions 85 --summary-only
    cargo llvm-cov -p jlreq-conformance --all-features --exclude-from-report jlreq-core --ignore-filename-regex '(/tests/)' --failure-mode all --fail-under-lines 90 --fail-under-regions 85 --summary-only
    # `xtask` is thirty thousand lines of gate, and a gate with an untested branch is a gate
    # that can pass by not running. Its threshold is lower than a product's because it is
    # allowed to have argument plumbing and error rendering a product would not, and it is
    # set at today's measurement rather than below it: the only direction it may move is up.
    cargo llvm-cov clean --workspace
    cargo llvm-cov --locked -p xtask --no-report
    cargo llvm-cov --locked -p xtask --lib --no-report -- --ignored --test-threads=1 --nocapture lean::tests:: haskell_proof::tests:: reference_tab_proof::tests::
    cargo llvm-cov report -p xtask --ignore-filename-regex '(/tests/)' --fail-under-lines 82 --fail-under-regions 83 --summary-only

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
    mkdir -p target/fuzz-corpus/{{ target }}
    {{ if target =~ "^(rust_source|workflow)$" { "cp fuzz/corpus/" + target + "/* target/fuzz-corpus/" + target + "/" } else { "cp fuzz/seeds/" + target + "/* target/fuzz-corpus/" + target + "/" } }}
    cargo +nightly fuzz cmin {{ target }} target/fuzz-corpus/{{ target }}

# Report what a fuzz corpus actually reaches, as an HTML line-and-region profile.
#
# A target that has run for hours and reaches one branch is worth knowing about, and nothing
# else in this workspace can say so: `just coverage` measures the tests.
fuzz-coverage target:
    cargo +nightly fuzz coverage {{ target }} target/fuzz-corpus/{{ target }}
    cargo cov -- show target/*/coverage/*/release/{{ target }} \
        --instr-profile=fuzz/coverage/{{ target }}/coverage.profdata \
        --format=html --output-dir=target/fuzz-coverage/{{ target }} \
        --ignore-filename-regex='(/rustc/|/.cargo/registry/)'

# Replay one recorded input against its target, which is what a crash artifact is for.
#
# `cargo fuzz fmt` prints the input as the target itself decoded it, so a reproduction can
# be read before it is run.
fuzz-replay target input:
    cargo +nightly fuzz fmt {{ target }} {{ input }}
    cargo +nightly fuzz run {{ target }} {{ input }}

# Shrink a crashing input to the smallest one that still crashes.
fuzz-tmin target input:
    cargo +nightly fuzz tmin {{ target }} {{ input }}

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

# Check applicable rules and compare every expected response with the Rust engine.
conform: _sample-engine
    cargo run --quiet -p xtask -- conform --check
    cargo nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-conformance -- --exact tests::suite_limits_never_turn_a_prefix_into_a_complete_run
    cargo nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-conformance -- --exact tests::each_suite_field_rejects_a_wrong_json_type
    cargo nextest run --locked --no-tests=fail -p jlreq-conformance --bin jlreq-sample-engine -- --exact tests::invalid_paragraph_values_return_the_first_protocol_error
    cargo run --quiet -p jlreq-conformance -- run --verbose {{ sample_engine }} crates/jlreq-conformance/suite.ndjson

# Check the full finite domains or repeat one rule with its related products.
conform-exhaustive rule="":
    cargo run --quiet -p xtask -- conform --exhaustive {{ quote(rule) }}

# Check all 23 style choices and the priority of the two exclusions.
conform-styles:
    cargo nextest run --release --locked --no-tests=fail -p jlreq-core --lib -- --ignored --exact style::tests::product::every_style_has_the_required_outcome

# Check both transcriptions, punctuation, word spaces, and digit and unit pairs.
conform-tables:
    cargo nextest run --locked --no-tests=fail -p jlreq-core --lib -- --ignored --exact spec::tests::tables::every_lookup_matches_both_transcriptions
    cargo nextest run --release --no-tests=fail -p jlreq-core --test line_end_reduction -- --ignored --exact all_final_dot_pairs
    cargo nextest run --release --no-tests=fail -p jlreq-core --test word_space_adjustment -- --ignored --exact all_two_space_lines
    cargo nextest run --release --no-tests=fail -p jlreq-core --test numeric_unit_breaks -- --ignored --exact all_digit_unit_pairs

# Check the space after each dividing mark at and around a line break.
conform-sentences:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test sentence_spacing -- --ignored --exact all_sentence_boundaries

# Check the first unused stop and the anchor of each field.
conform-tabs:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test tab_fields -- --ignored --exact all_tab_fields

# Check upright, rotated and horizontal runs at each width.
conform-orientation:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test western_orientation -- --ignored --exact all_western_runs

# Check indivisible ruby groups and readings on either side of a split.
conform-ruby:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test group_ruby -- --ignored --exact all_group_positions
    cargo nextest run --no-tests=fail -p jlreq-core --test group_ruby -- --exact no_interior_break_can_split_a_group
    cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::checked_ruby_routes_agree_and_propagate_errors
    cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::ruby::source_tests::serial_readings_require_a_nonempty_base_inside_the_line
    cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::ruby::source_tests::both_roles_keep_the_slots_of_each_source_in_both_modes
    cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::phonetic_overrides_cannot_hide_a_base_outside_the_line
    cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::suppressed_spaces_keep_the_reading_clearance_for_each_ruby_kind
    cargo nextest run --no-tests=fail -p jlreq-core --lib -- --exact pipeline::tests::ruby::joint_duplicate_ruby_shares_clearance_without_losing_attachments
    cargo nextest run --release --no-tests=fail -p jlreq-core --test ruby_runs -- --ignored --exact all_ruby_runs

# Check every measured warichu split and declared furiwake subline in the finite grid.
conform-sublines:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test parallel_sublines -- --ignored --exact all_sublines

# Check the first-line indent and alignment on both sides of a mandatory break.
conform-alignment:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test paragraph_alignment -- --ignored --exact all_indented_lines

# Check every solid or open site in one to seven jidori characters.
conform-jidori:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test jidori_spacing -- --ignored --exact all_jidori_runs

# Check each dot, script and reference mark in both writing modes.
conform-marks:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test annotation_geometry -- --ignored --exact all_annotation_cells

# Check all four stages of inter-character space expansion.
conform-expansion:
    cargo nextest run --release --no-tests=fail -p jlreq-core --test expansion_stages -- --ignored --exact all_expansion_stages

# Compare each measure and document across all six pairs of built engines.
conform-documents:
    JLREQ_DOCUMENT_PEERS="{{ document_peers }}" cargo nextest run --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact wire_measurements_match_all_six_pairs
    JLREQ_DOCUMENT_PEERS="{{ document_peers }}" cargo nextest run --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol wire_document_
    JLREQ_DOCUMENT_PEERS="{{ document_peers }}" cargo nextest run --release --locked --no-tests=fail -p jlreq-conformance --test builtin_protocol -- --ignored --exact wire_document_refuses_a_fitting_paragraph_after_eight_million_inspections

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
# Full verification requires Linux or macOS for Kani.
#
# Prove every Kani harness the source states, and hold what Kani reports to it.
kani:
    cargo run --quiet -p xtask -- kani

# Audit one selected core or tooling proof within fixed cached-container resource limits.
kani-container image harness:
    {{ if os() == "windows" { "Write-Error 'Invoke xtask kani-container directly on Windows; this recipe supports POSIX quoting only.'" } else { "cargo run --quiet -p xtask -- kani-container " + quote(image) + " " + quote(harness) } }}

# Prove and audit the conformance transport's production bounds and completion decisions.
kani-runner:
    {{ if os() == "windows" { "Write-Output 'SKIPPED kani-runner: Kani does not run on Windows'" } else { "cargo test -p xtask --lib kani::tests::conformance_proofs_run_through_the_required_gate -- --ignored --exact --nocapture" } }}

# Kani's first run unpacks its bundle into `kani_bundle` and installs through rustup the nightly toolchain the bundle names in its `rust-toolchain-version`; `cargo kani setup` does both ahead of that run, and a developer needs neither.
# Release acceptance restores the bundle and reinstalls the toolchain named inside it.
# Use Linux or macOS for full verification.
#
# Put in place the Kani bundle and the toolchain `just kani` proves with.
kani-setup:
    {{ if os() == "windows" { "Write-Output 'SKIPPED kani-setup: Kani does not run on Windows'" } else { "if [ -d " + kani_bundle + " ]; then rustup toolchain install \"$(cat " + kani_bundle + "/rust-toolchain-version)\"; else cargo kani setup; fi" } }}

# The Lean theorem layer: proofs/lean/README.md says what it proves and what it trusts, and docs/adr/0038-the-lean-theorem-layer.md why it is shaped this way.
# Elan installs the Lean release in proofs/lean/lean-toolchain on the first run.
# Only the optional shortcuts skip on Windows or when lake is missing.
# Full verification calls lean-gate and lean-selftest-gate directly.
#
# Build, audit and replay the Lean proofs, hold them to THEOREMS.toml, and hold the Rust functions to their vectors; skips loudly without `lake`.
lean:
    {{ if os() == "windows" { "Write-Output 'SKIPPED lean: the Lean recipes are POSIX shell'" } else { "just _lean" } }}

# Only the optional shortcut can skip a missing Lean toolchain.
[private]
_lean:
    #!/bin/sh
    set -eu
    if ! command -v lake > /dev/null 2>&1; then
        echo 'SKIPPED lean: no lake on PATH (install elan for full verification)'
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
    {{ if os() == "windows" { "Write-Output 'SKIPPED lean-selftest: the Lean recipes are POSIX shell'" } else { "just _lean-selftest" } }}

# Only the optional shortcut can skip a missing Lean toolchain.
[private]
_lean-selftest:
    #!/bin/sh
    set -eu
    if ! command -v lake > /dev/null 2>&1; then
        echo 'SKIPPED lean-selftest: no lake on PATH (install elan for full verification)'
        exit 0
    fi
    just lean-selftest-gate

# Require the Lean canary to fail for the intended reason.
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

# Check every commit from the selected base through the branch head.
# Provide an explicit local base in a checkout without origin.
committed base="origin/main" head="HEAD":
    {{ if base == "" { "echo 'SKIPPED committed: no base, so no range of commits to check'" } else { "committed " + quote(base + ".." + head) } }}

# Check dependency advisories, bans, licenses, and sources.
deny:
    cargo run --quiet -p xtask -- deny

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
# Keep compiler-specific warnings on the older target toolchains from failing the compatibility check.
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
# Only the optional conform-engines shortcut can skip a missing toolchain.
#
# Every engine is described by its engines/<engine>/engine.toml, which names the recipes of its own that build, test, gate and census it (docs/generated/engines.md).
# `_engine-milestone`, `census-engine`, `conform-engines` and `census-all` read those manifests rather than naming the engines, so another engine joins by adding its directory and those recipes of its own, and none of these four changes.
#
# Dune creates DUNE_BUILD_DIR itself but refuses to create its parent, so a clean checkout
# with no `target/` yet (CI, before any cargo build has made one) fails before dune gets a
# chance to build anything. Creating it first makes this recipe work on its own.
ocaml-build: _target-dir
    mkdir -p {{ DUNE_BUILD_DIR }}
    dune build engines/ocaml

# Build the OCaml engine and run its own unit tests: the startup census of the
# specification tables, and the cross-check of the English transcription against the
# Japanese one this engine reads.
ocaml-test: ocaml-build
    dune runtest engines/ocaml

# Run the complete shared suite against the OCaml engine.
conform-ocaml: ocaml-build
    cargo run --quiet -p jlreq-conformance -- run {{ ocaml_engine }}

# Test the nonempty cumulative OCaml suite through the selected milestone.
ocaml-milestone m: ocaml-test
    just _engine-milestone ocaml {{ quote(m) }}

# Full verification requires the cumulative suite through the OCaml milestone.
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
    raco exe -o {{ racket_engine }} engines/racket/main.rkt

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

# Run the complete shared suite against the Racket engine.
conform-racket: build-engine-racket
    cargo run --quiet -p jlreq-conformance -- run {{ racket_engine }}

# Test the nonempty cumulative Racket suite through the selected milestone.
racket-milestone m: test-engine-racket
    just _engine-milestone racket {{ quote(m) }}

# Full verification requires the cumulative suite through the Racket milestone.
racket-gate:
    just racket-milestone "$(sed -e 's/#.*$//' -e '/^[[:space:]]*$/d' engines/racket/milestones/CURRENT)"

# Check both JSON guards against the Rust syntax tree.
rust-reader-proof:
    cargo test --locked -p xtask --lib lean::tests::rust_json_rejects_a_different_depth_or_error_order_in_lean -- --ignored --exact --nocapture

# Check the Haskell reader from the first chunk through the last response.
haskell-reader-proof:
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_loop_tests_the_decoded_text_before_answering -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_chunk_reader_preserves_limits_delimiters_and_unused_input -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::record_delivery_checks_outputs_failures_and_termination -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_envelope_checks_the_complete_json_before_its_fields -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_parsers_preserve_json_productions_and_integer_bounds -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_envelope_keeps_each_field_and_dispatches_the_original_body -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_paragraph_checks_the_recorded_lines_and_refusals -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_document_refusal_preserves_each_code_and_offset_test -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_note_rows_keep_their_marks_links_and_first_separator -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_document_checks_use_the_requested_grid_and_exclusive_column_limit -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_page_geometry_tracks_the_two_axes_paragraph_limits_and_running_heads -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_documents_pass_the_selected_measure_through_the_block_readers -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_measurements_check_every_cluster_before_reading_options -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_paragraph_budget_counts_raw_starts_tabs_and_widow_passes -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_line_search_reaches_the_end_from_adjacent_candidates -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_pagination_checks_illustrations_before_composing_blocks -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_table_failures_use_the_last_position_and_local_rank -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_page_edges_check_the_next_body_before_visiting_any_line -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_page_failure_keeps_the_search_inputs_and_the_reached_block -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_table_checks_use_the_first_invalid_registration_and_zero_range -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_note_capacity_checks_both_areas_before_tables_and_preserves_the_line_range -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_note_registration_pairs_each_line_and_report_before_anchor_ordering -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_page_validation_keeps_paragraph_results_before_headings_and_notes -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_paragraph_output_preserves_line_geometry_and_reported_ranges -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_continuous_layout_reverses_each_group_and_the_accumulated_rows -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_preflight_visits_each_body_and_note_before_pagination -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_document_marks_keep_the_earlier_body_and_the_note_kind -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_document_attachments_keep_ordered_groups_and_placement_settings -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_document_notes_keep_the_mode_check_cell_and_measured_body -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_json_writer_checks_each_escape_and_orders_only_object_fields -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_reply_keeps_the_refusal_range_and_envelope_identity -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_splits_use_the_measured_atoms_and_strict_interior -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_math_classes_prefer_literal_keys_and_accept_exactly_two_classes -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_refusals_take_the_least_strictly_internal_break -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_tab_checks_partition_line_signs_at_mandatory_breaks -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_break_checks_distinguish_measured_ends_from_permitted_offsets -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_association_checks_use_both_cursors_and_visit_the_entire_base -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_key_checks_use_each_cluster_and_the_actual_shaped_source -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_settings_preserve_the_question_column_and_override_precedence -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_styles_preserve_the_closed_choices_and_both_kinsoku_exclusions -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_options_preserve_internal_breaks_character_tabs_and_setting_priority -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_constructs_guard_annotation_fields_and_both_ruby_sources -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::renamed_cluster_coverage_uses_scalar_ends_and_the_complete_byte_count -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_object_rows_bind_the_table_rules_and_picture_placement -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_page_folds_preserve_labels_and_the_unplaced_suffix -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib haskell_proof::tests::the_renamed_continuous_result_preserves_the_empty_spread_check -- --ignored --exact --nocapture

# Prove the OCaml byte loop and blank guard with changed limits, delimiters, and whitespace as controls.
ocaml-reader-proof:
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_reader_tests_the_line_consumed_by_the_ocaml_entry_point -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_byte_loop_tracks_the_buffer_and_the_first_excess_byte -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_json_reader_reports_only_the_first_failed_check -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_cursor_checks_every_value_and_decimal_conversion -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_envelope_retains_member_reads_and_metadata_checks -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_paragraph_checks_each_field_and_interprets_the_width -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_refusal_checks_the_reason_and_both_document_offsets -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_note_rows_keep_the_fields_mark_and_both_pending_channels -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_document_checks_compare_the_saved_grid_and_limit_each_column -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_page_geometry_preserves_the_axes_line_limits_and_running_heads -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_documents_pass_the_selected_measure_through_the_block_readers -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_measurements_keep_the_ranges_overrides_and_role_table -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_pagination_rejects_the_first_oversize_illustration_before_blocks -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_table_failures_keep_the_original_identifier_at_the_last_line -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_page_extension_checks_the_immediate_nonempty_body -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_page_failure_uses_the_index_and_source_range_from_the_search -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_table_checks_reject_the_first_inseparable_group_before_search -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_note_depth_uses_the_last_baseline_and_rounds_the_half_line_up -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_note_registration_keeps_anchor_order_and_restores_reports_before_placement -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_page_preparation_checks_the_span_and_retains_both_refusal_endpoints -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_paragraph_output_projects_every_placement_and_line_in_order -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_continuous_layout_preserves_names_refusal_offsets_and_order -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_builders_keep_refusals_and_validate_before_pagination -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_document_marks_use_each_earlier_body_and_full_byte_offset -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_document_attachments_require_valid_marks_weights_and_row_groups -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_document_notes_require_the_band_and_measure_the_complete_source -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_compact_writer_sorts_keys_recursively_and_quotes_bytes -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_paragraph_budget_counts_raw_starts_tabs_and_widow_passes -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_paragraph_replies_catch_only_the_break_and_emit_both_endpoints -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_formula_predicates_take_classes_from_one_measured_scalar -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_math_tokens_use_the_literal_before_the_width_fold -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_refusals_observe_construct_kinds_and_the_minimum_offset -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_tab_checks_consume_measured_signs_between_mandatory_breaks -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_break_checks_count_original_splits_after_nesting_and_uniqueness -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_association_checks_use_the_original_annotation_and_its_boundaries -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_key_checks_preserve_measurements_and_test_the_actual_slice -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_settings_build_every_profile_apply_overrides_and_check_the_result -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_styles_separate_the_profile_from_string_overrides -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_breaks_and_tab_stops_preserve_kinds_positions_and_characters -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_constructs_restrict_each_kind_and_each_run_to_its_source -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_cluster_coverage_uses_the_next_start_and_the_utf8_boundary -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::typed_object_rows_apply_the_fragment_checks_without_consuming_note_state -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_page_folds_keep_the_label_check_and_consume_exactly_the_group -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_continuous_result_requires_an_empty_spread_list -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_typed_symbol_requires_exactly_one_valid_scalar -- --ignored --exact --nocapture

# Check the Racket reader and the hexadecimal digits in Unicode escapes.
racket-reader-proof:
    cargo test --locked -p xtask --lib reference_tab_proof::tests::group_ruby_dispatch_rejects_an_inverted_width_guard -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::line_depth_uses_the_expanded_paragraph_and_maximum -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_reader_consumes_only_the_leading_whitespace_of_the_decoded_line -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_byte_loop_preserves_each_record_and_counter -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_json_reader_rejects_non_hexadecimal_escapes -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_parser_preserves_json_error_priority -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_reader_preserves_json_numbers_and_literal_boundaries -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_envelope_preserves_rule_names_and_metadata_presence -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_paragraph_preserves_the_field_checks_and_line_width -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_refusal_checks_the_exception_and_ordered_endpoints -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_note_fold_checks_its_source_marks_and_pending_links -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_document_checks_use_the_page_geometry_and_exclusive_column_limit -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_page_geometry_preserves_the_axes_boundaries_and_label_exceptions -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_documents_pass_the_selected_measure_through_the_block_readers -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_measurements_retain_cluster_roles_and_request_field_priority -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_pagination_keeps_illustration_bounds_and_refusal_priority -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_table_refusals_scan_the_failed_keys_in_reverse_anchor_order -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_inline_placement_requires_the_next_block_to_supply_text -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_page_failure_reads_the_reached_block_and_the_entire_byte_range -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_table_checks_keep_the_first_refusal_and_shared_search_inputs -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_note_gap_rounds_the_marked_line_up_before_capacity_checks -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_page_preparation_preserves_heading_bounds_and_body_before_notes -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_paragraph_output_binds_geometry_trims_and_diagnostic_tags -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_continuous_layout_tags_every_row_and_discards_the_prefix_on_refusal -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_dispatch_keeps_the_grid_and_requires_nonempty_blocks -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_document_marks_require_distinct_names_and_real_body_clusters -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_document_attachments_preserve_weights_rows_and_repeat_choices -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_document_notes_preserve_references_and_complete_cells -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_writer_preserves_scalar_values_and_uses_decimal_indices -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_replies_preserve_the_raised_refusal_and_original_id -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_paragraph_search_charges_raw_starts_tabs_and_both_attempts -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_paragraphs_check_tabs_and_refusals_before_any_lines -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_math_tokens_accept_only_one_scalar_with_a_matching_listing -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_refusals_keep_the_least_internal_blocked_break -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_tab_checks_count_line_signs_on_measured_clusters -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_break_checks_require_valid_edges_and_count_each_measured_cluster -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_association_checks_keep_the_reading_and_the_base_separate -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_key_checks_use_the_measured_slice_frame_and_full_key -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_settings_read_the_columns_index_the_questions_and_lookup_answers -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_styles_check_permitted_answers_and_both_exclusion_operands -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_options_keep_the_earliest_bad_setting_and_internal_offsets -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_constructs_check_the_document_flag_and_both_ruby_ranges -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::expanded_cluster_coverage_uses_the_last_byte_and_checks_each_utf8_prefix -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_object_rows_check_both_links_and_keep_the_note_channels -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_page_folds_bind_labels_and_each_column_range -- --ignored --exact --nocapture
    cargo test --locked -p xtask --lib reference_tab_proof::tests::the_expanded_continuous_result_checks_spreads_and_row_bindings -- --ignored --exact --nocapture

# Check the Haskell source proofs and reject the changes made by the negative controls.
haskell-proof:
    cargo run --quiet -p xtask -- haskell-proof

# Prove the native OCaml and Racket tab reservation fragments with the pinned Lean kernel.
reference-tab-proof:
    cargo run --quiet -p xtask -- reference-tab-proof

# Build the independent Haskell reference using only the compiler's bundled packages.
haskell-build: _target-dir
    mkdir -p target/haskell/engine
    ghc --make -O1 -Wall -Wcompat -Werror -Wincomplete-uni-patterns -Wincomplete-record-updates -Wmissing-export-lists -odir target/haskell/engine -hidir target/haskell/engine -iengines/haskell/src -o {{ haskell_engine }} engines/haskell/app/Main.hs

# Compile and run the Haskell protocol, specification, and layout checks.
haskell-test: haskell-build
    mkdir -p target/haskell/test
    ghc --make -O1 -Wall -Wcompat -Werror -Wincomplete-uni-patterns -Wincomplete-record-updates -Wmissing-export-lists -odir target/haskell/test -hidir target/haskell/test -iengines/haskell/src -iengines/haskell/test -o target/haskell/jlreq-haskell-tests engines/haskell/test/Main.hs
    target/haskell/jlreq-haskell-tests {{ haskell_engine }}

# Run the complete public protocol suite against the independent Haskell engine.
conform-haskell: haskell-build
    cargo run --quiet -p jlreq-conformance -- run {{ haskell_engine }}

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
        echo 'a required engine suite must select at least one milestone' >&2
        exit 1
    fi
    executable=$(just _manifest "$engine" executable)
    JLREQ_TEST_ENGINE="$PWD/$executable" cargo test --quiet -p jlreq-conformance --test builtin_protocol wire_
    directory=target/$engine-milestone
    mkdir -p "$directory"
    : > "$directory/ids.txt"
    i=1
    while [ "$i" -le "$milestone" ]; do
        sed -e 's/#.*$//' -e 's/[[:space:]]*$//' -e '/^$/d' -e 's|.*|"id":"&",|' "engines/$engine/milestones/M$i.ids" >> "$directory/ids.txt"
        i=$((i + 1))
    done
    test -s "$directory/ids.txt"
    grep -F -f "$directory/ids.txt" crates/jlreq-conformance/suite.ndjson > "$directory/suite.ndjson"
    test "$(wc -l < "$directory/ids.txt")" -eq "$(wc -l < "$directory/suite.ndjson")" || { echo "a milestone identifier names no case in the built-in suite" >&2; exit 1; }
    cargo run --quiet -p jlreq-conformance -- run "$executable" "$directory/suite.ndjson"

# Run each installed reference engine as a convenience during development.
# Both required stages use the named gates directly.
conform-engines:
    {{ if os() == "windows" { "Get-ChildItem engines/*/engine.toml | ForEach-Object { Write-Output ('SKIPPED ' + $_.Directory.Name + ': the engine recipes are POSIX shell') }" } else { "just _conform-engines" } }}

# Report which stage needs a missing toolchain.
[private]
_conform-engines:
    #!/bin/sh
    set -eu
    for manifest in engines/*/engine.toml; do
        engine=${manifest#engines/}
        engine=${engine%/engine.toml}
        toolchain=$(just _manifest "$engine" toolchain)
        gate=$(just _manifest "$engine" gate)
        stage=$(just _manifest "$engine" verification_stage)
        if command -v "$toolchain" > /dev/null 2>&1; then
            just "$gate"
        else
            echo "SKIPPED $gate: no $toolchain on PATH (required by just $stage)"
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
    {{ diffcase_probe }} {{ case }} --engine {{ ocaml_engine }} --reference {{ sample_engine }} --suite crates/jlreq-conformance/suite.ndjson {{ arguments }}

# The Rust sample engine every census and probe compares against, where `sample_engine` says.
# `xtask engines --census-args` names this recipe as the one that builds it.
[private]
_sample-engine:
    cargo build --quiet -p jlreq-conformance --bins

# The selected manifest names the build recipe and executable.
# The OCaml probe supplies the common request stream.
# Compare responses by request ID and retain each mismatch with its first differing field.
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
    cargo run --quiet -p xtask -- census "$requests" "{{ census_dir }}/$kind.rust.raw" "{{ census_dir }}/$kind.$engine.raw" "{{ census_dir }}/$kind.$engine.diff"

# Compare the OCaml engine with the Rust sample engine.
census kind:
    just census-engine ocaml {{ quote(kind) }}

# The choice is made out of Appendix A alone: fewest classes listing the key first, then a
# single scalar over a sequence, then an empty Remarks cell, then document order.
#
# Print the representative code point a census addresses each character class by, as TSV.
census-classes: ocaml-build
    {{ census_probe }} classes

# Compare the Racket engine with the Rust sample engine.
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
    mkdir -p {{ census_dir }}
    cargo run --quiet -p xtask -- engines --census-args {{ census_dir }}/engines.txt
    while read -r recipe _; do just "$recipe" < /dev/null || exit 1; done < {{ census_dir }}/engines.txt
    sh engines/census-all.sh {{ census_probe }} {{ census_summary }} $(cut -d ' ' -f 2 {{ census_dir }}/engines.txt)

# The gates that hold the design itself, all of them reading the tree and none of them needing the network (ARCHITECTURE.md, "Mechanical enforcement").
design: purity placeholder api direction derive-check generate-check attest conform vocabulary repository facts engines-check comments panics lints
    @echo "design gates passed"

# Fast deterministic checks used during the edit/commit loop.
check: fmt-check toml-check typos lint design shear reuse shellcheck actionlint zizmor
    @echo "fast local checks passed"

# The four checks required for each pull request and merge group.
ci: check test-ci deny haskell-gate
    @echo "local CI passed"

# Run the complete verification suite with every reference toolchain present.
local-check: ci feature-matrix verify doc examples package no-std wasm wasm-run fuzz-clippy fuzz-check coverage kani smt smt-selftest miri-check lean-gate lean-selftest-gate haskell-proof rust-reader-proof haskell-reader-proof ocaml-reader-proof racket-reader-proof reference-tab-proof semver msrv ocaml-gate racket-gate census-all conform-documents conform-exhaustive mutants
    @echo "full local checks passed"

# Verify a clean candidate without publishing or tagging it.
release-check:
    test -z "$(git status --porcelain --untracked-files=no)" || { echo "release-check requires a clean tracked tree" >&2; exit 1; }
    just local-check
    just publish-dry-run
    sh scripts/verify-release-state.sh
