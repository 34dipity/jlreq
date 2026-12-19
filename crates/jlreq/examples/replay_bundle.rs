// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Write a layout to one file, and compose it again from that file alone.
//!
//! This is the shape a layout disagreement should be reported in: a maintainer who has the bundle and the same faces composes exactly what you saw, rather than reconstructing it from a description.
//! Run it as
//!
//! ```text
//! cargo run --example replay_bundle -- <font path> [bundle path]
//! ```
//!
//! and it writes the bundle, reads it back, and reports whether the replayed layout is the one it started from.

mod arguments;

use std::error::Error;
use std::ops::Range;

use jlreq::{
    DocumentBuilder, FontLibrary, LayoutOptions, RubyKind, RubyOptions, WritingMode, replay,
};

const RUBY_BASE_RANGE: Range<usize> = 0..9;
const LINE_EXTENT: f32 = 160.0;
const FONT_SIZE: f32 = 16.0;

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = arguments::read();
    let font = arguments
        .next()
        .ok_or("pass a TTF, OTF, or TTC path, and optionally where to write the bundle")?;
    let destination = arguments.next();

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(&font)?)?;

    let mut builder = DocumentBuilder::new("東京都の組版。\n本当ですか？そうです。");
    builder.mandatory_break("東京都の組版。".len())?;
    builder.ruby(
        RUBY_BASE_RANGE,
        "とうきょうと",
        RubyOptions::new(RubyKind::Group),
    )?;
    let document = builder.build()?;
    let options =
        LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?.with_writing_mode(WritingMode::VerticalRl);

    let bundle = replay::write(&document, &options, &fonts);
    match destination {
        Some(path) => {
            #[expect(
                clippy::disallowed_methods,
                reason = "The replay example writes a file only when the caller supplies a destination."
            )]
            std::fs::write(&path, &bundle)?;
            println!("wrote {} byte(s) to {path}", bundle.len());
        },
        None => print!("{bundle}"),
    }

    let read = replay::read(&bundle)?;
    if !read.matches_fonts(&fonts) {
        for face in read.mismatched_faces(&fonts) {
            eprintln!(
                "this library differs at {:?} ({} byte(s))",
                face.family(),
                face.byte_length()
            );
        }
        return Err("the font library differs from the captured state".into());
    }
    let replayed = read.replay(&fonts)?;
    let original = jlreq::layout_document(&document, &fonts, options)?;
    println!(
        "replayed {} line(s); identical to the original: {}",
        replayed.lines().len(),
        replayed == original
    );

    let wanted = |held: &replay::Bundle| {
        held.replay(&fonts)
            .is_ok_and(|layout| layout.lines().len() > 1)
    };
    if wanted(&read) {
        let shrunk = replay::shrink(&read, wanted);
        println!(
            "reduced to {} byte(s) of text after {} candidate(s), {} kept in {} round(s){}",
            shrunk.bundle().document().text().len(),
            shrunk.tried(),
            shrunk.kept(),
            shrunk.rounds(),
            if shrunk.is_exhausted() {
                " (budget exhausted)"
            } else {
                ""
            }
        );
        println!(
            "{}",
            replay::write(
                shrunk.bundle().document(),
                shrunk.bundle().options(),
                &fonts
            )
        );
    }
    Ok(())
}
