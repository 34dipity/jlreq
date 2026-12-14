// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[kani::proof]
#[kani::unwind(7)]
fn the_reader_counts_only_consumed_line_feeds() {
    let bytes @ [a, b, c]: [u8; 3] = kani::any();
    let mut reader = super::Reader {
        bytes: &bytes,
        remaining: &bytes,
    };
    reader.bump();
    reader.bump();
    let line = reader.fault("").line;
    let expected = 1 + usize::from(a == b'\n') + usize::from(b == b'\n');
    kani::assert(
        line == expected && reader.peek() == Some(c),
        "jlreq-law-assertion:next-byte",
    );
    reader.bump();
    reader.bump();
    kani::assert(reader.peek().is_none(), "jlreq-law-assertion:end");
    kani::cover!(line == 3, "jlreq-law-branch:two-feeds");
    kani::cover!(line == 1 && c == b'\n', "jlreq-law-branch:unread-feed");
    kani::cover!(line == 2 && a == b'\r', "jlreq-law-branch:crlf");
    kani::cover!(true, "jlreq-law-reached");
}
