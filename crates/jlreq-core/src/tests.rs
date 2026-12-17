// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Errors that preserve the failed check in the core fixtures.

use alloc::string::String;

#[derive(Debug)]
pub(crate) enum FixtureError {
    Input(crate::InputError),
    Compose(crate::ComposeError),
    Style(crate::style::StyleError),
    Missing(&'static str),
    Difference(String),
}

impl core::fmt::Display for FixtureError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::Style(error) => error.fmt(formatter),
            Self::Missing(message) => formatter.write_str(message),
            Self::Difference(message) => formatter.write_str(message),
        }
    }
}

impl core::error::Error for FixtureError {}

impl From<crate::InputError> for FixtureError {
    fn from(error: crate::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<crate::ComposeError> for FixtureError {
    fn from(error: crate::ComposeError) -> Self {
        Self::Compose(error)
    }
}

impl From<crate::style::StyleError> for FixtureError {
    fn from(error: crate::style::StyleError) -> Self {
        Self::Style(error)
    }
}

impl From<&'static str> for FixtureError {
    fn from(message: &'static str) -> Self {
        Self::Missing(message)
    }
}

impl From<String> for FixtureError {
    fn from(message: String) -> Self {
        Self::Difference(message)
    }
}
