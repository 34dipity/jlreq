// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Checked document values shared by the runner and sample engine.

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
