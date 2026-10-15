// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

macro_rules! check {
    ($condition:expr, $($context:tt)+) => {{
        let satisfied: bool = $condition;
        if !satisfied {
            return Err(format!($($context)+).into());
        }
    }};
}

pub(crate) use check;
