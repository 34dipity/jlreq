// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Minimal, total readers for the SFNT tables the facade consumes directly.
//!
//! HarfRust exposes tables only through the traits of `read-fonts`, so these readers find and read them without that dependency.
//! Every read is bounds-checked and every arithmetic step is explicit: font bytes are attacker-controlled threat-model input, so a malformed table must yield `None`, never a panic.

/// Windows platform identifier in the `name` table.
const PLATFORM_WINDOWS: u16 = 3;
/// Unicode platform identifier in the `name` table.
const PLATFORM_UNICODE: u16 = 0;
/// Macintosh platform identifier in the `name` table.
const PLATFORM_MACINTOSH: u16 = 1;
/// Windows US-English language identifier.
const LANGUAGE_WINDOWS_ENGLISH_US: u16 = 0x0409;
/// Typographic family name identifier.
const NAME_TYPOGRAPHIC_FAMILY: u16 = 16;
/// Legacy family name identifier.
const NAME_FAMILY: u16 = 1;
const COLLECTION_VERSION_END: usize = 8;
const COLLECTION_SIGNATURE_BYTES: usize = 12;
const DIRECTORY_HEADER_BYTES: usize = 12;
const TABLE_RECORD_BYTES: usize = 16;
const NAME_TABLE_HEADER_BYTES: usize = 6;
const NAME_RECORD_BYTES: usize = 12;

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let tail = data.get(offset..)?;
    let [high, low, ..] = tail else {
        return None;
    };
    Some(u16::from_be_bytes([*high, *low]))
}

fn read_i16(data: &[u8], offset: usize) -> Option<i16> {
    read_u16(data, offset).map(|value| i16::from_be_bytes(value.to_be_bytes()))
}

fn index(value: u32) -> Option<usize> {
    match usize::try_from(value) {
        Ok(index) => Some(index),
        Err(_) => None,
    }
}

/// A list of offsets behind its count, and the data after the list.
fn counted_offsets(data: &[u8]) -> Option<(&[[u8; 4]], &[u8])> {
    let (count, rest) = data.split_first_chunk::<4>()?;
    let length = index(u32::from_be_bytes(*count))?.checked_mul(4)?;
    let (offsets, rest) = rest.split_at_checked(length)?;
    Some((offsets.as_chunks::<4>().0, rest))
}

/// The offsets of the table directories in a collection.
///
/// From minor version 1 on, the list after the first one replaces it, and version 2 keeps its signature between them.
fn collection_offsets(file: &[u8]) -> Option<&[[u8; 4]]> {
    let version = (read_u16(file, 4)?, read_u16(file, 6)?);
    let (first, rest) = counted_offsets(file.get(COLLECTION_VERSION_END..)?)?;
    let later = match version {
        (1, 1..) => rest,
        (2, 1..) => rest.get(COLLECTION_SIGNATURE_BYTES..)?,
        _ => return Some(first),
    };
    counted_offsets(later).map(|(offsets, _)| offsets)
}

/// The file from the table directory of one face onward.
fn face_directory(file: &[u8], face_index: u32) -> Option<&[u8]> {
    if !file.starts_with(b"ttcf") {
        return (face_index == 0).then_some(file);
    }
    let offset = collection_offsets(file)?.get(index(face_index)?)?;
    file.get(index(u32::from_be_bytes(*offset))?..)
}

/// The bytes of the first table that carries `tag` in the face at `face_index`.
pub(crate) fn table(file: &[u8], face_index: u32, tag: [u8; 4]) -> Option<&[u8]> {
    let (header, records) =
        face_directory(file, face_index)?.split_first_chunk::<DIRECTORY_HEADER_BYTES>()?;
    let [_, _, _, _, count_high, count_low, ..] = *header;
    let count = usize::from(u16::from_be_bytes([count_high, count_low]));
    let records = records.as_chunks::<TABLE_RECORD_BYTES>().0.get(..count)?;
    let record = records.iter().find(|record| record.starts_with(&tag))?;
    let [.., o0, o1, o2, o3, l0, l1, l2, l3] = *record;
    let start = index(u32::from_be_bytes([o0, o1, o2, o3]))?;
    let length = index(u32::from_be_bytes([l0, l1, l2, l3]))?;
    if start == 0 {
        return None;
    }
    file.get(start..)?.get(..length)
}

fn decode_utf16_be(bytes: &[u8]) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair));
    match char::decode_utf16(units).collect::<Result<String, _>>() {
        Ok(decoded) => Some(decoded),
        Err(_) => None,
    }
}

fn decode_ascii(bytes: &[u8]) -> Option<String> {
    let mut decoded = String::with_capacity(bytes.len());
    for &byte in bytes {
        if !byte.is_ascii() {
            return None;
        }
        decoded.push(char::from(byte));
    }
    Some(decoded)
}

const fn record_rank(name_id: u16, platform: u16, language: u16) -> Option<(u8, u8)> {
    let name_rank = match name_id {
        NAME_TYPOGRAPHIC_FAMILY => 0,
        NAME_FAMILY => 1,
        _ => return None,
    };
    let platform_rank = match platform {
        PLATFORM_WINDOWS if language == LANGUAGE_WINDOWS_ENGLISH_US => 0,
        PLATFORM_WINDOWS => 1,
        PLATFORM_UNICODE => 2,
        PLATFORM_MACINTOSH => 3,
        _ => return None,
    };
    Some((name_rank, platform_rank))
}

#[derive(Debug, Clone, Copy)]
struct NameRecord {
    platform: u16,
    encoding: u16,
    language: u16,
    name_id: u16,
    length: u16,
    offset: u16,
}

impl NameRecord {
    const fn read(bytes: [u8; 12]) -> Self {
        let [p0, p1, e0, e1, l0, l1, n0, n1, z0, z1, o0, o1] = bytes;
        Self {
            platform: u16::from_be_bytes([p0, p1]),
            encoding: u16::from_be_bytes([e0, e1]),
            language: u16::from_be_bytes([l0, l1]),
            name_id: u16::from_be_bytes([n0, n1]),
            length: u16::from_be_bytes([z0, z1]),
            offset: u16::from_be_bytes([o0, o1]),
        }
    }
}

struct NameTable<'a> {
    records: &'a [[u8; 12]],
    storage: &'a [u8],
}

impl<'a> NameTable<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        let [
            _,
            _,
            count_high,
            count_low,
            offset_high,
            offset_low,
            body @ ..,
        ] = data
        else {
            return None;
        };
        let count = usize::from(u16::from_be_bytes([*count_high, *count_low]));
        let absolute_offset = usize::from(u16::from_be_bytes([*offset_high, *offset_low]));
        absolute_offset
            .checked_sub(NAME_TABLE_HEADER_BYTES)
            .and_then(|offset| {
                let (before_storage, storage) = body.split_at_checked(offset)?;
                let records = before_storage
                    .as_chunks::<NAME_RECORD_BYTES>()
                    .0
                    .get(..count)?;
                Some(Self { records, storage })
            })
    }

    fn bytes(&self, record: NameRecord) -> Option<&'a [u8]> {
        self.storage
            .get(usize::from(record.offset)..)?
            .get(..usize::from(record.length))
    }
}

fn select_name<T>(data: &[u8], mut decode: impl FnMut(u16, u16, &[u8]) -> Option<T>) -> Option<T> {
    let table = NameTable::read(data)?;
    table
        .records
        .iter()
        .filter_map(|bytes| {
            let record = NameRecord::read(*bytes);
            let rank = record_rank(record.name_id, record.platform, record.language)?;
            let candidate = decode(record.platform, record.encoding, table.bytes(record)?)?;
            Some((rank, candidate))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, family)| family)
}

pub(crate) fn family_from_name_table(data: &[u8]) -> Option<String> {
    select_name(data, |platform, encoding, bytes| {
        let candidate = match platform {
            PLATFORM_WINDOWS | PLATFORM_UNICODE => decode_utf16_be(bytes),
            PLATFORM_MACINTOSH if encoding == 0 => decode_ascii(bytes),
            _ => None,
        }?;
        (!candidate.trim().is_empty()).then_some(candidate)
    })
}

/// Em-relative design metrics assembled from `head`, `hhea`, `OS/2`, and `post`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RawMetrics {
    pub(crate) units_per_em: u16,
    pub(crate) ascent: i16,
    pub(crate) descent: i16,
    pub(crate) line_gap: i16,
    pub(crate) x_height: Option<i16>,
    pub(crate) cap_height: Option<i16>,
    pub(crate) underline_position: Option<i16>,
    pub(crate) underline_thickness: Option<i16>,
}

/// Assemble design metrics from raw table bytes.
///
/// `head` and `hhea` are required; `OS/2` typographic values replace the `hhea` ascent/descent/line-gap when present, and `OS/2` version 2 or later additionally supplies x-height and cap height.
/// `post` supplies the underline geometry.
/// A zero `unitsPerEm` is rejected because every consumer divides by it.
pub(crate) fn metrics_from_tables(
    head: Option<&[u8]>,
    hhea: Option<&[u8]>,
    os2: Option<&[u8]>,
    post: Option<&[u8]>,
) -> Option<RawMetrics> {
    let units_per_em = read_u16(head?, 18)?;
    if units_per_em == 0 {
        return None;
    }
    let hhea = hhea?;
    let mut metrics = RawMetrics {
        units_per_em,
        ascent: read_i16(hhea, 4)?,
        descent: read_i16(hhea, 6)?,
        line_gap: read_i16(hhea, 8)?,
        x_height: None,
        cap_height: None,
        underline_position: None,
        underline_thickness: None,
    };
    if let Some(os2) = os2
        && let (Some(version), Some(ascent), Some(descent), Some(line_gap)) = (
            read_u16(os2, 0),
            read_i16(os2, 68),
            read_i16(os2, 70),
            read_i16(os2, 72),
        )
    {
        metrics.ascent = ascent;
        metrics.descent = descent;
        metrics.line_gap = line_gap;
        if version >= 2 {
            metrics.x_height = read_i16(os2, 86);
            metrics.cap_height = read_i16(os2, 88);
        }
    }
    if let Some(post) = post {
        metrics.underline_position = read_i16(post, 8);
        metrics.underline_thickness = read_i16(post, 10);
    }
    Some(metrics)
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
mod tests {
    use super::{
        LANGUAGE_WINDOWS_ENGLISH_US, NAME_FAMILY, NAME_TYPOGRAPHIC_FAMILY, PLATFORM_MACINTOSH,
        PLATFORM_UNICODE, PLATFORM_WINDOWS, RawMetrics, decode_ascii, decode_utf16_be,
        family_from_name_table, metrics_from_tables, read_u16, record_rank, table,
    };

    fn directory(records: &[(&[u8; 4], u32, u32)]) -> Vec<u8> {
        let mut bytes = vec![0, 1, 0, 0];
        bytes.extend(u16::try_from(records.len()).unwrap().to_be_bytes());
        bytes.extend([0; 6]);
        for (tag, offset, length) in records {
            bytes.extend(*tag);
            bytes.extend([0; 4]);
            bytes.extend(offset.to_be_bytes());
            bytes.extend(length.to_be_bytes());
        }
        bytes
    }

    fn name_table(records: &[(u16, u16, u16, u16, &[u8])]) -> Vec<u8> {
        let mut header = Vec::new();
        header.extend_from_slice(&0_u16.to_be_bytes());
        header.extend_from_slice(&u16::try_from(records.len()).unwrap().to_be_bytes());
        let storage = records
            .len()
            .checked_mul(12)
            .and_then(|r| r.checked_add(6))
            .unwrap();
        header.extend_from_slice(&u16::try_from(storage).unwrap().to_be_bytes());
        let mut storage_bytes = Vec::new();
        for (platform, encoding, language, name_id, bytes) in records {
            header.extend_from_slice(&platform.to_be_bytes());
            header.extend_from_slice(&encoding.to_be_bytes());
            header.extend_from_slice(&language.to_be_bytes());
            header.extend_from_slice(&name_id.to_be_bytes());
            header.extend_from_slice(&u16::try_from(bytes.len()).unwrap().to_be_bytes());
            header.extend_from_slice(&u16::try_from(storage_bytes.len()).unwrap().to_be_bytes());
            storage_bytes.extend_from_slice(bytes);
        }
        header.extend_from_slice(&storage_bytes);
        header
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    #[test]
    fn a_table_is_the_range_of_the_first_record_with_its_tag() {
        let mut file = directory(&[
            (b"post", 108, 2),
            (b"head", 110, 1),
            (b"head", 108, 3),
            (b"name", 4, 2),
            (b"hhea", 0, 3),
            (b"OS/2", 110, 2),
        ]);
        file.extend(b"abc");
        assert_eq!(table(&file, 0, *b"post"), Some(&b"ab"[..]));
        assert_eq!(table(&file, 0, *b"head"), Some(&b"c"[..]));
        assert_eq!(table(&file, 0, *b"name"), Some(&[0, 6][..]));
        for absent in [b"hhea", b"OS/2", b"morx"] {
            assert_eq!(table(&file, 0, *absent), None);
        }
        assert_eq!(table(&file, 1, *b"name"), None);
        assert_eq!(table(&file[..107], 0, *b"name"), None);
    }

    #[test]
    fn a_collection_lists_the_directories_of_its_faces() {
        let mut file = b"ttcf\x00\x01\x00\x00\x00\x00\x00\x02".to_vec();
        file.extend([20_u32, 48].into_iter().flat_map(u32::to_be_bytes));
        file.extend(directory(&[(b"name", 1, 3)]));
        file.extend(directory(&[(b"name", 2, 2)]));
        assert_eq!(table(&file, 0, *b"name"), Some(&b"tcf"[..]));
        assert_eq!(table(&file, 1, *b"name"), Some(&b"cf"[..]));
        for (count, face_index) in [(1, 1), (255, 0)] {
            file[11] = count;
            assert_eq!(table(&file, face_index, *b"name"), None);
        }
    }

    #[test]
    fn a_later_collection_list_replaces_the_first() {
        for (major, signature) in [(1, &[][..]), (2, &[7; 12][..])] {
            let mut file = [b"ttcf", &[0, major, 0, 1][..], &[0, 0, 0, 1]].concat();
            let first = u32::try_from(28 + signature.len()).unwrap();
            file.extend(first.to_be_bytes());
            file.extend(signature);
            let list = file.len();
            let offsets = [2, first + 28, first];
            file.extend(offsets.into_iter().flat_map(u32::to_be_bytes));
            file.extend(directory(&[(b"name", 1, 3)]));
            file.extend(directory(&[(b"name", 2, 2)]));
            assert_eq!(table(&file, 0, *b"name"), Some(&b"cf"[..]));
            assert_eq!(table(&file, 1, *b"name"), Some(&b"tcf"[..]));
            file[list] = 255;
            assert_eq!(table(&file, 0, *b"name"), None);
            file[7] = 0;
            assert_eq!(table(&file, 0, *b"name"), Some(&b"tcf"[..]));
            assert_eq!(table(&file, 1, *b"name"), None);
        }
    }

    #[test]
    fn primitive_readers_reject_every_incomplete_value() {
        assert_eq!(read_u16(&[], 0_usize), None);
        assert_eq!(read_u16(&[1_u8], 0_usize), None);
        assert_eq!(read_u16(&[0_u8, 1_u8], usize::MAX), None);
        assert_eq!(read_u16(&[0_u8, 1_u8], 0_usize), Some(1_u16));
        assert_eq!(decode_utf16_be(b"odd"), None);
        assert_eq!(decode_ascii(&[0x80_u8]), None);
    }

    #[test]
    fn family_prefers_typographic_windows_english_and_falls_back_by_rank() {
        let windows_english = name_table(&[
            (3, 1, 0x0409, 1, &utf16("Legacy")),
            (3, 1, 0x0409, 16, &utf16("Typographic")),
        ]);
        assert_eq!(
            family_from_name_table(&windows_english).as_deref(),
            Some("Typographic")
        );

        let windows_japanese = name_table(&[(3, 1, 0x0411, 16, &utf16("日本語ファミリ"))]);
        assert_eq!(
            family_from_name_table(&windows_japanese).as_deref(),
            Some("日本語ファミリ")
        );

        let unicode_only = name_table(&[(0, 3, 0, 1, &utf16("Unicode Family"))]);
        assert_eq!(
            family_from_name_table(&unicode_only).as_deref(),
            Some("Unicode Family")
        );

        let mac_roman = name_table(&[(1, 0, 0, 1, b"Mac Family")]);
        assert_eq!(
            family_from_name_table(&mac_roman).as_deref(),
            Some("Mac Family")
        );

        let ranked = name_table(&[
            (1, 0, 0, 16, b"Mac Typographic"),
            (3, 1, 0x0411, 1, &utf16("Windows Legacy")),
            (0, 3, 0, 16, &utf16("Unicode Typographic")),
        ]);
        assert_eq!(
            family_from_name_table(&ranked).as_deref(),
            Some("Unicode Typographic")
        );

        let languages = name_table(&[
            (3, 1, 0x0411, 16, &utf16("日本語名")),
            (3, 1, 0x0409, 16, &utf16("English Name")),
        ]);
        assert_eq!(
            family_from_name_table(&languages).as_deref(),
            Some("English Name")
        );
        assert_eq!(
            record_rank(
                NAME_TYPOGRAPHIC_FAMILY,
                PLATFORM_WINDOWS,
                LANGUAGE_WINDOWS_ENGLISH_US
            ),
            Some((0, 0))
        );
        assert_eq!(
            record_rank(NAME_TYPOGRAPHIC_FAMILY, PLATFORM_WINDOWS, 0x0411),
            Some((0, 1))
        );
        assert_eq!(record_rank(NAME_FAMILY, PLATFORM_UNICODE, 0), Some((1, 2)));
        assert_eq!(
            record_rank(NAME_FAMILY, PLATFORM_MACINTOSH, 0),
            Some((1, 3))
        );
        assert_eq!(
            record_rank(2, PLATFORM_WINDOWS, LANGUAGE_WINDOWS_ENGLISH_US),
            None
        );
        assert_eq!(record_rank(NAME_FAMILY, 7, 0), None);
    }

    fn assert_malformed_name_tables_are_refused() {
        assert_eq!(family_from_name_table(&[]), None);
        assert_eq!(family_from_name_table(&[0, 0, 0]), None);

        let mut truncated = name_table(&[(3, 1, 0x0409, 16, &utf16("Family"))]);
        truncated[3] = 9;
        assert_eq!(family_from_name_table(&truncated), None);

        let mut out_of_bounds = name_table(&[(3, 1, 0x0409, 16, &utf16("Family"))]);
        let length_offset = 6 + 8;
        out_of_bounds[length_offset] = 0xff;
        assert_eq!(family_from_name_table(&out_of_bounds), None);

        let valid = name_table(&[(3, 1, 0x0409, 16, &utf16("Complete"))]);
        for end in 0..valid.len() {
            assert_eq!(family_from_name_table(&valid[..end]), None, "{end}");
        }
    }

    fn assert_unusable_name_records_are_refused() {
        for table in [
            name_table(&[(3, 1, 0x0409, 16, b"odd")]),
            name_table(&[(3, 1, 0x0409, 16, &utf16("  \t "))]),
            name_table(&[(3, 1, 0x0409, 16, &[0xd8, 0x00])]),
            name_table(&[(1, 0, 0, 16, &[0x83, 0x41])]),
            name_table(&[(1, 1, 0, 16, b"Mac Kanji")]),
            name_table(&[(7, 0, 0, 16, b"Custom")]),
            name_table(&[(3, 1, 0x0409, 2, &utf16("Subfamily"))]),
        ] {
            assert_eq!(family_from_name_table(&table), None);
        }
    }

    fn assert_name_fallbacks() {
        let keeps_winner = name_table(&[
            (3, 1, 0x0409, 16, &utf16("Winner")),
            (3, 1, 0x0409, 16, &utf16("Duplicate")),
            (0, 3, 0, 16, &utf16("Unicode")),
        ]);
        assert_eq!(
            family_from_name_table(&keeps_winner).as_deref(),
            Some("Winner")
        );

        let skipped_then_valid = name_table(&[
            (7, 0, 0, 16, b"Ignored"),
            (3, 1, 0x0409, 16, &utf16("Used")),
        ]);
        assert_eq!(
            family_from_name_table(&skipped_then_valid).as_deref(),
            Some("Used")
        );

        let undecodable_then_valid = name_table(&[
            (3, 1, 0x0409, 16, &[0xd8, 0x00]),
            (3, 1, 0x0409, 16, &utf16("Fallback")),
        ]);
        assert_eq!(
            family_from_name_table(&undecodable_then_valid).as_deref(),
            Some("Fallback")
        );
    }

    #[test]
    fn family_rejects_every_malformed_or_unusable_record() {
        assert_malformed_name_tables_are_refused();
        assert_unusable_name_records_are_refused();
        assert_name_fallbacks();
    }

    fn head_table(units_per_em: u16) -> Vec<u8> {
        let mut head = vec![0_u8; 54];
        head[18..20].copy_from_slice(&units_per_em.to_be_bytes());
        head
    }

    fn hhea_table(ascent: i16, descent: i16, line_gap: i16) -> Vec<u8> {
        let mut hhea = vec![0_u8; 36];
        hhea[4..6].copy_from_slice(&ascent.to_be_bytes());
        hhea[6..8].copy_from_slice(&descent.to_be_bytes());
        hhea[8..10].copy_from_slice(&line_gap.to_be_bytes());
        hhea
    }

    fn os2_table(version: u16, typo: (i16, i16, i16), heights: Option<(i16, i16)>) -> Vec<u8> {
        let mut os2 = vec![0_u8; 96];
        os2[0..2].copy_from_slice(&version.to_be_bytes());
        os2[68..70].copy_from_slice(&typo.0.to_be_bytes());
        os2[70..72].copy_from_slice(&typo.1.to_be_bytes());
        os2[72..74].copy_from_slice(&typo.2.to_be_bytes());
        if let Some((x_height, cap_height)) = heights {
            os2[86..88].copy_from_slice(&x_height.to_be_bytes());
            os2[88..90].copy_from_slice(&cap_height.to_be_bytes());
        }
        os2
    }

    fn post_table(position: i16, thickness: i16) -> Vec<u8> {
        let mut post = vec![0_u8; 32];
        post[8..10].copy_from_slice(&position.to_be_bytes());
        post[10..12].copy_from_slice(&thickness.to_be_bytes());
        post
    }

    fn assert_full_metrics(head: &[u8], hhea: &[u8], os2: &[u8], post: &[u8]) {
        let full = metrics_from_tables(Some(head), Some(hhea), Some(os2), Some(post)).unwrap();
        assert_eq!(
            full,
            RawMetrics {
                units_per_em: 1000,
                ascent: 760,
                descent: -240,
                line_gap: 0,
                x_height: Some(520),
                cap_height: Some(700),
                underline_position: Some(-100),
                underline_thickness: Some(50),
            }
        );
    }

    fn assert_optional_metric_tables(head: &[u8], hhea: &[u8], post: &[u8]) {
        let hhea_only = metrics_from_tables(Some(head), Some(hhea), None, None).unwrap();
        assert_eq!(
            hhea_only,
            RawMetrics {
                units_per_em: 1000,
                ascent: 800,
                descent: -200,
                line_gap: 90,
                x_height: None,
                cap_height: None,
                underline_position: None,
                underline_thickness: None,
            }
        );

        let old_os2 = os2_table(1, (750, -250, 10), Some((999, 999)));
        let v1 = metrics_from_tables(Some(head), Some(hhea), Some(&old_os2), None).unwrap();
        assert_eq!((v1.ascent, v1.descent, v1.line_gap), (750, -250, 10));
        assert_eq!((v1.x_height, v1.cap_height), (None, None));

        let v2 = metrics_from_tables(
            Some(head),
            Some(hhea),
            Some(&os2_table(2, (750, -250, 10), Some((510, 690)))),
            None,
        )
        .unwrap();
        assert_eq!((v2.x_height, v2.cap_height), (Some(510), Some(690)));

        let short_os2 = os2_table(4, (760, -240, 0), None)[..60].to_vec();
        let short = metrics_from_tables(Some(head), Some(hhea), Some(&short_os2), None).unwrap();
        assert_eq!((short.ascent, short.descent), (800, -200));

        let no_post = metrics_from_tables(Some(head), Some(hhea), None, Some(&post[..6])).unwrap();
        assert_eq!(no_post.underline_position, None);
        assert_eq!(no_post.underline_thickness, None);
    }

    fn assert_required_metric_tables(head: &[u8], hhea: &[u8]) {
        assert_eq!(metrics_from_tables(None, Some(hhea), None, None), None);
        assert_eq!(metrics_from_tables(Some(head), None, None, None), None);
        assert_eq!(
            metrics_from_tables(Some(&head_table(0)), Some(hhea), None, None),
            None
        );
        assert_eq!(
            metrics_from_tables(Some(&head[..10]), Some(hhea), None, None),
            None
        );
        assert_eq!(
            metrics_from_tables(Some(head), Some(&hhea[..6]), None, None),
            None
        );
        for end in 0..20_usize {
            assert_eq!(
                metrics_from_tables(Some(&head[..end]), Some(hhea), None, None),
                None,
                "head {end}"
            );
        }
        for end in 0..10_usize {
            assert_eq!(
                metrics_from_tables(Some(head), Some(&hhea[..end]), None, None),
                None,
                "hhea {end}"
            );
        }
    }

    #[test]
    fn metrics_prefer_os2_typo_values_and_require_head_and_hhea() {
        let head = head_table(1000);
        let hhea = hhea_table(800, -200, 90);
        let os2 = os2_table(4, (760, -240, 0), Some((520, 700)));
        let post = post_table(-100, 50);
        assert_full_metrics(&head, &hhea, &os2, &post);
        assert_optional_metric_tables(&head, &hhea, &post);
        assert_required_metric_tables(&head, &hhea);
    }
}
