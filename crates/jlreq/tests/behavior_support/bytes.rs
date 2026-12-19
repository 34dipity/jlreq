// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

const BYTE_ESCAPE: char = '\u{10ffff}';

fn hex_digit(nibble: u8) -> char {
    match char::from_digit(u32::from(nibble), 16) {
        Some(digit) => digit,
        None => '\u{fffd}',
    }
}

pub(crate) fn byte_text(bytes: &[u8]) -> String {
    match core::str::from_utf8(bytes) {
        Ok(text) if text.starts_with(BYTE_ESCAPE) => {
            let mut escaped = String::new();
            escaped.push(BYTE_ESCAPE);
            escaped.push_str(text);
            escaped
        },
        Ok(text) => text.to_owned(),
        Err(_) => {
            let mut escaped = String::new();
            escaped.push(BYTE_ESCAPE);
            for byte in bytes {
                escaped.push(hex_digit(byte >> 4));
                escaped.push(hex_digit(byte & 0x0f));
            }
            escaped
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{BYTE_ESCAPE, byte_text};

    #[test]
    fn byte_text_preserves_utf8_and_separates_escaped_inputs() {
        assert_eq!(byte_text("日本語".as_bytes()), "日本語");
        assert_eq!(byte_text(&[0xff]), format!("{BYTE_ESCAPE}ff"));
        assert_eq!(
            byte_text(format!("{BYTE_ESCAPE}text").as_bytes()),
            format!("{BYTE_ESCAPE}{BYTE_ESCAPE}text")
        );

        let encodings: BTreeSet<String> =
            (u8::MIN..=u8::MAX).map(|byte| byte_text(&[byte])).collect();
        assert_eq!(encodings.len(), usize::from(u8::MAX) + 1);
    }
}
