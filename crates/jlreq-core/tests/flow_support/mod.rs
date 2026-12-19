// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;

#[derive(Debug)]
pub(crate) enum FixtureError {
    Input(jlreq_core::InputError),
    Composition(jlreq_core::ComposeError),
    Missing(&'static str),
    Mismatch(String),
}

impl fmt::Display for FixtureError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(error) => error.fmt(output),
            Self::Composition(error) => error.fmt(output),
            Self::Missing(what) => write!(output, "missing fixture value: {what}"),
            Self::Mismatch(what) => output.write_str(what),
        }
    }
}

impl From<jlreq_core::InputError> for FixtureError {
    fn from(error: jlreq_core::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<jlreq_core::ComposeError> for FixtureError {
    fn from(error: jlreq_core::ComposeError) -> Self {
        Self::Composition(error)
    }
}

pub(crate) fn refused<T: fmt::Debug, E>(
    result: Result<T, E>,
    context: &str,
) -> Result<E, FixtureError> {
    match result {
        Err(error) => Ok(error),
        Ok(value) => Err(FixtureError::Mismatch(format!(
            "{context}: expected refusal, accepted {value:?}"
        ))),
    }
}

macro_rules! ensure {
    ($condition:expr $(,)?) => {
        ensure!($condition, "{}", stringify!($condition))
    };
    ($condition:expr, $($context:tt)+) => {
        let satisfied: bool = $condition;
        if !satisfied {
            return Err(FixtureError::Mismatch(format!($($context)+)));
        }
    };
}

macro_rules! ensure_eq {
    ($actual:expr, $expected:expr $(,)?) => {
        ensure_eq!($actual, $expected, "{}", stringify!($actual))
    };
    ($actual:expr, $expected:expr, $($context:tt)+) => {{
        let observed = &$actual;
        let required = &$expected;
        if observed != required {
            return Err(FixtureError::Mismatch(format!(
                "{}: observed {observed:?}, expected {required:?}",
                format_args!($($context)+),
            )));
        }
    }};
}

pub(crate) use ensure;
pub(crate) use ensure_eq;
