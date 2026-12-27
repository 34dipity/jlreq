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
    assert!(same::<jlreq::CoordinateTransform, core::CoordinateTransform>());
    assert!(same::<jlreq::GridCounts, core::GridCounts>());
    assert!(same::<jlreq::RubyKind, core::RubyKind>());
    assert!(same::<jlreq::RubyRun, core::RubyRun>());
    assert!(same::<jlreq::ScriptPosition, core::ScriptPosition>());
    assert!(same::<jlreq::Severity, core::Severity>());
    assert!(same::<jlreq::TabAlignment, core::TabAlignment>());
    assert!(same::<jlreq::TrimSide, core::TrimSide>());
    assert!(same::<jlreq::Widow, core::Widow>());
    assert!(same::<jlreq::WritingMode, core::WritingMode>());
}

#[test]
fn the_facade_keeps_the_transform_and_severity_without_conversion() {
    let _: fn(&jlreq::GlyphPlacement) -> core::CoordinateTransform =
        jlreq::GlyphPlacement::transform;
    let _: fn(&jlreq::Diagnostic) -> core::Severity = jlreq::Diagnostic::severity;
    let result = include_str!("../src/engine/result.rs");
    let diagnostic = include_str!("../src/result.rs");
    let layout = include_str!("../src/engine/layout.rs");
    let flow = include_str!("../src/flow.rs");
    assert!(result.contains("transform: placement.transform(),"));
    assert!(result.contains("transform: attachment.transform(),"));
    let forwards_severity = |conversion: &str, page: &str, region: &str| {
        conversion.contains("severity: value.severity(),")
            && page.contains("Diagnostic::from_core(diagnostic, range)")
            && region.contains("Diagnostic::from_core(diagnostic, diagnostic.range())")
    };
    assert!(forwards_severity(diagnostic, layout, flow));
    assert!(!forwards_severity("", layout, flow));
    assert!(!forwards_severity(diagnostic, "", flow));
    assert!(!forwards_severity(diagnostic, layout, ""));
    let fixed = diagnostic.replace("value.severity()", "Severity::Warning");
    assert!(!forwards_severity(&fixed, layout, flow));
}

/// A new value of a closed enum stops this file from compiling until a name covers it.
#[test]
fn a_closed_enum_lists_every_value() {
    let transforms = jlreq::CoordinateTransform::ALL.map(|transform| match transform {
        jlreq::CoordinateTransform::Identity => "identity",
        jlreq::CoordinateTransform::RotateClockwise => "rotate-clockwise",
        jlreq::CoordinateTransform::TateChuYoko => "tate-chu-yoko",
    });
    assert_eq!(
        transforms,
        ["identity", "rotate-clockwise", "tate-chu-yoko"]
    );

    let severities = jlreq::Severity::ALL.map(|severity| match severity {
        jlreq::Severity::Info => "info",
        jlreq::Severity::Warning => "warning",
        jlreq::Severity::Error => "error",
    });
    assert_eq!(severities, ["info", "warning", "error"]);

    let trims = jlreq::TrimSide::ALL.map(|side| match side {
        jlreq::TrimSide::Before => "before",
        jlreq::TrimSide::After => "after",
    });
    assert_eq!(trims, ["before", "after"]);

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
