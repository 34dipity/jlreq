// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A type that both crates expose has one definition.

use std::any::{Any, TypeId};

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

/// The type of the first of four arguments.
fn first_of_four<A: 'static, B, C, D, R>(_: fn(A, B, C, D) -> R) -> TypeId {
    TypeId::of::<A>()
}

#[test]
fn a_page_format_takes_the_type_of_a_font_size() {
    assert_eq!(
        first_of_four(jlreq::PageFormat::try_new),
        TypeId::of::<jlreq::FontSize>()
    );
}

/// The type of the second of three arguments.
fn second_of_three<A, B: 'static, C, R>(_: fn(A, B, C) -> R) -> TypeId {
    TypeId::of::<B>()
}

#[test]
fn a_note_area_takes_the_type_of_a_font_size() {
    assert_eq!(
        second_of_three(jlreq::ParallelNoteArea::try_new),
        TypeId::of::<jlreq::FontSize>()
    );
}

#[test]
fn page_labels_return_the_font_size_that_they_take() {
    let size = jlreq::FontSize::try_new(8.0);
    let labels = size.clone().map(jlreq::PageLabels::new);
    let found = labels.map(|labels| labels.font_size());
    let found: &dyn Any = &found;
    assert_eq!(found.downcast_ref(), Some(&size));
}

/// A new value of a closed enum stops this file from compiling until a name covers it.
#[test]
fn a_closed_enum_lists_every_value() {
    let modes = jlreq::WritingMode::ALL.map(|mode| match mode {
        jlreq::WritingMode::HorizontalTb => "horizontal",
        jlreq::WritingMode::VerticalRl => "vertical",
    });
    assert_eq!(modes, ["horizontal", "vertical"]);

    let alignments = jlreq::Alignment::ALL.map(|alignment| match alignment {
        jlreq::Alignment::Start => "start",
        jlreq::Alignment::Center => "center",
        jlreq::Alignment::End => "end",
        jlreq::Alignment::Justify => "justify",
    });
    assert_eq!(alignments, ["start", "center", "end", "justify"]);

    let kinds = jlreq::RubyKind::ALL.map(|kind| match kind {
        jlreq::RubyKind::Mono => "mono",
        jlreq::RubyKind::Group => "group",
        jlreq::RubyKind::Jukugo => "jukugo",
    });
    assert_eq!(kinds, ["mono", "group", "jukugo"]);

    let sides = jlreq::ScriptPosition::ALL.map(|side| match side {
        jlreq::ScriptPosition::Superscript => "superscript",
        jlreq::ScriptPosition::Subscript => "subscript",
    });
    assert_eq!(sides, ["superscript", "subscript"]);
}
