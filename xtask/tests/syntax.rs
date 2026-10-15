// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Rust reader the strictness lints are built on, run over a file of this tree.
//!
//! `syn` and `proc-macro2` are the two dependencies `xtask` has, and these are the claims they were added for: a real source file parses, and every token comes back with the byte range it was read from.

mod check_support;

use check_support::{ensure, ensure_eq};

use std::error::Error;
use std::fs;
use std::path::Path;

use xtask::syntax::{parse_file, token_ranges};

/// This crate's own root, which holds a line comment, doc comments, items and string literals.
fn library_root() -> Result<String, Box<dyn Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("lib.rs");
    Ok(fs::read_to_string(path)?)
}

#[test]
fn a_file_of_this_tree_parses() -> Result<(), Box<dyn Error>> {
    let file = parse_file(&library_root()?)?;
    ensure!(
        file.attrs
            .iter()
            .any(|attribute| attribute.path().is_ident("doc")),
        "the crate documentation is an inner doc attribute"
    );
    ensure!(
        file.items
            .iter()
            .any(|item| matches!(item, syn::Item::Const(constant) if constant.ident == "GATES")),
        "the gate table is an item of the file"
    );
    Ok(())
}

#[test]
fn a_range_counts_bytes_and_not_characters() -> Result<(), Box<dyn Error>> {
    let source = "let 字 = \"日本\"; // 注\n";
    ensure_eq!(
        token_ranges(source)?,
        [0..3, 4..7, 8..9, 10..18, 18..19],
        "`字` is three bytes and `\"日本\"` eight, and the comment is no token"
    );
    Ok(())
}

#[test]
fn what_no_token_covers_in_a_file_of_this_tree_is_whitespace_and_line_comments()
-> Result<(), Box<dyn Error>> {
    let source = library_root()?;
    let mut covered = vec![false; source.len()];
    for range in token_ranges(&source)? {
        ensure!(
            source.get(range.clone()).is_some(),
            "{range:?} does not fall on character boundaries"
        );
        for byte in covered.get_mut(range).unwrap_or_default() {
            *byte = true;
        }
    }
    let uncovered: String = source
        .char_indices()
        .map(|(at, character)| {
            if covered.get(at).copied().unwrap_or(false) {
                '\n'
            } else {
                character
            }
        })
        .collect();
    let comments: Vec<&str> = uncovered
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    ensure!(!comments.is_empty(), "the SPDX header is line comments");
    ensure!(
        comments
            .iter()
            .all(|line| line.starts_with("//") && !line.starts_with("//!")),
        "{comments:#?}"
    );
    Ok(())
}
