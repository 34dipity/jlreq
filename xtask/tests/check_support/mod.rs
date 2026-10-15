// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

pub(crate) fn context(default: &str, supplied: &[::std::fmt::Arguments<'_>]) -> String {
    supplied
        .first()
        .map_or_else(|| default.to_owned(), ToString::to_string)
}

macro_rules! ensure {
    ($condition:expr $(, $($context:tt)+)?) => {
        let satisfied: bool = $condition;
        if !satisfied {
            return Err(::std::io::Error::other($crate::check_support::context(
                stringify!($condition), &[$(format_args!($($context)+))?],
            )).into());
        }
    };
}

macro_rules! ensure_eq {
    ($actual:expr, $expected:expr $(, $($context:tt)+)?) => {{
        match (&$actual, &$expected) {
            (observed, required) if observed != required => {
                    return Err(::std::io::Error::other(format!(
                        "{}: observed {observed:?}, expected {required:?}",
                        $crate::check_support::context(
                            stringify!($actual), &[$(format_args!($($context)+))?],
                        ),
                    )).into());
            },
            _ => {},
        }
    }};
}

pub(crate) use ensure;
pub(crate) use ensure_eq;
