// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The runner's stages, one module each: parsing the command line, reading a suite, driving an engine process, and comparing its answers.
//!
//! The protocol constants and the limits they share stay at the root, where every stage reaches them.

use std::fmt;

use crate::transport::ReadError;
use crate::validation::ValidationError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunnerError {
    Message(String),
    Read(ReadError),
    Validation(ValidationError),
}

impl From<String> for RunnerError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for RunnerError {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

impl From<ValidationError> for RunnerError {
    fn from(error: ValidationError) -> Self {
        Self::Validation(error)
    }
}

impl From<ReadError> for RunnerError {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

impl fmt::Display for RunnerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(message) => formatter.write_str(message),
            Self::Read(error) => fmt::Display::fmt(error, formatter),
            Self::Validation(error) => fmt::Display::fmt(error, formatter),
        }
    }
}

pub(crate) mod cli;
pub(crate) mod compare;
pub(crate) mod process;
pub(crate) mod suite;
