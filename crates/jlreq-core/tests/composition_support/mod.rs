// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use jlreq_core::{ComposeError, InputError};
use std::fmt;

#[derive(Debug)]
pub(crate) enum FixtureError {
    Input(InputError),
    Composition(ComposeError),
}

impl From<InputError> for FixtureError {
    fn from(error: InputError) -> Self {
        Self::Input(error)
    }
}

impl From<ComposeError> for FixtureError {
    fn from(error: ComposeError) -> Self {
        Self::Composition(error)
    }
}

impl fmt::Display for FixtureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(error) => error.fmt(formatter),
            Self::Composition(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for FixtureError {}
