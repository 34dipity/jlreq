<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0038: the Lean theorem layer

- Status: accepted
- Date: 2026-09-26

## Context

The layout's correctness rests on arithmetic and on algorithms whose claims are universal.
Halving a length rounds its odd unit one way for every length; a distribution of slack over cells conserves the total for any number of cells; the line-breaking search returns an optimal set of breaks for a paragraph of any length.
The tests witness these claims at the inputs they try, the fuzz targets at the inputs they generate, and the conformance suite and the census at the cases they hold.

Kani proves a property of the Rust code itself for every input a harness admits, and admits only what its unwinding bound reaches.
That is the right tool for a property of one function over its machine integers, and the wrong one for a property that needs induction: a distribution over any number of cells, a search over any number of lines, a reordering that has to be a permutation for any length.
A bound large enough to stand in for "any" is a bound CBMC does not finish, and a bound small enough to finish is a statement about small paragraphs.

A theorem prover states the claim itself, over unbounded integers and lists, and proves it by induction once.
What it proves is a statement about a model, not about the Rust source, so the layer is worth only as much as the tie between the two.

## Decision

`proofs/lean` is a Lean 4 package, outside the Cargo workspace like `fuzz/` and the engines, that defines a model of each piece of arithmetic and each algorithm it covers and proves the theorems that state what the model is.
[Its README](../../proofs/lean/README.md) lists what is proved and what the proofs trust.

**The toolchain is one release and the library is Lean's core.** `proofs/lean/lean-toolchain` pins the Lean release, and `xtask lean` holds it and the canary's pin to the one `xtask/src/lean.rs` names.
There is no Mathlib: its size and its release cadence would make every proof here depend on a dependency the layer does not need for integer arithmetic and lists.
Batteries is added only for a need the README records with its reason.
`xtask lean` refuses a Lake file that requires a package and a manifest that lists one.
Every option a source is elaborated under is set in the Lake file's options table and nowhere else, and the gate holds the four it sets: no automatic implicit arguments, relaxed or not, documentation required, and every warning an error.
The gate allows the Lake file no key but the few a package, its library and its executables need, because a key such as `moreLeanArgs` would hand Lean an option outside that table.
It holds the canary's Lake file to the same form, but for the one option that lets its `sorry` warn rather than fail, and to the build directory the audit reads the canary from, so the self-test cannot come to audit what another build left.

**The trusted base is the kernel and three axioms, held by an allowlist.** `lake exe jlreq-audit` imports the built library, walks every declaration its modules make down to the axioms it rests on with `Lean.collectAxioms`, lists each exported theorem with its axioms, and exits 1 on any axiom outside `propext`, `Classical.choice` and `Quot.sound`.
It is an allowlist because `native_decide` no longer rests on one shared axiom a denylist could name: since Lean deprecated native reduction in the kernel, each proof that uses it gets an axiom of its own name.
`leanchecker`, which ships with the toolchain, replays the library in the kernel.
`proofs/lean-canary` holds a theorem proved with `sorry`, one proved with `native_decide`, and one whose conclusion binds a hypothesis of its own, and `just lean-selftest` requires the audit to reject each, so the audit is shown to be able to fail.
Beside the audit, `xtask lean` refuses in every source the words that would let something else in, so a proof that would fail the audit also fails before it is built: an unfinished proof, a proof that trusts compiled code, an `axiom`, code the kernel does not check or cannot unfold, compiled code standing in for a definition, an option, syntax, a notation, an instance, an attribute or an elaborator of the source's own, a `#` command, and code run while a source is elaborated.
The library performs no input or output; only the audit and the oracle may.

**Statements are frozen.** `proofs/lean/THEOREMS.toml` has one entry for each theorem the library exports: its name, its module, its statement, its type, the definition it is about, the JLReq address or the document under `docs/` it formalizes, a witness, the Rust function it is about and the vectors that tie it to that function.
`xtask lean` holds the entries to the audit's report and to a reading of the sources, each in both directions, so a theorem cannot be exported without an entry, and an entry cannot name a theorem that is not built, including one in a module the library's root does not import.
The statement in the entry is the source's statement with its whitespace made single spaces, and the gate requires the two to be equal.
The text alone does not fix what a statement means, because a notation or an instance in scope changes what the same text elaborates to: a local instance can make `≤` hold of every pair and leave the statement's text as it was.
So the entry freezes the type as well, as the audit prints it from the built library under `pp.all`, with every instance and implicit argument spelled out and no notation, and the gate requires the audit's type to be the entry's.
The gate refuses notations, instances and attributes in the sources besides, so no source gets that far.
A proof may change and what it proves may not: a statement weakened to make a proof go through is a new entry, reviewed as one.
The witness is a private theorem beside the exported one whose proof is that theorem applied to an input, every argument given, because a theorem with hypotheses nothing satisfies proves nothing.
The audit lists each theorem's witnesses by the shape of their proofs, and the gate requires the one the entry names to be among them, so the kernel, rather than a review, has checked that the hypotheses hold together of that input.
A witness applies the theorem to the binders its statement opens with and to nothing else, so every hypothesis has to be one of them: the audit rejects an exported theorem whose conclusion binds a hypothesis of its own, a `∀` or an arrow over a proposition such as the `H v` of `P v ∧ (H v → Q v)`.
It reads the conclusion without unfolding a definition, so `¬ P`, a claim that `P` never holds, stands, and a definition that hides an implication is left to review.
A theorem's statement and witness are reviewed before its proof is written.

**Vectors tie each model to its Rust function.** `lake exe jlreq-oracle` evaluates the proved definitions over fixed inputs and writes one file for each Rust function under `proofs/lean/vectors/`, which is committed and which `just lean-vectors-check` requires to be what the oracle writes again.
The inputs are chosen by the oracle alone: an exhaustive run over a small domain, the boundaries of the type the Rust function takes, and a stream from a linear congruential generator of the oracle's own, so the files cannot change with a library's random number generator or with when they were written.
A `lean_vectors.rs` test beside the Rust function reads its file and requires the function to answer every row as the model does.
Where the function is known to depart from the model at some rows, as a record under `docs/decisions/` says it does until it is corrected, the test lists those rows by line and requires the function to depart at exactly those, so neither the function nor the model is changed to hide a departure, and a correction shows as a line leaving the list.
The entry names the model, and `xtask lean` requires the entry's frozen type to name it and the oracle to name it where it computes the file, so the vectors come from the definition the theorems are about; that reading is lexical, and the oracle, like the audit, is reviewed code the kernel does not check.
The test is compiled only under `--cfg jlreq_lean_vectors`, which `just lean` passes, so a packaged crate never needs a file above its root.
Where a theorem shows the model exact over the Rust function's whole domain, as the one about `i32` does for halving, the vectors test the function and the theorem covers every input they leave out.

**The line-breaking search is tied by a census as well.** A later step of this layer proves the search optimal over the model of the cost that `docs/decisions/line-break-cost.md` states, and runs every engine's answers against the model's optimum as one more census, which treats each engine as a black box and needs nothing from its source.

**The layer is on the product side of the independence rule.** The models are written from the Rust product and from the contract, so they carry the product's structure.
A reference engine may read the vectors, as data about the contract, and the documents the contract is written in, `docs/design/conformance.md` among them; it may not read the Lean sources, for the reason `docs/design/conformance.md` gives for the Rust ones.

## Consequences

The `lean` job of CI is required, and it runs `just lean-gate` and `just lean-selftest-gate`, which fail without `lake`.
A developer without elan still passes `just ci`, whose `just lean` and `just lean-selftest` wrap those two and say SKIPPED, as the engines' recipes do without their toolchains; the job runs the gates rather than the wrappers so that it cannot pass having run nothing.
`xtask lean` reads the audit's report, which only a build of the package can write, so it runs in `just lean` rather than in `just design`.

Every theorem costs two reviews, of its statement before its proof and of its entry beside both, and the entry is the one place a statement can change.

A model is only as good as its likeness to the Rust function, and the likeness is tested, not proved.
Lean's integers are unbounded, and Rust's division panics on a zero divisor and overflows on the minimum divided by minus one; each model says which inputs it covers, and a theorem about the range of a result is what shows the Rust function's saturating or checked arithmetic never takes effect on them.
