// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A replay bundle is a file someone else wrote.
//!
//! It arrives attached to an issue, from a reporter whose layout disagreed with this crate's — which is exactly the population of inputs least likely to be well formed, and the one place where a panic in a parser is a denial of service against a maintainer reading their own bug reports.
//! `replay::read` must therefore be total over arbitrary bytes: every input is a `Bundle` or a typed `LayoutError`, never an abort.
//!
//! Parsed documents and options must survive writing and reach a stable normal form after one round trip.
//! Writing uses an empty font library because bundles carry no font bytes, so this round trip does not preserve the parsed face records.
//! Captured faces are checked separately against that empty library and must survive document shrinking unchanged.

#![no_main]

mod support;

use std::hint::black_box;

use jlreq::replay;
use libfuzzer_sys::fuzz_target;
use support::{assert_ok, byte_text};

const MAX_SHRINK_ATTEMPTS: usize = 64;

fuzz_target!(|data: &[u8]| {
    let text = byte_text(data);
    let Ok(bundle) = black_box(replay::read(&text)) else {
        return;
    };

    let fonts = jlreq::FontLibrary::new();
    let written = replay::write(bundle.document(), bundle.options(), &fonts);
    let Some(reread) = assert_ok(
        replay::read(&written),
        "a bundle this crate wrote is one it reads",
    ) else {
        return;
    };
    assert_eq!(
        reread.document(),
        bundle.document(),
        "a document did not survive its own bundle"
    );
    assert_eq!(
        reread.options(),
        bundle.options(),
        "options did not survive their own bundle"
    );
    assert_eq!(
        replay::write(reread.document(), reread.options(), &fonts),
        written,
        "the format is not stable under a second round trip"
    );

    assert_eq!(
        black_box(bundle.mismatched_faces(&fonts)).len(),
        bundle.faces().len()
    );
    assert_eq!(
        black_box(bundle.matches_fonts(&fonts)),
        bundle.faces().is_empty(),
        "only an empty font capture matches an empty library"
    );

    let wanted = |held: &replay::Bundle| !held.document().text().is_empty();
    if wanted(&bundle) {
        let shrunk = black_box(replay::shrink_within(&bundle, MAX_SHRINK_ATTEMPTS, wanted));
        assert!(
            wanted(shrunk.bundle()),
            "a reduced bundle stopped qualifying"
        );
        assert_eq!(
            shrunk.bundle().faces(),
            bundle.faces(),
            "reducing a document must preserve its captured font state"
        );
        assert!(shrunk.kept() <= shrunk.tried());
        let shrunk_written = replay::write(
            shrunk.bundle().document(),
            shrunk.bundle().options(),
            &fonts,
        );
        let Some(shrunk_reread) = assert_ok(
            replay::read(&shrunk_written),
            "a reduced bundle is still a bundle",
        ) else {
            return;
        };
        assert_eq!(
            shrunk_reread.document(),
            shrunk.bundle().document(),
            "{shrunk_written}"
        );
    }
});
