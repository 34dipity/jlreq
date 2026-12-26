// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A type that both crates expose has one definition.

use std::any::TypeId;

use jlreq::core;

fn same<Facade: 'static, Core: 'static>() -> bool {
    TypeId::of::<Facade>() == TypeId::of::<Core>()
}

#[test]
fn the_facade_shares_the_vocabulary_of_the_core() {
    assert!(same::<jlreq::Alignment, core::Alignment>());
    assert!(same::<jlreq::RubyKind, core::RubyKind>());
    assert!(same::<jlreq::RubyRun, core::RubyRun>());
    assert!(same::<jlreq::ScriptPosition, core::ScriptPosition>());
    assert!(same::<jlreq::TabAlignment, core::TabAlignment>());
    assert!(same::<jlreq::Widow, core::Widow>());
    assert!(same::<jlreq::WritingMode, core::WritingMode>());
}
