// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

#[derive(Debug)]
pub(crate) enum FixtureError {
    Layout(jlreq::LayoutError),
    Mismatch(String),
}

impl fmt::Display for FixtureError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Layout(error) => error.fmt(output),
            Self::Mismatch(message) => output.write_str(message),
        }
    }
}

impl From<jlreq::LayoutError> for FixtureError {
    fn from(error: jlreq::LayoutError) -> Self {
        Self::Layout(error)
    }
}

impl std::error::Error for FixtureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Layout(error) => Some(error),
            Self::Mismatch(_) => None,
        }
    }
}
