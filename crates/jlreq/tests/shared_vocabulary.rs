// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A type that both crates expose has one definition.

use std::any::TypeId;

#[test]
fn the_facade_shares_the_vocabulary_of_the_core() {
    assert_eq!(
        TypeId::of::<jlreq::WritingMode>(),
        TypeId::of::<jlreq::core::WritingMode>(),
        "WritingMode"
    );
}
