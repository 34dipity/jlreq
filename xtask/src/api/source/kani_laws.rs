// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Prove the production default-module file choice for every existence state.

use super::{FileSelectionError, ModuleFile, select_file};

#[kani::proof]
fn module_files_require_exactly_one_source() {
    let flat = kani::any::<bool>();
    let nested = kani::any::<bool>();
    let selected = select_file((flat, nested));
    kani::assert(
        (selected == Ok(ModuleFile::Flat)) == (flat && !nested),
        "jlreq-law-assertion:flat-module-is-the-unique-source",
    );
    kani::assert(
        (selected == Ok(ModuleFile::Nested)) == (!flat && nested),
        "jlreq-law-assertion:nested-module-is-the-unique-source",
    );
    kani::assert(
        (selected == Err(FileSelectionError::Missing)) == (!flat && !nested),
        "jlreq-law-assertion:missing-module-is-refused",
    );
    kani::assert(
        (selected == Err(FileSelectionError::Ambiguous)) == (flat && nested),
        "jlreq-law-assertion:ambiguous-module-is-refused",
    );
    kani::cover!(flat && !nested, "jlreq-law-branch:flat-module");
    kani::cover!(!flat && nested, "jlreq-law-branch:nested-module");
    kani::cover!(!flat && !nested, "jlreq-law-branch:missing-module");
    kani::cover!(flat && nested, "jlreq-law-branch:ambiguous-module");
    kani::cover!(true, "jlreq-law-reached");
}
