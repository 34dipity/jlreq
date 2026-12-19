// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

macro_rules! check_eq {
    ($actual:expr, $expected:expr $(, $($context:tt)+)?) => {{
        let observed = &$actual;
        let required = &$expected;
        if observed != required {
            let message = format!(
                "{}: observed {observed:?}, expected {required:?}",
                stringify!($actual),
            );
            $(let message = format!("{message}: {}", format_args!($($context)+));)?
            return Err(message.into());
        }
    }};
}

pub(crate) use check_eq;
