<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Comments


Code says what it does in its names and in its documentation, and nowhere beside it.
A source file in this repository carries three kinds of comment and no fourth: its SPDX header, the documentation its language's documentation tool reads, and the few lines a tool reads as a directive.
Every other comment is a second account of the code beside the first one, read by everybody working past it and checked by nothing, so it drifts from the code and nothing notices when it does.

`just comments` holds the policy (`xtask/src/comments/`).
Today's tree does not keep it yet, so the gate is a ratchet on the comments that are already there and a wall against new ones.

## What each language keeps

| Language | Files | Documentation | Also kept |
|---|---|---|---|
| Rust | `.rs` | `///`, `//!`, `/** */`, `/*! */` | — |
| OCaml | `.ml`, `.mli` | `(** … *)`, a floating `(** {1 …} *)` heading included | — |
| Racket | `.rkt` | a block of `;;;` lines at the first column, followed on the very next line by a top-level form at the first column; and the module's own block, the first one, before any form | — |
| Haskell | `.hs` | `-- \|` and `-- ^`, with the whole-line comments on the lines right after them; `{- \| -}` and `{- ^ -}`; `-- *` inside the module's export list | `{-# … #-}` pragmas and `{-@ … @-}` LiquidHaskell annotations, which are code |
| Lean 4 | `.lean` | `/-- -/` and `/-! -/` | — |
| POSIX shell | `.sh` | — | the `#!` line; on a line of its own, a `# shellcheck` directive of `key=value` items with nothing after them, `# REUSE-IgnoreStart` and `# REUSE-IgnoreEnd` |

Every language keeps its SPDX header, in the form below.
`(***`, `(**)`, `////`, `/***`, `/**/`, `;;;;` and `---` are not documentation in the language that spells them, and are not documentation here either.

Configuration is not code, and none of it is read: TOML, YAML, the `Justfile`, `dune` and `dune-project`, Cabal files and the Lake file keep whatever comments explain them.
Markdown is prose throughout.

Where a documentation comment may stand is its compiler's to say, and each of them says it: rustc's `unused_doc_comments`, OCaml's warning 50, GHC under `-haddock`, and Lean's parser.
Racket has no documentation comment, so this policy names one, and the gate is what decides where it may stand.

## What a comment becomes instead

- A step of a function that needs a sentence to explain it is a helper whose name says it, with that sentence as its documentation.
- What a value, a type or a module is and why it is shaped that way is its documentation.
- What a test checks is the message of the assertion that checks it.
- Why a design is the way it is belongs in [`docs/decisions/`](../decisions/README.md), where somebody deciding goes looking for it.
- Code that has been commented out, and a note of work to do, are deleted: version control holds the first and the issue tracker the second.

A comment is moved, not dropped: whatever reasoning it carried arrives somewhere that holds it.

## How each language is read

A comment marker inside a string literal is not a comment, a comment inside a comment is part of it, and every lexer here is written to be right about both in its own language rather than to approximate them.

- Rust is read by rustc's own rules and not by a lexer of this gate's.
  `proc-macro2` gives every token it reads the byte range it came from, and reads a doc comment as the attribute it means, whose tokens cover the whole comment.
  A byte no token covers is whitespace or a comment that is not documentation.
- OCaml comments nest, and the compiler reads string literals, quoted strings and character literals inside them, so a `"*)"` in a comment closes nothing; the lexer follows it.
  Outside comments, `'"'` is a character literal, `'a` a type variable and `x'` a name.
- Racket has line comments, nesting `#| |#` block comments and `#;` datum comments, which comment out the whole datum after them.
  A character literal such as `#\;`, a symbol quoted with bars such as `|a;b|`, and a here string open no comment.
- Haskell block comments nest and, unlike OCaml's, read no string inside them.
  A run of dashes opens a line comment only when it is a lexeme of its own, so `-->` and `|--` are operators.
- Lean block comments nest, and a raw string, an interpolated string and a name in guillemets open no comment.
- Shell opens a comment only at a `#` that begins a word, so `$#`, `${#name}` and `${name#prefix}` open none, and neither does anything inside quotes, an arithmetic or parameter expansion, or the body of a here-document.
  A command substitution is shell again, and a comment inside it is a comment.

`xtask/tests/comments/` holds two fixtures per language.
`accepted` keeps only what the policy keeps, beside a comment marker hidden in every kind of literal the language has, and the gate refuses none of its lines.
`refused` holds every kind of comment the policy refuses, each on a line that says `REFUSED`, beside the same evasions, and the gate refuses exactly those lines.
They are the one place in the tree that holds a refused comment on purpose, so each is a text file named for the source it holds, `accepted.rs.txt`, which neither the gate nor any other tool reads as a source.

## The SPDX header

Every source opens with the copyright holder and the license expression, each written as a comment of its own.
An empty comment may stand between the two, as the examples show, and a new file can leave it out.
A shell script puts its `#!` line before them and a Racket module its `#lang` line, and nothing else may come first.

<!-- REUSE-IgnoreStart -->

```text
// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0
```

```text
(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)
```

```text
#lang racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0
```

```text
-- SPDX-FileCopyrightText: 2026 jlreq contributors
--
-- SPDX-License-Identifier: MIT OR Apache-2.0
```

```text
#!/bin/sh
# SPDX-FileCopyrightText: 2026 jlreq contributors
#
# SPDX-License-Identifier: MIT OR Apache-2.0
```

<!-- REUSE-IgnoreEnd -->

The fourth is Haskell's and Lean's alike.
A configuration file writes the same header in its own comment syntax, and a Markdown file writes the two lines inside one HTML comment with a blank line between them, as this file does.
A header in any other form is not a header to the gate: its lines count as the comments they then are.

## The ratchet

`docs/comment-debt.toml` counts, file by file, the lines that hold a refused comment.
A line counts once however many comments it holds, and a line inside a block comment that holds nothing but whitespace does not count.
`xtask/ceilings/comment-debt.txt` holds the ledger's total.

The gate fails when a file's count rises, when a file with no row gains a refused comment, when a row names a file that holds no refused comment any more or is no longer a source the gate reads, when the ceiling is not the ledger's total, when a row names a file under `engines/haskell/` or `proofs/`, and when a source does not lex.
A count that falls and stays above zero passes without a word, so the change that removes some of a file's comments does not have to touch the ledger.
The change that removes the last one drops the file's row, because a row left behind would let the debt come back, to that file or to a new one at its path.

`cargo run -p xtask -- comments --bless` only lowers.
It writes each file's lower count, drops every row that budgets nothing, and lowers the ceiling to the new total.
It refuses a file whose count rose above its row, a file with no row that holds a refused comment, a row under `engines/haskell/` or `proofs/`, and a total above the ceiling, and then writes nothing, so no new comment gets into the ledger through it, even where another file's fall leaves the total where it was.
Code moved from one file to another does not bring its comments' rows with it through `--bless`.
The commit that moves it either turns those comments into names and documentation on the way, or moves their counts between the two rows by hand, where the ledger's diff shows the row that rose beside the row that fell and the ceiling stays where it was.
