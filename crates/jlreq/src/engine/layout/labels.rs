// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Shape label text after page breaks, retaining one font map and one call budget.

use super::{
    Alignment, CallState, DocumentBuilder, DocumentTrace, LayoutEngine, LayoutOptions, LayoutState,
    ParagraphSite, WritingMode, assign_line_metadata, paragraph_segments, plan_paragraph,
};
use crate::pages::label_error;
use crate::units::{Positive26_6, block_offset, raw_block_extent};
use crate::{FontSize, LayoutError, LineExtent, PageFormat, PageLabel, PageLabels};

fn label_options(
    body: &LayoutOptions,
    format: PageFormat,
    labels: &PageLabels,
    position: crate::LabelPosition,
) -> Result<LayoutOptions, LayoutError> {
    let (width, height) = format.grid.dimensions(body.writing_mode);
    let vertical = position == crate::LabelPosition::ForeEdge;
    let measure =
        Positive26_6::from_raw(if vertical { height } else { width }).ok_or_else(label_error)?;
    let mut options = LayoutOptions::new(LineExtent(measure), FontSize(labels.size));
    options.writing_mode = if vertical {
        WritingMode::VerticalRl
    } else {
        WritingMode::HorizontalTb
    };
    options.alignment = Alignment::Start;
    options.language.clone_from(&body.language);
    options.features.clone_from(&body.features);
    options.variations.clone_from(&body.variations);
    options.style = body.style;
    options.limits = body.limits;
    Ok(options)
}

const fn size(label: &PageLabel) -> Result<jlreq_core::Size, LayoutError> {
    let Ok(size) = jlreq_core::Size::new(label.line.inline_extent, label.line.block_extent) else {
        return Err(label_error());
    };
    Ok(size)
}

fn position(
    mut label: PageLabel,
    origin: Option<jlreq_core::PagePoint>,
) -> Result<Box<PageLabel>, LayoutError> {
    let depth = raw_block_extent(label.line.block_extent);
    label.line.at_page_point(
        origin.ok_or_else(label_error)?,
        depth,
        jlreq_core::BlockExtent::zero(),
    )?;
    Ok(Box::new(label))
}

type MarginBox = ((i32, i32), jlreq_core::Size);
type PageObjects = std::collections::BTreeMap<usize, Vec<MarginBox>>;

pub(super) fn measured_object(
    mode: WritingMode,
    bounds: crate::Rect,
) -> Result<MarginBox, jlreq_core::InputError> {
    let (inline, block) = match mode {
        WritingMode::HorizontalTb => (bounds.width_26_6(), bounds.height_26_6()),
        WritingMode::VerticalRl => (bounds.height_26_6(), bounds.width_26_6()),
    };
    let extent = jlreq_core::Size::new(
        crate::units::inline_extent(inline),
        crate::units::block_extent(block),
    )?;
    Ok(((bounds.x_26_6(), bounds.y_26_6()), extent))
}

fn page_objects(state: &LayoutState<'_>) -> Result<PageObjects, LayoutError> {
    let pictures = state
        .illustrations
        .iter()
        .map(|image| (image.page(), image.bounds()));
    let tables = state.tables.iter().map(|part| (part.page(), part.bounds()));
    let mut objects = PageObjects::new();
    for (page, bounds) in pictures.chain(tables) {
        let area = measured_object(state.options.writing_mode, bounds)?;
        objects.entry(page).or_default().push(area);
    }
    Ok(objects)
}

impl LayoutEngine {
    pub(super) fn finish_pages(
        &mut self,
        state: &mut LayoutState<'_>,
    ) -> Result<Vec<crate::Page>, LayoutError> {
        let mut pages = core::mem::take(&mut state.pages)
            .into_iter()
            .map(crate::Page::from_body)
            .collect::<Vec<_>>();
        let Some(labels) = state.document.page_labels() else {
            return Ok(pages);
        };
        let format = state
            .options
            .page_format
            .ok_or_else(super::incomplete_page)?;
        let options = label_options(state.options, format, labels, labels.positions.0)?;
        let objects = page_objects(state)?;
        for page in &mut pages {
            if page.columns().is_empty() {
                continue;
            }
            let number = page.number();
            let head = labels
                .running_head(number)
                .map(|text| self.shape_label(state, &options, text))
                .transpose()?;
            let number_edge = labels.number_position(number);
            let numerals = label_options(state.options, format, labels, number_edge)?;
            let folio = labels
                .prints_number(number)
                .then(|| self.shape_label(state, &numerals, &number.to_string()))
                .transpose()?;
            let sizes = labels.measured(
                number_edge,
                head.as_ref().map(size).transpose()?,
                folio.as_ref().map(size).transpose()?,
            );
            let adjacent: &[_] = objects.get(&number).map_or(&[], Vec::as_slice);
            let origins = format
                .grid
                .place_labels_around((state.options.writing_mode, number), sizes, adjacent)
                .map_err(|error| {
                    LayoutError::invalid_document(
                        error.code(),
                        None,
                        "a page label must fit within the margin",
                    )
                })?;
            page.head = head
                .map(|title| position(title, origins.running_head()))
                .transpose()?;
            page.folio = folio
                .zip(origins.page_number())
                .map(|(item, point)| position(item, Some(point)))
                .transpose()?;
        }
        Ok(pages)
    }

    fn shape_label(
        &mut self,
        state: &mut LayoutState<'_>,
        options: &LayoutOptions,
        text: &str,
    ) -> Result<PageLabel, LayoutError> {
        let document = DocumentBuilder::new(text).build()?;
        let segments = paragraph_segments(text);
        let [segment] = segments.as_slice() else {
            return Err(label_error());
        };
        let plan = plan_paragraph(&document, options, ParagraphSite { index: 0, segment })?;
        let mut local = LayoutState {
            shaping_boundaries: super::base_shaping_boundaries(&document),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            pages: Vec::new(),
            illustrations: Vec::new(),
            document: &document,
            fonts: state.fonts,
            options,
            call: core::mem::replace(&mut state.call, CallState::new(options)),
            lines: Vec::new(),
            block_offset: block_offset(0),
            next_construct: 0,
        };
        let prior = local.call.diagnostics.len();
        self.layout_paragraph(&mut local, plan, &mut DocumentTrace::off())?;
        let diagnostics = local.call.diagnostics.split_off(prior);
        state.call = local.call;
        if local.lines.len() != 1 {
            return Err(label_error());
        }
        assign_line_metadata(&mut local.lines, &[]);
        let line = local.lines.pop().ok_or_else(label_error)?;
        Ok(PageLabel {
            text: document.text,
            line,
            diagnostics,
        })
    }
}
