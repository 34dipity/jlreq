<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Strictness lints

`just lints` runs `cargo run -p xtask -- lints`, the gate that refuses the Rust shapes this repository does not write.
Clippy and rustc refuse what a lint table can name.
This gate refuses what one cannot: an `allow` that outlives the code it excused, a glob that lets another module add a name to this scope, an error that is a `String`, a catch-all over an enum this repository closes.

Each shape is a kind.
Every kind is declared once, in [`xtask/src/lints/kinds.rs`](../../xtask/src/lints/kinds.rs), with the label reports and ledgers name it by and the remedy a reader is told when it is found.
Each belongs to one family of rules: one file under `xtask/src/lints/rules/`, which reads the syntax tree `syn` builds and reports every place its kinds occur.
The tables at the end of this document list every kind, and the gate holds them to the code in both directions.
Every label in them is a kind, and every kind has a row under its family's heading, with the code's remedy word for word and the status its family's file gives it.

## What the gate reads

The gate reads every path git lists that ends in `.rs`, tracked or new and not ignored, except the fixtures under [`xtask/tests/lints/`](../../xtask/tests/lints/).
The set is closed rather than chosen, so a file cannot be kept out of it by where it is put.
A symbolic link anywhere git lists one is refused rather than followed, because a link, to a directory above all, can hide Rust from the gate or bring it in from outside the tree.
Every file must parse, and every file must be one some Cargo target compiles: reached from a package's target roots, as its manifest declares them and as Cargo discovers them, through `mod` declarations, their `#[path]`, and `include!` of a literal path.
A file nothing compiles is Rust no build checks, and the one place a refused shape could be kept out of every other gate's sight.

## Debt

A kind is enforced once its family finds it, and pending until then.
The debt the tree carried when a kind became enforced is written in [`docs/strictness/lints.toml`](../strictness/lints.toml): one table per enforced kind, and one row per file that still carries it, holding how many findings of that kind the file has.
A table with no rows is a kind with no debt, and every finding of it is refused.
The ledger's total is also written in [`xtask/ceilings/lints.txt`](../../xtask/ceilings/lints.txt), so debt growing is a number changing in a file of its own.

The gate refuses:

- a file with more findings of a kind than its row holds, naming each of them;
- a row that holds more findings than its file has, because the room a fix made would otherwise be spent on the next finding;
- an enforced kind with no table, and a table for a kind that is not enforced;
- a ceiling that is not the ledger's total.

Two commands write the ledger and the ceiling together, and each can only do what it is for.

- `cargo run -p xtask -- lints --bless` writes only decreases.
  It lowers every row the tree has fallen below and removes every row the tree has emptied.
  It refuses when any file would hold more findings of a kind than its row does, a file with no row included, even while the kind's total falls, so a fix in one file never pays for a new finding in another.
- `cargo run -p xtask -- lints --introduce <kind>` writes the table of a kind that has just become enforced, holding the findings of it the tree has today, and changes nothing else.
  It is accepted only while the ledger has no table for that kind, so a kind's debt is recorded once, on the change that enforces it.

Neither writes anything over a tree the gate could not read whole.
`cargo run -p xtask -- lints --list` writes nothing: it prints every finding, recorded debt included, and then checks as the gate does.

Debt moves between files only by hand.
When a file is renamed, or code that carries debt moves to another file, the change edits the ledger itself: it moves the row, or the part of it that moved, to the file the code went to, and says so in its commit message.
The total and the ceiling do not change, and the edit is a line of the diff a reviewer reads, rather than a side effect of a command that also lowered something else.

## Enforcing a kind

Every family is one file, and the change that enforces a kind touches that file, the kind's fixtures and the kind's row, and nothing another family shares.

1. Write the rule in the family's file, and list the kind in that file's `ENFORCED`.
   A family reports only its own kinds, and only those it lists; the gate refuses any other report.
2. Add the kind's fixtures.
3. Change the kind's status in its row below to `enforced`.
4. Run `cargo run -p xtask -- lints --introduce <kind>` to record the debt the tree holds.
   To record it again after the rule changes within the same change, delete the kind's table and lower the ceiling by what the table held, then introduce it again; the edit is in the change, where a reviewer reads it.

The remedies live in `kinds.rs` and are copied into the rows, and the gate refuses a row whose remedy differs.

## Fixtures

Every enforced kind has a directory [`xtask/tests/lints/<kind>/`](../../xtask/tests/lints/) holding two files, `refused.rs.in` and `accepted.rs.in`, and a pending kind has none.
Every family runs over each of them.

- The refused fixture ends each line that should yield the kind with `//~ <kind>`, and yields that kind on exactly those lines and nothing else.
- The accepted fixture marks nothing and yields nothing of any kind: it is the remedy written out, and nothing in it may be a shape another family refuses.

A fixture is read as the root of a library crate that does not exist.
For a rule that decides by where a file is, the fixture names the file it stands for in one line `//@ path: <path>`, and every check that runs the fixture reads it as that file.

## The lint tables

rustc and Clippy refuse what the tables in force name: `[workspace.lints]` in `Cargo.toml`, the root `clippy.toml`, and the lint attributes of the facade's and the core's crate roots.
The regime those tables are moving to is written in [`xtask/strict/lints.toml`](../../xtask/strict/lints.toml) and [`xtask/strict/clippy.toml`](../../xtask/strict/clippy.toml).
`just strict-clippy` lints the workspace under it without enforcing it and counts what it finds, file by file and lint by lint, into [`docs/strictness/clippy.toml`](../strictness/clippy.toml), where a count may only fall.
A setting moves into force once nothing it governs is counted any more, and [`xtask/src/strict.rs`](../../xtask/src/strict.rs) says how the gate holds that.

The final table allows nine lints, each because it works against another part of the regime.
The table carries no comment on a setting, so why each is allowed is written here.

- `module_name_repetitions`: the facade re-exports every public type at its crate root, where the module that repeated the name is gone, so the repetition is what names the type in its own module.
- `multiple_crate_versions`: the shaping, segmentation and font-discovery stacks bring more than one version of some of their own dependencies, which this workspace cannot choose, and `cargo deny` holds the dependency graph instead.
- `redundant_pub_crate`: `unreachable_pub` asks for `pub(crate)` on an item nothing outside the crate reaches, and this lint asks for the opposite inside a private module; the regime keeps the visibility that states the item's reach where it is written.
- `option_if_let_else`, `manual_unwrap_or`, `manual_unwrap_or_default` and `manual_ok_err`: each rewrites a `match` into a combinator that the final `clippy.toml` disallows on `Result` (`map_or`, `map_or_else`, `unwrap_or`, `unwrap_or_default`, `ok`), or into closures that cannot `return` or use `?`.
- `single_match_else` and `manual_let_else`: each rewrites a `match` into a form whose refuted arm cannot name what it refutes, `if let … else` or `let … else`, which cannot bind the error it drops, where the regime asks for every error to be named or propagated and for every variant to be matched by name.

An `allow` has no debt, so each of these is in force already, taken ahead of the bans it pairs with, which stay in the shadow while they have debt.
Five of them refused something before: `manual_unwrap_or`, `manual_unwrap_or_default` and `manual_ok_err` are lints Clippy warns of by default, and `single_match_else` and `manual_let_else` come with `pedantic`.
Until the bans leave the shadow, `just lint` neither asks for the combinators the first three suggest nor refuses them.

## Attributes and redirects

The rules in [`xtask/src/lints/rules/attributes.rs`](../../xtask/src/lints/rules/attributes.rs): what a file tells the compiler about how to read it.

`include-redirect` reads one more file, [`docs/strictness/redirects.toml`](../strictness/redirects.toml): the redirects the tree may make, each a file and the repository path of the file it reaches, each written by hand.
A pair belongs there only when targets that can share no library share a file, as the binaries and tests of the binary-only `jlreq-conformance` do.
[`xtask/ceilings/redirects.txt`](../../xtask/ceilings/redirects.txt) holds the number of rows, and the gate stops on a row whose file makes no such redirect, so the allowlist says exactly what the tree does.
Every other redirect is a finding like any other kind's, and its debt is held by the ledger.

| Kind | Refuses | Remedy | Status |
|---|---|---|---|
| `allow-attribute` | `#[allow(…)]` and `#![allow(…)]`, including one inside a `cfg_attr` or a macro's tokens and one written `r#allow`. | Write `#[expect(lint, reason = "…")]` on the narrowest item that needs it. An `allow` stays silent after the code it excused is gone, while an `expect` fails the build once nothing needs it, and wrapping either in `cfg_attr` does not change which of the two it is. | enforced |
| `broad-expectation` | An `expect` of any lint on a module or a crate rather than on the item it excuses: a file's own `#![expect(…)]`, and one on a `mod`, including one a `cfg_attr` applies or a macro's tokens write. | Put the `#[expect]` on the item or expression it excuses. One on a module or a crate is fulfilled by the first hit and silently permits every later one. | enforced |
| `vacuous-cfg` | A `cfg`, `cfg_attr` or `cfg!` condition that is always true or always false, or holds a part that is: `any()`, `all()`, `true`, `false` and whatever `all`, `any` and `not` make of them. | Name a real target, feature or test condition, or delete the condition. `cfg(any())`, `cfg(all())` and their negations are constants that hide code from every build, or pretend an unconditional item is conditional. | enforced |
| `include-redirect` | An `include!` or a `#[path]` whose file is one string literal, unless `docs/strictness/redirects.toml` lists the file that writes it and the file it reaches; one a macro's tokens write, and a `#[path]` inside another item, always. | Declare the file as a module of its crate. List unavoidable `#[path]` pairs in `docs/strictness/redirects.toml`. | enforced |
| `opaque-macro-syntax` | In a macro's tokens, an attribute a metavariable names, such as `#[$lint(dead_code)]` or `#[$meta]`, one a `cfg_attr` applies included, and a derive list or a `cfg` condition a metavariable is part of; anywhere, an `include!` or a `#[path]` whose file is not one string literal, and a `use` that renames `include` or `cfg`. | Write attributes, derive lists and `cfg` conditions out in the macro itself, give `include!` and `#[path]` one string literal, and import `include` and `cfg` under their own names. What a metavariable, a computed path or a rename supplies is known only once the source is compiled, so no rule reading the source can tell whether it is an `allow`, a derived `Default`, a constant condition or a redirect, and it is refused rather than taken to be harmless. | enforced |

## Types and aliases

The rules in [`xtask/src/lints/rules/types.rs`](../../xtask/src/lints/rules/types.rs): what a type owns, what it may become, and what it lets its callers forget.

| Kind | Refuses | Remedy | Status |
|---|---|---|---|
| `owned-trait-object` | A `dyn Trait`, or an alias of one, held anywhere but behind a reference or a raw pointer: by a `Box`, an `Rc` or an `Arc`, in any other type argument, or by value. `Box<dyn Error>` as the error a `#[test]` function returns, or a test's or an example's `fn main`, is excused. | Use an enum for a closed set of implementations, or a generic parameter for an open one. An owned `dyn Trait` erases the set exactly where ownership should make it explicit. | enforced |
| `trait-object-alias` | A type alias whose target is a trait object, and a renamed import of one. | Spell `dyn Trait` where it is used. An alias of a trait object lets another file own one without the owned-trait-object rule seeing it. | enforced |
| `owned-pointer-alias` | A renamed import of `Box`, `Rc` or `Arc`, and a type alias that hands one of its own type parameters to one. | Spell `Box`, `Rc` or `Arc` where the value is owned. An alias of an owning pointer lets another file own a trait object behind a name no rule recognizes. | enforced |
| `string-alias` | A type alias or a renamed import of `String` or `str`, including one behind a reference, a `Box`, an `Rc`, an `Arc` or a `Cow`. | Use a newtype for domain text and a typed enum for errors. An alias of `String` or `str` lets another file hide a textual error behind a name the string-error rule cannot resolve. | enforced |
| `result-alias` | A type alias or a renamed import of `Result`, and a type alias that hands one of its own type parameters to the error of a `Result` inside it. | Spell `Result` with both of its arguments at the signature. An alias lets another file hide a textual or unit error from the typed-error rules. | enforced |
| `variant-list-complete` | A hand-written array or `vec!` naming every variant of an enum exactly once, unless the same function or constant also matches that enum exhaustively with no arm catching the rest, and an `ALL` that misses or repeats a variant. | Derive the list from the enum, or put an exhaustive `match` beside it whose arms do nothing. A hand-written array of every variant still compiles when a variant is added. | enforced |
| `semver-openness` | In `jlreq` and `jlreq-core`, a `pub` struct or enum that is neither `#[non_exhaustive]` nor listed in the `closed` list of `docs/public-api.toml`, a listed one that carries the mark or has only private fields, a listed name no such type has, and a `pub` constant or static listing every variant of a marked enum. Anywhere, the mark on a type that is not `pub` or on a struct whose fields are all private. | Mark a public type `#[non_exhaustive]`, or list it as closed in `docs/public-api.toml`. A public type that is neither has not said whether adding a variant or a field breaks its callers. | enforced |
| `implicit-scalar-erasure` | A newtype implementing `Deref`, `DerefMut`, `AsRef`, `AsMut`, `Borrow`, `BorrowMut` or `Into`, and `From<Newtype>` for what it wraps or for a primitive type. | Expose an explicit accessor such as `get`, `as_str` or `into_inner`. `Deref`, `AsRef`, `Borrow`, `Into` and a representation-side `From` let generic code erase the distinction the newtype exists to keep. | enforced |
| `tri-state-bool` | `Option<bool>`, in a type or a turbofish, with either half named through an alias. | Replace `Option<bool>` with an enum whose variants name all three states. `None`, `Some(false)` and `Some(true)` carry meaning the type leaves every caller to rediscover. | enforced |

## Results, computations and the runtime

The rules in [`xtask/src/lints/rules/results.rs`](../../xtask/src/lints/rules/results.rs): a failure, a value or a resource let go without anyone deciding to.

| Kind | Refuses | Remedy | Status |
|---|---|---|---|
| `string-error` | A `Result` whose error is `String` or `str`, behind a reference, a `Box`, an `Rc`, an `Arc` or a `Cow`, or an alias the file declares. | Return a typed error whose variants say what failed. A `String` cannot be matched exhaustively, given a stable code, or told apart from another failure with the same words. | enforced |
| `unit-error` | A `Result` whose error is `()` or an alias the file declares of it. | Return a closed error enum that says why the operation failed. `Result<T, ()>` proves only that something went wrong. | enforced |
| `discarded-result` | `.ok()`, `.err()`, `Result::ok`, `Result::err` and `Result::into_iter`; an `if let` naming `Ok` with no `else`, and a `while let` naming `Ok`; `.flatten()` over a directory listing or a reader's lines or bytes; and an `unwrap_or_else`, `or_else` or `map_or_else` closure that never reads the error it is handed. | Match the error, propagate it with `?`, or state the policy in a `let … else`. `Result::ok`, `if let Ok` and `filter_map(Result::ok)` turn a failure into an absence nobody decided on. | enforced |
| `dropped-computation` | `drop` or `mem::drop` of a call, a method call or a macro, or of something holding one, and a renamed `drop`. | Match, propagate, or bind the result to a name that states the policy. `drop(fallible())` silences `must_use` exactly where the compiler would otherwise require the failure to be handled. | enforced |
| `ignored-computation` | A call, a method call or a macro, or something holding one, bound by `let _`, `let _: T` or a pattern with an underscore-prefixed name, or assigned to `_`. | Handle the computed value, or bind it to a name that says why it is not needed and consume it. `let _ = …` and an underscore-prefixed binding silence the unused-variable and the must-use diagnostics both. | enforced |
| `direct-json-input` | `serde_json`'s `from_str`, `from_slice`, `from_reader`, `Deserializer` and `StreamDeserializer`, as paths or imports, its `de` module or everything it holds imported, `serde_json` itself renamed, and its `Value` read with `parse` or `from_str`, outside `crates/jlreq-conformance/src/transport.rs` and `xtask/src/conform.rs`. | Decode through the one reader that refuses a duplicated object key. serde_json's own readers keep the last of two equal keys, so a case file or a replay bundle can be read as a document other than the bytes it holds. | enforced |
| `forgotten-value` | `mem::forget`, `leak`, `into_raw`, and every mention of `ManuallyDrop`, the code behind `cfg(kani)` included. | Let the value drop, or hand it to an owner whose type makes the transfer explicit. `mem::forget`, `ManuallyDrop`, `leak` and `into_raw` leave cleanup unenforced. | enforced |
| `poison-recovery` | `clear_poison`, `PoisonError::into_inner`, `get_ref` and `get_mut`, a renamed `PoisonError`, and the same three methods taking the guard out of the error a lock method fails with. | Propagate a typed failure when a lock is poisoned. `PoisonError::into_inner` and `clear_poison` turn a state a panic left half-updated back into an apparently valid value. | enforced |
| `unbounded-channel` | `mpsc::channel` and `mpmc::channel`, `channel` called by itself, and a renamed `channel`. | Use a bounded `sync_channel`, and say at its construction what happens when it is full. An unbounded channel turns a stalled consumer into unbounded memory. | enforced |
| `unowned-spawn` | `spawn`, `spawn_scoped` and `spawn_unchecked`, as a path such as `thread::spawn`, as a method such as `Command::spawn`, or renamed, outside `xtask/src/process.rs` and `crates/jlreq-conformance/src/runner/process.rs`. | Start threads and processes only inside a named owner that joins, kills or reaps them on every path. A bare `thread::spawn` or `Command::spawn` makes cleanup optional. | enforced |
| `lossy-text` | `from_utf8_lossy`, `from_utf8_lossy_owned`, the `from_utf16…_lossy` family and `to_string_lossy`, as paths and as methods. | Keep the bytes until they can be decoded exactly or refused with a typed error. `from_utf8_lossy` and `to_string_lossy` map distinct inputs to the same replacement character. | enforced |
| `unchecked-cast` | An `as` to a named type other than `char`, to a raw pointer, or to `_`, the code behind `cfg(kani)` included. | Use `TryFrom`, or a named conversion whose range is stated and tested. `as` truncates, wraps or saturates without a failure branch. | enforced |
| `unstated-saturation` | `saturating_*`, `std::num::Saturating`, and a failed `try_from`, `try_into` or `checked_*` answered with a `MAX` or a `MIN`, or an `if` choosing between them, by `unwrap_or`, `unwrap_or_else`, `map_or` or `map_or_else`, outside the homes of the integer contract's named operations: `crates/jlreq/src/units.rs`, the core's `arith` module, and its `axis` module once that is written. | Saturate only inside the named operations of the integer contract, whose names and documentation state the clamp. Anywhere else use checked arithmetic and a typed refusal, because a saturated identifier or count is a wrong value that looks valid. | enforced |
| `wrapping-counter` | `wrapping_*`, `fetch_add`, `fetch_sub` and `std::num::Wrapping`. | Use checked arithmetic, or `fetch_update` with a typed refusal at exhaustion. `wrapping_*` and `fetch_add` turn exhaustion into a plausible earlier value in a release build. | enforced |

## Defaults and imports

The rules in [`xtask/src/lints/rules/defaults.rs`](../../xtask/src/lints/rules/defaults.rs): a value or a name that arrives without this file choosing it.

| Kind | Refuses | Remedy | Status |
|---|---|---|---|
| `derived-enum-default` | An enum that derives `Default` or marks a variant `#[default]`, through a `cfg_attr`, a renamed `Default` or a macro's tokens included. | Construct the value by a named constructor at the call site that means it. `#[default]` on a variant lets declaration order choose a domain state, and every struct deriving `Default` around the enum inherits that choice unreviewed. | enforced |
| `default-derive-alias` | A rename of `Default`, or of a rename of it, to any name but `Default` or `_`, in a `use` or a macro's tokens. | Import `Default` by its own name. A renamed derive puts an enum default behind a name the derived-enum-default rule cannot recognize. | enforced |
| `unit-domain-conversion` | An implementation of `From<()>` or `TryFrom<()>`, one of `Into` or `TryInto` for `()`, and a type alias of `()`, which would hide either from this rule. | Give the state a name and construct it by that name. `From<()>` lets the absence of an argument choose a domain value. | enforced |
| `semantic-default` | A hand-written `impl Default`, except the configuration defaults `defaults.rs` lists by file and type, each a value a caller configures. | Use a named constructor for layout state, trace facts and protocol values. `Default` lets `..Default::default()` invent a domain conclusion nobody named, and a new field or variant does not make a hand-written implementation fail to compile. | enforced |
| `foreign-remainder` | A struct literal outside tests, benchmarks, examples and fuzz targets whose remainder is a `default()` call and whose type another crate declares, or a metavariable or a qualified path names. | Build the whole value in this crate, naming every field. `..Other::default()` takes the remainder from a type another crate owns, so a field it adds next arrives here already answered. | enforced |
| `glob-import` | A `*` in a `use` tree, unless its last segment is `prelude`, and a rename to `prelude` of anything not already named so. | Name the imported items, and keep the name `prelude` for a module declared as one. A glob lets a dependency or a sibling module add a name to this scope without this file changing, and only a module named `prelude` exists to be imported whole. | enforced |

## jlreq's own shapes

The rules in [`xtask/src/lints/rules/jlreq.rs`](../../xtask/src/lints/rules/jlreq.rs): what this repository's layout code, and no other, must not write.

| Kind | Refuses | Remedy | Status |
|---|---|---|---|
| `wildcard-over-our-own` | A catch-all arm, `_` or a bare binding, in a `match` whose arms name an enum its own crate declares, or an enum of another workspace crate while one of its variants goes unnamed, outside the arms `docs/wildcard-waivers.toml` waives. | Name the remaining variants. A catch-all arm over an enum this repository declares absorbs the next variant silently; over another workspace crate's non-exhaustive enum the compiler requires one, and it stays only beside an arm for every variant that enum has today. | enforced |
| `direction-site` | A variant of the core's `WritingMode` named in the core's handwritten sources outside the items `docs/direction-sites.toml` lists. | Take the direction from the axis types, or record the site in the direction-site ledger with the reason it branches on the writing mode. A bare comparison against a writing mode is one more place deciding what inline means. | enforced |
| `scalar-site` | `from_units` or `.units()`, the raw-value pair, in the core's handwritten sources or the facade's outside the core's `axis.rs`, the module ADR 0011's axis types are to be declared in, and outside the items `docs/scalar-sites.toml` lists. | Carry the quantity in its unit type, or record the site in the scalar-site ledger with the reason it is a bare integer. A raw scalar at a module or API boundary has lost its unit and its axis. | enforced |
| `raw-geometry-scalar` | A field, parameter or return named `inline…`, `block…`, `…_extent`, `…_origin` or `advance` whose type carries a primitive integer, in the core's handwritten sources and the facade's logical modules; and a name `x`, `y`, `width` or `height` declared in the core's handwritten sources. | Use the axis-typed offset and extent types for positions and lengths. A raw `i32` or `i64` position can be added to one on the other axis, and nothing refuses it. | enforced |
| `float-outside-units` | A floating-point literal, cast, `f32::` or `f64::` path, float-only method, or arithmetic on a float-typed binding, anywhere in the core package, or in the facade's sources outside `units.rs`, `units/` and test code; a float type in a signature is not one. | Convert between floating point and the fixed-point units only in `crates/jlreq/src/units.rs`. Floating point anywhere else makes a layout depend on rounding nobody can see. | enforced |
| `spec-citation` | A `§` in documentation written apart from its address, or naming an address the grammar in `xtask/src/shared.rs` does not read or neither `spec/derived/rules.tsv` nor `spec/derived/anchors.tsv` holds. | Cite the specification as a `JLReq: §x.y` line of the item's documentation, naming an address `spec/derived/rules.tsv` or `spec/derived/anchors.tsv` holds. A citation that resolves to nothing is a claim nobody can check. | enforced |
| `global-state` | A `static mut`, a `static` whose type can change behind a shared reference, and a static `thread_local!` declares, outside the ones `docs/global-state.toml` lists. | Pass the state explicitly. A `static mut`, a `static` with interior mutability or a `thread_local!` makes a layout depend on what ran before it. | enforced |

The core is `crates/jlreq-core/`, and its handwritten sources are its `src/` outside `src/generated/`, which the generator writes.
The facade's logical modules are its sources outside `font.rs` and `sfnt.rs`, which read font units, `units.rs` and `units/`, which convert into the fixed-point units, `verify.rs`, which checks the physical result, and `replay.rs` and `replay/`, which read and write a bundle's text and digest.
Test code is inside an item marked `#[cfg(test)]` or `#[test]`.
A catch-all's crate is told apart from its enum's by the package and by the part of it Cargo compiles the file in, so a test under `tests/` matching on its own package's enum is matching on another crate's.

Four of these kinds are permitted at the places a register beside the sources names, and an occurrence anywhere else is a finding held to `docs/strictness/lints.toml` like any other kind's:
[`docs/direction-sites.toml`](../direction-sites.toml) for `direction-site`, [`docs/scalar-sites.toml`](../scalar-sites.toml) for `scalar-site`, [`docs/global-state.toml`](../global-state.toml) for `global-state`, and [`docs/wildcard-waivers.toml`](../wildcard-waivers.toml) for `wildcard-over-our-own`.
A row names a place by its file and the path of the items around the shape, joined by `::`, never by a line, and says how many times the place holds the shape.
The gate refuses one more and one fewer alike, a row for a file the repository does not hold, and a second row for one place, so a row is lowered or removed in the change that takes an occurrence away.
Each register's total is also a number of its own under `xtask/ceilings/`, and the two change together, by hand, in the change a reviewer reads; neither `--bless` nor `--introduce` writes them.

- A direction site is a `rule`, which reads one of the rules `spec/derived/rules.tsv` marks direction-conditional and gives its address, or a `mapping`, which maps the inline and block axes onto a writing mode and gives the address of the section it follows.
- A scalar site and a global static each say in a `reason` why the place needs what the rule refuses.
- A waiver names the enum its arms are over, so a catch-all moved onto another enum in the same item is a new finding rather than a waived one, and the waivers only shrink.
