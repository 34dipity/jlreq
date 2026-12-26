// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Ask why a layout came out as it did, instead of reading coordinates and guessing.

mod arguments;

use std::error::Error;

use jlreq::trace::{Categories, DocumentTrace, Fact};
use jlreq::{
    FontLibrary, FontSize, LayoutContext, LayoutEngine, LayoutOptions, LineExtent, ResourceLimits,
};

fn main() -> Result<(), Box<dyn Error>> {
    let path = arguments::read()
        .next()
        .ok_or("pass a TTF, OTF, or TTC path")?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(path)?)?;
    let mut engine = LayoutEngine::new();
    let text = "日本語の組版、その理由。\n二つ目の段落。";
    let size = FontSize::try_new(16.0)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, size);

    let mut trace = DocumentTrace::new();
    let context = LayoutContext::new(&fonts, options.clone());
    let layout = engine.layout_traced(text, context, &mut trace)?;
    println!(
        "{} line(s), {} event(s)",
        layout.lines().len(),
        trace.events().len()
    );
    print!("{trace}");

    let mut faces =
        DocumentTrace::with_categories(Categories::FACES, jlreq::core::trace::Categories::NONE);
    let face_layout = engine.layout_traced(
        text,
        LayoutContext::new(&fonts, options.clone()),
        &mut faces,
    )?;
    if face_layout != layout {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "changing trace categories changed the layout",
        )
        .into());
    }
    for event in faces.events() {
        let source = text
            .get(event.site().bytes())
            .ok_or("invalid event range")?;
        if let Fact::FaceChosen {
            family,
            position,
            candidates,
            ..
        } = event.fact()
        {
            println!("{source:?} was covered by {family:?}, candidate {position} of {candidates}");
        } else if let Fact::FaceFallback {
            family, candidates, ..
        } = event.fact()
        {
            println!(
                "{source:?} is covered by none of the {candidates} candidate(s); \
                 {family:?} kept its .notdef"
            );
        } else {
            println!("{source:?}: {kind}", kind = event.fact().kind());
        }
    }

    let mut overfull = DocumentTrace::new();
    let narrow = LayoutOptions::new(LineExtent::try_new(4.0)?, size);
    let tight = engine.layout_traced("組版", LayoutContext::new(&fonts, narrow), &mut overfull)?;
    for diagnostic in tight.diagnostics() {
        println!("{}: {}", diagnostic.code(), diagnostic.message());
    }
    for event in overfull.events() {
        if event.kind() == "line.fit" {
            println!("  because {event}");
        }
    }

    let mut refused = DocumentTrace::new();
    let starved = options.with_limits(ResourceLimits::default().with_max_glyphs(1));
    match engine.layout_traced("組版", LayoutContext::new(&fonts, starved), &mut refused) {
        Ok(_) => println!("unexpectedly fit within one glyph"),
        Err(error) => println!(
            "error {code} after {count} recorded decision(s)",
            code = error.code(),
            count = refused.events().len()
        ),
    }
    Ok(())
}
