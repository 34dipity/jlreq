// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[kani::proof]
fn one_scalar_advances_to_the_end_exactly_once() {
    let scalar: char = kani::any();
    let mut storage = [0_u8; 4];
    let text = scalar.encode_utf8(&mut storage);
    let mut cursor = super::Cursor::new(text);
    cursor.bump();
    kani::assert(
        cursor.at() == scalar.len_utf8(),
        "jlreq-law-assertion:width",
    );
    cursor.bump();
    kani::assert(cursor.at() == text.len(), "jlreq-law-assertion:eof");
    cursor.skip(kani::any());
    kani::assert(cursor.at() == text.len(), "jlreq-law-assertion:past-end");
    kani::cover!(scalar == '\\', "jlreq-law-branch:escape");
    kani::cover!(text.len() == 2, "jlreq-law-branch:two");
    kani::cover!(text.len() == 3, "jlreq-law-branch:three");
    kani::cover!(text.len() == 4, "jlreq-law-branch:four");
    kani::cover!(true, "jlreq-law-reached");
}
