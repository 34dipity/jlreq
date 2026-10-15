// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

macro_rules! check {
    ($condition:expr $(, $($context:tt)+)?) => {{
        let satisfied: bool = $condition;
        if !satisfied {
            let message = stringify!($condition).to_owned();
            $(let message = format!("{message}: {}", format_args!($($context)+));)?
            return Err(message.into());
        }
    }};
}

pub(crate) use check;
