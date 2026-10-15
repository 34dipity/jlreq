// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

macro_rules! ensure_ne {
    ($actual:expr, $expected:expr $(, $($context:tt)+)?) => {{
        match (&$actual, &$expected) {
            (observed, excluded) if observed == excluded => {
                let context = stringify!($actual).to_owned();
                $(let context = format!("{context}: {}", format_args!($($context)+));)?
                return Err(FixtureError::Mismatch(format!(
                    "{context}: observed {observed:?}, excluded {excluded:?}",
                )).into());
            },
            _ => {},
        }
    }};
}

pub(crate) use ensure_ne;
