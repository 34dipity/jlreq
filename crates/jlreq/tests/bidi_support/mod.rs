// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

pub(crate) use crate::condition_support::ensure;
pub(crate) use crate::equality_support::ensure_eq;

#[derive(Debug)]
pub(crate) enum FixtureError {
    Layout(jlreq::LayoutError),
    Missing(&'static str),
    Overflow(&'static str),
    UnsupportedMode,
    Mismatch(String),
}

impl fmt::Display for FixtureError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Layout(error) => error.fmt(output),
            Self::Missing(what) => write!(output, "missing fixture value: {what}"),
            Self::Overflow(what) => write!(output, "fixture coordinate overflow: {what}"),
            Self::UnsupportedMode => output.write_str("unsupported fixture writing mode"),
            Self::Mismatch(what) => output.write_str(what),
        }
    }
}

impl From<jlreq::LayoutError> for FixtureError {
    fn from(error: jlreq::LayoutError) -> Self {
        Self::Layout(error)
    }
}
