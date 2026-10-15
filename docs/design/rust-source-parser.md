# Rust source parser assurance

`xtask::lints::Source::parse` accepts a caller path and an owned UTF-8 string.
It returns the native `syn::File` or the native parse error.
On success, its `path` and `text` fields retain the caller's values, and its `syntax` field holds the native parser's result for those bytes.
The maintained [fuzz target](../../fuzz/fuzz_targets/rust_source.rs) imports this production entry point and checks each of those relationships.
It also checks native AST equality after printing with `quote::ToTokens` and reparsing, and that the printed tokens' byte ranges are valid UTF-8 boundaries.
`quote` is an `xtask` development-only dependency for that replay, and the purity gate refuses it in normal and build declarations ([ADR 0044](../adr/0044-development-only-ast-printing.md)).

The [reviewed corpus](../../fuzz/corpus/rust_source/) contains valid and invalid structure, generic and nested token groups, Unicode and raw identifiers, documentation and ordinary comments, raw literals, a byte order mark, and a shebang.
The [replay test](../../xtask/tests/rust_source.rs) requires the complete named corpus and independently stated item kinds and identifiers.
It rejects missing, added, renamed, or unexpectedly accepted corpus entries.
`just test-ci` runs that replay as a workspace integration test.
`just fuzz-check` and the required Linux CI fuzz recipe replay it before running the `rust_source` target.
Runtime mutations are stored under `target/fuzz-corpus/rust_source/`, leaving the reviewed corpus unchanged.

`Source.text` retains comments, whitespace, a leading byte order mark, and the shebang byte for byte.
The AST represents documentation comments as attributes and does not represent ordinary comments or whitespace.
Native printing omits the shebang, so the roundtrip restores the parsed shebang before reparsing.
The byte order mark is not part of the AST and is not inserted into the printed form.
Roundtrip equality concerns the parsed structure, rather than the spelling of trivia or source locations.

The pinned `syn`, `proc-macro2`, and `quote` implementations are external semantic boundaries.
Their parser and printer are not universally verified by this fuzz target or the finite corpus.
The `Source` wrapper introduces no grammar or recovery policy; its construction preserves the typed native AST and caller metadata.
The checks bind to that production constructor and compare its AST with the direct native parser on the original input, preventing an empty or fixed AST from passing through a self-consistent roundtrip.
Input-fixed and input-truncated source mutations must fail the actual replay's input-to-AST assertions before the production source is restored.
Any change to the wrapper's construction or to the pinned native parsing and printing graph requires rerunning the replay, these negative controls, and a bounded fuzz run.

The finite replay and bounded fuzz run provide execution evidence, not a theorem about every valid Rust source or an unlimited resource guarantee.
A handwritten grammar, recovery behavior, or stateful adapter would require a new native proof assessment beyond these boundaries.
