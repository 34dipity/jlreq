// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    PLATFORM_MACINTOSH, PLATFORM_UNICODE, PLATFORM_WINDOWS, read_i16, read_u16, select_name, table,
};

fn short_table() -> ([u8; 24], usize) {
    const MAX_SHORT_TABLE_LENGTH: u8 = 24;
    let bytes: [u8; 24] = kani::any();
    let length: u8 = kani::any();
    kani::assume(length <= MAX_SHORT_TABLE_LENGTH);
    (bytes, usize::from(length))
}

#[kani::proof]
fn two_byte_readers_accept_exactly_complete_words() {
    let (bytes, length) = short_table();
    let offset = usize::from(kani::any::<u8>());
    let data = bytes.get(..length).unwrap_or_default();
    let fits = offset.checked_add(2_usize).is_some_and(|end| end <= length);
    let unsigned = read_u16(data, offset);
    let signed = read_i16(data, offset);

    kani::assert(
        unsigned.is_some() == fits,
        "jlreq-law-assertion:u16-reader-accepts-exactly-two-present-bytes",
    );
    kani::assert(
        signed.is_some() == fits,
        "jlreq-law-assertion:i16-reader-accepts-exactly-two-present-bytes",
    );
    kani::assert(
        unsigned.map(|value| i16::from_be_bytes(value.to_be_bytes())) == signed,
        "jlreq-law-assertion:signed-and-unsigned-readers-share-the-same-bits",
    );

    kani::cover!(fits, "jlreq-law-branch:a-complete-word-is-read");
    kani::cover!(!fits, "jlreq-law-branch:a-truncated-word-is-refused");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(5)]
fn a_table_of_a_short_file_lies_inside_it() {
    const MAX_FILE_LENGTH: u8 = 60;
    let bytes: [u8; 60] = kani::any();
    let length: u8 = kani::any();
    kani::assume(length <= MAX_FILE_LENGTH);
    let file = bytes.get(..usize::from(length)).unwrap_or_default();
    let found = table(file, kani::any(), kani::any());
    let collection = file.starts_with(b"ttcf");

    kani::assert(
        found.is_none_or(|table| table.len() <= file.len()),
        "jlreq-law-assertion:a-found-table-is-inside-the-file",
    );

    kani::cover!(
        found.is_some() && collection,
        "jlreq-law-branch:a-face-of-a-collection-holds-a-table"
    );
    kani::cover!(
        found.is_some() && !collection,
        "jlreq-law-branch:a-single-face-holds-a-table"
    );
    kani::cover!(found.is_none(), "jlreq-law-branch:a-table-is-absent");
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
#[kani::unwind(4)]
fn short_name_table_selection_is_total() {
    let (bytes, length) = short_table();
    let data = bytes.get(..length).unwrap_or_default();
    let family = select_name(data, |platform, encoding, bytes| match platform {
        PLATFORM_WINDOWS | PLATFORM_UNICODE
            if !bytes.is_empty() && bytes.len().is_multiple_of(2_usize) =>
        {
            Some(bytes.len())
        },
        PLATFORM_MACINTOSH if encoding == 0_u16 && !bytes.is_empty() => Some(bytes.len()),
        _ => None,
    });

    kani::assert(
        family.is_none_or(|name_length| name_length <= length),
        "jlreq-law-assertion:a-selected-name-is-inside-the-table",
    );

    kani::cover!(
        family.is_none(),
        "jlreq-law-branch:a-short-table-is-refused"
    );
    kani::cover!(
        family.is_some(),
        "jlreq-law-branch:a-short-table-is-decoded"
    );
    kani::cover!(true, "jlreq-law-reached");
}
