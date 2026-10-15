// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Specification pipeline failures.

use std::fmt;

/// Specification input or output formatting failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpecificationError {
    InvalidInput(String),
    Formatting {
        context: &'static str,
        line: Option<usize>,
        source: fmt::Error,
    },
}

impl SpecificationError {
    /// Report a formatting failure at its output boundary.
    pub(crate) const fn formatting(context: &'static str, source: fmt::Error) -> Self {
        Self::Formatting {
            context,
            line: None,
            source,
        }
    }

    /// Report a formatting failure at its source row.
    pub(crate) const fn formatting_at(
        context: &'static str,
        line: usize,
        source: fmt::Error,
    ) -> Self {
        Self::Formatting {
            context,
            line: Some(line),
            source,
        }
    }
}

#[cfg(test)]
impl SpecificationError {
    /// Whether the message contains `text`.
    pub(crate) fn contains(&self, text: &str) -> bool {
        match self {
            Self::InvalidInput(message) => message.contains(text),
            Self::Formatting { .. } => self.to_string().contains(text),
        }
    }
}

impl From<String> for SpecificationError {
    fn from(message: String) -> Self {
        Self::InvalidInput(message)
    }
}

impl From<&str> for SpecificationError {
    fn from(message: &str) -> Self {
        Self::InvalidInput(message.to_owned())
    }
}

impl fmt::Display for SpecificationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(message) => formatter.write_str(message),
            Self::Formatting {
                context,
                line,
                source,
            } => {
                if let Some(line) = line {
                    write!(formatter, "line {line}: ")?;
                }
                write!(formatter, "{context}: output formatting failed: {source}")
            },
        }
    }
}

impl std::error::Error for SpecificationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidInput(_) => None,
            Self::Formatting { source, .. } => Some(source),
        }
    }
}
