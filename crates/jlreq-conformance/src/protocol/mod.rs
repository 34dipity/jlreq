// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Checked document values shared by the runner and sample engine.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    InlineStart,
    InlineEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wrap {
    pub(crate) side: Side,
    pub(crate) gap: Option<i32>,
    pub(crate) minimum_cells: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Size {
    pub(crate) inline: i32,
    pub(crate) block: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Illustration {
    pub(crate) size: Size,
    pub(crate) weight: Option<[i32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CutIn {
    pub(crate) spacing: Option<(i32, i32)>,
    pub(crate) compact_foot: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineHeading {
    pub(crate) gap: Option<i32>,
    pub(crate) cut_in: Option<CutIn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeadingStart {
    Auto,
    Column,
    Page,
    Recto,
    Verso,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlockHeading {
    pub(crate) lines: i32,
    pub(crate) start: Option<HeadingStart>,
    pub(crate) move_from_even: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpanningHeading {
    pub(crate) title: BlockHeading,
    pub(crate) columns: i32,
    pub(crate) first_column: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelPosition {
    TopOuter,
    TopCenter,
    BottomOuter,
    BottomCenter,
    ForeEdge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LabelStyle {
    pub(crate) header: LabelPosition,
    pub(crate) footer: LabelPosition,
    pub(crate) gap: Option<i32>,
    pub(crate) inset: Option<bool>,
    pub(crate) narrow: bool,
    pub(crate) allow_adjacent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunningHeads<'a> {
    pub(crate) odd: Option<(&'a str, Size)>,
    pub(crate) even: Option<(&'a str, Size)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GridCounts {
    pub(crate) characters_per_line: i32,
    pub(crate) lines_per_column: i32,
    pub(crate) columns: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BodyGrid {
    pub(crate) em: i32,
    pub(crate) counts: GridCounts,
    pub(crate) line_gap: i32,
    pub(crate) column_gap: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WritingMode {
    HorizontalTb,
    VerticalRl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Indent {
    One,
    Two,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Endnote {
    pub(crate) first_line: Option<i32>,
    pub(crate) indent: Option<Indent>,
    pub(crate) line_gap: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AnchorInput<'a> {
    pub(crate) id: &'a str,
    pub(crate) target: &'a str,
    pub(crate) byte: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TableInput<'a> {
    pub(crate) mark: AnchorInput<'a>,
    pub(crate) inline: i32,
    pub(crate) rows: Vec<i32>,
    pub(crate) caption: Vec<i32>,
    pub(crate) header: Vec<i32>,
    pub(crate) gap: Option<i32>,
    pub(crate) every: Option<bool>,
    pub(crate) both: Option<bool>,
}
