// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::sync::Arc;

#[cfg(feature = "system-fonts")]
use crate::OpenTypeTag;
#[cfg(feature = "system-fonts")]
use crate::units::{opentype_slant_from_css, whole_u16};
use crate::units::{ratio_i16_u16, skew_angle, to_f32};
use crate::{FontVariation, LayoutError};

pub(crate) const fn unknown_font_id() -> LayoutError {
    LayoutError::invalid_font_request(
        "font.unknown-id",
        "the font identifier does not belong to this font library",
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct FontSlot(usize);

impl FontSlot {
    const fn new(index: usize) -> Self {
        Self(index)
    }

    pub(crate) const fn get(self) -> usize {
        self.0
    }
}

struct Registration {
    slot: FontSlot,
}

/// Opaque identifier assigned by a [`FontLibrary`].
///
/// Cloning preserves identity; separately registered faces are unequal even at the same numeric slot.
#[derive(Clone)]
pub struct FontId {
    registration: Arc<Registration>,
}

impl FontId {
    fn new(index: usize) -> Self {
        Self {
            registration: Arc::new(Registration {
                slot: FontSlot::new(index),
            }),
        }
    }

    /// Numeric value suitable for renderer-side maps.
    #[must_use]
    pub fn get(&self) -> usize {
        self.slot().get()
    }

    pub(crate) fn slot(&self) -> FontSlot {
        self.registration.slot
    }
}

impl PartialEq for FontId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.registration, &other.registration)
    }
}

impl Eq for FontId {}

impl core::hash::Hash for FontId {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.registration).hash(state);
    }
}

impl fmt::Debug for FontId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "FontId({})", self.get())
    }
}

/// Font slant requested by a span or recorded for a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontSlant {
    /// Upright design.
    Normal,
    /// Designed italic face.
    Italic,
    /// Mechanically or explicitly oblique face.
    Oblique,
}

impl FontSlant {
    test_unit_variants!(pub(crate) const ALL = [Normal, Italic, Oblique]);
}

/// Family matching attributes kept independent of Fontique's public types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontStyle {
    weight: u16,
    width: u16,
    slant: FontSlant,
}

impl FontStyle {
    /// Normal weight, width, and slant.
    pub const NORMAL: Self = Self::new(400, 100, FontSlant::Normal);

    /// Build a style using CSS-like weight and percentage width values.
    #[must_use]
    pub const fn new(weight: u16, width: u16, slant: FontSlant) -> Self {
        Self {
            weight,
            width,
            slant,
        }
    }

    /// CSS-like weight, normally 100 through 900.
    #[must_use]
    pub const fn weight(self) -> u16 {
        self.weight
    }

    /// Percentage width where 100 is normal.
    #[must_use]
    pub const fn width(self) -> u16 {
        self.width
    }

    /// Requested slant.
    #[must_use]
    pub const fn slant(self) -> FontSlant {
        self.slant
    }
}

#[cfg(feature = "system-fonts")]
fn system_attributes(style: FontStyle) -> fontique::Attributes {
    let slant = match style.slant() {
        FontSlant::Normal => fontique::FontStyle::Normal,
        FontSlant::Italic => fontique::FontStyle::Italic,
        FontSlant::Oblique => fontique::FontStyle::Oblique(None),
    };
    fontique::Attributes::new(
        fontique::FontWidth::from_percentage(whole_u16(style.width())),
        slant,
        fontique::FontWeight::new(whole_u16(style.weight())),
    )
}

#[cfg(feature = "system-fonts")]
fn fontique_variation(tag: OpenTypeTag, value: f32) -> Result<FontVariation, LayoutError> {
    let value = if tag.bytes() == *b"slnt" {
        opentype_slant_from_css(value)
    } else {
        value
    };
    FontVariation::try_new(tag, value)
}

/// Renderer-side synthetic styling requested for a selected font face.
///
/// Variable-axis synthesis is exposed separately through [`FontResource::default_variations`].
/// This value carries only operations a renderer must apply outside normal variable-font instancing.
///
/// Neither operation changes composition: an advance, a line break or a space is the same with and without it, and only how the renderer draws each glyph inside its frame differs.
/// A skew is held strictly inside a right angle either way, because a renderer draws it as a shear by its tangent, which a right angle does not have and an angle past one repeats (`docs/decisions/synthetic-skew.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FontSynthesis {
    embolden: bool,
    skew: i32,
}

impl FontSynthesis {
    /// The synthesis a system font match asks for, with its skew validated and quantized to 26.6 degrees.
    ///
    /// Refused, as [`OptionKind::SyntheticSkew`](crate::OptionKind::SyntheticSkew), when the skew is not finite or its nearest 26.6 subpixel is a right angle or more either way, exactly as a variation value the same match reports is refused as [`OptionKind::Variation`](crate::OptionKind::Variation): the registration fails rather than holding a face no renderer can draw as the match described it.
    /// A skew below half a subpixel is held as none.
    pub(crate) fn try_new(embolden: bool, skew: Option<f32>) -> Result<Self, LayoutError> {
        let skew = match skew {
            Some(angle) => skew_angle(angle)?,
            None => 0_i32,
        };
        Ok(Self { embolden, skew })
    }

    /// Whether the renderer should apply synthetic emboldening.
    #[must_use]
    pub const fn embolden(self) -> bool {
        self.embolden
    }

    /// Synthetic skew angle in degrees, when one is required.
    ///
    /// Always strictly between `-90` and `90`, in steps of `1/64` of a degree, and never `0`.
    /// The sign is fontique's, under which a synthetic italic is `14`: the renderer shears each glyph's outline along the glyph's own horizontal axis by the angle's tangent per unit of height, so a positive angle leans the glyph's top toward its right.
    #[must_use]
    pub fn skew(self) -> Option<f32> {
        (self.skew != 0).then(|| to_f32(self.skew))
    }

    /// Synthetic skew angle in signed 26.6 degrees.
    ///
    /// Always strictly between `-5_760` and `5_760`, a right angle either way, and never `0`.
    #[must_use]
    pub const fn skew_26_6(self) -> Option<i32> {
        if self.skew == 0 {
            None
        } else {
            Some(self.skew)
        }
    }

    /// Whether neither emboldening nor skew is required.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        !self.embolden && self.skew == 0
    }
}

/// Em-relative design metrics for a registered face.
///
/// Values are fractions of the em — design units divided by `unitsPerEm` — so multiplying by a resolved font size yields layout units.
/// The sign convention is the font's own: ascent is normally positive, descent and underline position normally negative.
/// `OS/2` typographic values are preferred over `hhea` when the font carries them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    ascent: f32,
    descent: f32,
    line_gap: f32,
    x_height: Option<f32>,
    cap_height: Option<f32>,
    underline_position: Option<f32>,
    underline_thickness: Option<f32>,
}

impl FontMetrics {
    /// Em-relative typographic ascent.
    #[must_use]
    pub const fn ascent(self) -> f32 {
        self.ascent
    }

    /// Em-relative typographic descent, normally negative.
    #[must_use]
    pub const fn descent(self) -> f32 {
        self.descent
    }

    /// Em-relative extra distance the font recommends between lines.
    #[must_use]
    pub const fn line_gap(self) -> f32 {
        self.line_gap
    }

    /// Em-relative x-height, when the font declares one.
    #[must_use]
    pub const fn x_height(self) -> Option<f32> {
        self.x_height
    }

    /// Em-relative cap height, when the font declares one.
    #[must_use]
    pub const fn cap_height(self) -> Option<f32> {
        self.cap_height
    }

    /// Em-relative underline center position, when the font declares one.
    #[must_use]
    pub const fn underline_position(self) -> Option<f32> {
        self.underline_position
    }

    /// Em-relative underline thickness, when the font declares one.
    #[must_use]
    pub const fn underline_thickness(self) -> Option<f32> {
        self.underline_thickness
    }
}

fn em_relative_metrics(raw: crate::sfnt::RawMetrics) -> FontMetrics {
    let em = move |value: i16| ratio_i16_u16(value, raw.units_per_em);
    FontMetrics {
        ascent: em(raw.ascent),
        descent: em(raw.descent),
        line_gap: em(raw.line_gap),
        x_height: raw.x_height.map(em),
        cap_height: raw.cap_height.map(em),
        underline_position: raw.underline_position.map(em),
        underline_thickness: raw.underline_thickness.map(em),
    }
}

fn derived_family(bytes: &[u8], face_index: u32) -> Option<String> {
    crate::sfnt::family_from_name_table(crate::sfnt::table(bytes, face_index, *b"name")?)
}

fn derived_metrics(bytes: &[u8], face_index: u32) -> Option<FontMetrics> {
    let table = |tag| crate::sfnt::table(bytes, face_index, tag);
    crate::sfnt::metrics_from_tables(
        table(*b"head"),
        table(*b"hhea"),
        table(*b"OS/2"),
        table(*b"post"),
    )
    .map(em_relative_metrics)
}

/// Font bytes retained by a completed layout for renderer use.
#[derive(Clone)]
pub struct FontResource {
    pub(crate) id: FontId,
    pub(crate) bytes: Arc<[u8]>,
    pub(crate) face_index: u32,
    pub(crate) family: String,
    pub(crate) style: FontStyle,
    pub(crate) default_variations: Vec<FontVariation>,
    pub(crate) synthesis: FontSynthesis,
    pub(crate) metrics: Option<FontMetrics>,
    pub(crate) face: harfrust::Font,
}

impl PartialEq for FontResource {
    fn eq(&self, other: &Self) -> bool {
        self.id.slot() == other.id.slot()
            && self.face_index == other.face_index
            && self.bytes == other.bytes
            && self.family == other.family
            && self.style == other.style
            && self.default_variations == other.default_variations
            && self.synthesis == other.synthesis
    }
}

impl Eq for FontResource {}

impl fmt::Debug for FontResource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FontResource")
            .field("id", &self.id)
            .field("byte_len", &self.bytes.len())
            .field("face_index", &self.face_index)
            .field("family", &self.family)
            .field("style", &self.style)
            .field("default_variations", &self.default_variations)
            .field("synthesis", &self.synthesis)
            .finish_non_exhaustive()
    }
}

impl FontResource {
    fn open(
        id: FontId,
        bytes: Arc<[u8]>,
        options: FontFaceOptions,
        rendering: FontRendering,
    ) -> Result<Self, LayoutError> {
        let FontFaceOptions {
            index: face_index,
            family,
            style,
        } = options;
        let FontRendering {
            default_variations,
            synthesis,
        } = rendering;
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(Arc::clone(&bytes));
        let face = harfrust::Font::new(shared, face_index)
            .filter(|face| matches!(face.kind(), harfrust::font::Kind::Sfnt(..)))
            .ok_or_else(|| LayoutError::invalid_font(face_index))?;
        let family = if family.is_empty() {
            derived_family(&bytes, face_index).unwrap_or(family)
        } else {
            family
        };
        let metrics = derived_metrics(&bytes, face_index);
        Ok(Self {
            id,
            bytes,
            face_index,
            family,
            style,
            default_variations,
            synthesis,
            metrics,
            face,
        })
    }

    /// Library identifier referenced by glyph placements.
    #[must_use]
    pub const fn id(&self) -> &FontId {
        &self.id
    }

    /// Original TTF, OTF, or TTC bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Face index inside the original bytes.
    #[must_use]
    pub const fn face_index(&self) -> u32 {
        self.face_index
    }

    /// Registered family label.
    #[must_use]
    pub fn family(&self) -> &str {
        &self.family
    }

    /// Registered style label.
    #[must_use]
    pub const fn style(&self) -> FontStyle {
        self.style
    }

    /// Variable-axis defaults selected with this face by the system matcher.
    ///
    /// Explicitly registered faces return an empty slice.
    /// During layout these values override global settings with the same tag and are in turn overridden by span-specific settings.
    #[must_use]
    pub fn default_variations(&self) -> &[FontVariation] {
        &self.default_variations
    }

    /// Synthetic emboldening or skew required to reproduce the selected face.
    #[must_use]
    pub const fn synthesis(&self) -> FontSynthesis {
        self.synthesis
    }

    /// Em-relative design metrics, when the face carries well-formed `head` and `hhea` tables.
    ///
    /// Renderers use these for underline, strikethrough, and baseline alignment; composition itself never depends on them.
    #[must_use]
    pub const fn metrics(&self) -> Option<FontMetrics> {
        self.metrics
    }
}

/// Registration metadata for one face in supplied font bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFaceOptions {
    index: u32,
    family: String,
    style: FontStyle,
}

impl FontFaceOptions {
    /// Select the first face and declare its matching family and style.
    #[must_use]
    pub fn new(family: impl Into<String>, style: FontStyle) -> Self {
        Self {
            index: 0,
            family: family.into(),
            style,
        }
    }

    /// Select a face within a font collection.
    #[must_use]
    pub const fn with_index(mut self, index: u32) -> Self {
        self.index = index;
        self
    }
}

#[derive(Default)]
struct FontRendering {
    default_variations: Vec<FontVariation>,
    synthesis: FontSynthesis,
}

/// Ordered, in-memory font faces used for primary selection and fallback.
#[derive(Clone, Default)]
pub struct FontLibrary {
    fonts: Vec<FontResource>,
    primary: Option<FontId>,
    fallback_order: Vec<FontId>,
}

impl fmt::Debug for FontLibrary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FontLibrary")
            .field("fonts", &self.fonts)
            .field("primary", &self.primary)
            .field("fallback_order", &self.fallback_order)
            .finish_non_exhaustive()
    }
}

impl FontLibrary {
    /// Create an empty library.
    /// Layout requires at least one registered face.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            fonts: Vec::new(),
            primary: None,
            fallback_order: Vec::new(),
        }
    }

    /// Register face zero, deriving the family name from the font itself.
    ///
    /// The family comes from the font's `name` table (typographic family preferred), so a later [`SpanStyle`](crate::SpanStyle) family request matches the face without a manual [`register_face`](Self::register_face) call.
    /// A font without a usable name keeps an empty family and is reached through primary/fallback order only.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidFont`] when `bytes` hold no parsable font at face index zero.
    pub fn register_font<B>(&mut self, bytes: B) -> Result<FontId, LayoutError>
    where
        B: Into<Arc<[u8]>>,
    {
        self.register_face(bytes, FontFaceOptions::new("", FontStyle::NORMAL))
    }

    /// Register one face from TTF, OTF, or TTC bytes.
    ///
    /// An empty `family` asks the library to derive one from the font's `name` table, exactly like [`register_font`](Self::register_font).
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidFont`] when the bytes hold no parsable font at `face_index`.
    pub fn register_face<B>(
        &mut self,
        bytes: B,
        options: FontFaceOptions,
    ) -> Result<FontId, LayoutError>
    where
        B: Into<Arc<[u8]>>,
    {
        let bytes = bytes.into();
        self.register_face_with_rendering(bytes, options, FontRendering::default())
    }

    fn register_face_with_rendering(
        &mut self,
        bytes: Arc<[u8]>,
        options: FontFaceOptions,
        rendering: FontRendering,
    ) -> Result<FontId, LayoutError> {
        let id = FontId::new(self.fonts.len());
        self.fonts
            .push(FontResource::open(id.clone(), bytes, options, rendering)?);
        self.fallback_order.push(id.clone());
        if self.primary.is_none() {
            self.primary = Some(id.clone());
        }
        Ok(id)
    }

    /// Make a registered face the `.notdef` source and first fallback candidate.
    ///
    /// # Errors
    ///
    /// `font.unknown-id` when `id` was not returned by this library.
    pub fn set_primary(&mut self, id: &FontId) -> Result<(), LayoutError> {
        self.get(id).ok_or_else(unknown_font_id)?;
        self.primary = Some(id.clone());
        Ok(())
    }

    /// Replace fallback priority after the primary face.
    ///
    /// # Errors
    ///
    /// `font.unknown-id` when any `ids` entry is not registered here.
    pub fn set_fallback_order<'a, I>(&mut self, ids: I) -> Result<(), LayoutError>
    where
        I: IntoIterator<Item = &'a FontId>,
    {
        let mut next: Vec<FontId> = Vec::new();
        for id in ids {
            if self.get(id).is_none() {
                return Err(unknown_font_id());
            }
            if !next.contains(id) {
                next.push(id.clone());
            }
        }
        for font in &self.fonts {
            if !next.contains(&font.id) {
                next.push(font.id.clone());
            }
        }
        self.fallback_order = next;
        Ok(())
    }

    /// Registered faces in identifier order.
    #[must_use]
    pub fn fonts(&self) -> &[FontResource] {
        &self.fonts
    }

    /// Number of registered faces.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.fonts.len()
    }

    /// Whether no face has been registered.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }

    /// Primary face, if present.
    #[must_use]
    pub const fn primary(&self) -> Option<&FontId> {
        self.primary.as_ref()
    }

    pub(crate) fn fallback_rank(&self, id: &FontId) -> usize {
        self.fallback_order
            .iter()
            .take_while(|candidate| *candidate != id)
            .count()
    }

    /// Look up registration metadata.
    ///
    /// Returns `None` unless this library contains the exact registration.
    #[must_use]
    pub fn get(&self, id: &FontId) -> Option<&FontResource> {
        self.fonts
            .get(id.slot().get())
            .filter(|font| font.id == *id)
    }

    pub(crate) fn has_family(&self, family: &str) -> bool {
        self.fonts
            .iter()
            .any(|font| font.family.eq_ignore_ascii_case(family))
    }

    #[cfg(feature = "system-fonts")]
    #[cfg_attr(docsrs, doc(cfg(feature = "system-fonts")))]
    /// Resolve and copy one system family face through Fontique.
    ///
    /// System selection is intentionally opt-in and is not covered by the cross-platform determinism guarantee.
    /// Once registered, the selected bytes are owned exactly like an explicitly supplied font.
    ///
    /// The match is refused rather than registered as something other than what fontique described: a variation value it reports that the facade cannot hold is refused as [`OptionKind::Variation`](crate::OptionKind::Variation), and a synthetic skew it asks for that is not strictly inside a right angle once quantized to 26.6 degrees is refused as [`OptionKind::SyntheticSkew`](crate::OptionKind::SyntheticSkew) (`docs/decisions/synthetic-skew.md`).
    ///
    /// # Errors
    ///
    /// `font.system-family-not-found` when no installed system font matches the request.
    /// [`LayoutError::InvalidOption`] for the variation and skew refusals named above.
    /// [`LayoutError::InvalidFont`] when the matched bytes hold no parsable font.
    pub fn register_system_family(
        &mut self,
        family: &str,
        style: FontStyle,
    ) -> Result<FontId, LayoutError> {
        use fontique::{
            Collection, CollectionOptions, QueryStatus, SourceCache, SourceCacheOptions,
        };

        let mut collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: true,
        });
        let mut cache = SourceCache::new(SourceCacheOptions { shared: false });
        let mut selected = None;
        {
            let mut query = collection.query(&mut cache);
            query.set_families([family]);
            query.set_attributes(system_attributes(style));
            query.matches_with(|font| {
                selected = Some((
                    Arc::<[u8]>::from(font.blob.as_ref()),
                    font.index,
                    font.synthesis,
                ));
                QueryStatus::Stop
            });
        }
        let (bytes, index, selected_synthesis) = selected.ok_or_else(|| {
            LayoutError::invalid_font_request(
                "font.system-family-not-found",
                "no installed system font matches the requested family",
            )
        })?;
        let default_variations = selected_synthesis
            .variation_settings()
            .iter()
            .map(|(tag, value)| {
                fontique_variation(OpenTypeTag::from_bytes(tag.to_be_bytes()), *value)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let synthesis =
            FontSynthesis::try_new(selected_synthesis.embolden(), selected_synthesis.skew())?;
        self.register_face_with_rendering(
            bytes,
            FontFaceOptions::new(family, style).with_index(index),
            FontRendering {
                default_variations,
                synthesis,
            },
        )
    }

    pub(crate) fn ordered_candidates(
        &self,
        families: &[String],
        requested: FontStyle,
    ) -> Vec<FontId> {
        let mut result = Vec::with_capacity(self.fonts.len());
        for family in families {
            let mut matching: Vec<_> = self
                .fonts
                .iter()
                .filter(|font| font.family.eq_ignore_ascii_case(family))
                .collect();
            matching.sort_by_key(|font| {
                let slant = usize::from(font.style.slant != requested.slant);
                let weight = usize::from(font.style.weight.abs_diff(requested.weight));
                let width = usize::from(font.style.width.abs_diff(requested.width));
                (slant, weight, width, font.id.slot())
            });
            for font in matching {
                if !result.contains(&font.id) {
                    result.push(font.id.clone());
                }
            }
        }
        if let Some(primary) = &self.primary
            && !result.contains(primary)
        {
            result.push(primary.clone());
        }
        for id in &self.fallback_order {
            if !result.contains(id) {
                result.push(id.clone());
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::OpenTypeTag;

    use super::{
        FontId, FontLibrary, FontRendering, FontResource, FontSlant, FontStyle, FontSynthesis,
        FontVariation, LayoutError, em_relative_metrics,
    };
    #[cfg(feature = "system-fonts")]
    use super::{fontique_variation, system_attributes};

    struct Digest(u64);

    impl core::hash::Hasher for Digest {
        fn finish(&self) -> u64 {
            self.0
        }

        fn write(&mut self, bytes: &[u8]) {
            for &byte in bytes {
                self.0 = (self.0 ^ u64::from(byte)).rotate_left(5);
            }
        }
    }

    fn test_id(index: usize) -> FontId {
        FontId::new(index)
    }

    fn resource(id: FontId, face_index: u32, family: &str, style: FontStyle) -> FontResource {
        let bytes = Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF);
        let options = crate::FontFaceOptions::new(family, style);
        let rendering = FontRendering::default();
        let mut resource = FontResource::open(id, bytes, options, rendering).unwrap();
        resource.face_index = face_index;
        resource
    }

    #[test]
    fn a_resource_opens_only_a_face_of_an_sfnt_file() {
        let open = |bytes: Arc<[u8]>, index| {
            let options = crate::FontFaceOptions::new("", FontStyle::NORMAL).with_index(index);
            FontResource::open(test_id(0), bytes, options, FontRendering::default())
                .map(|resource| (resource.family, resource.face_index))
        };
        let refused = |index| Err(LayoutError::invalid_font(index));
        let collection = Arc::<[u8]>::from(font_test_data::ttc::TTC);
        let bare = crate::sfnt::table(font_test_data::NOTO_SANS_JP_CFF, 0, *b"CFF ").unwrap();
        let opened = open(Arc::clone(&collection), 1);
        assert_eq!(opened, Ok(("Test TTF".to_owned(), 1)));
        assert_eq!(open(collection, 2), refused(2));
        assert_eq!(open(bare.into(), 0), refused(0));
    }

    fn fixture_library() -> FontLibrary {
        let regular = FontStyle::new(400, 100, FontSlant::Normal);
        let italic = FontStyle::new(500, 90, FontSlant::Italic);
        let ids = [test_id(0), test_id(1), test_id(2)];
        FontLibrary {
            fonts: vec![
                resource(ids[0].clone(), 4, "Family", regular),
                resource(ids[1].clone(), 7, "Family", italic),
                resource(ids[2].clone(), 9, "Fallback", regular),
            ],
            primary: Some(ids[0].clone()),
            fallback_order: ids.into(),
        }
    }

    fn ids(library: &FontLibrary, indices: &[usize]) -> Vec<FontId> {
        indices
            .iter()
            .map(|&index| library.fonts[index].id.clone())
            .collect()
    }

    #[test]
    fn identifiers_resources_and_libraries_have_exact_observable_metadata() {
        assert_eq!(test_id(42).get(), 42);
        let font = resource(
            test_id(42),
            7,
            "Distinct Family",
            FontStyle::new(525, 91, FontSlant::Oblique),
        );
        assert_eq!(font.id().get(), 42);
        assert_eq!(font.face_index(), 7);
        assert_eq!(font.bytes(), font_test_data::NOTO_SANS_JP_CFF);
        assert_eq!(font.family(), "Distinct Family");
        let rendered = format!("{font:?}");
        assert!(rendered.contains("FontResource"));
        assert!(rendered.contains("byte_len: 3"));
        assert!(rendered.contains("face_index: 7"));
        assert!(rendered.contains("Distinct Family"));

        let library = fixture_library();
        let library_rendered = format!("{library:?}");
        assert!(library_rendered.contains("FontLibrary"));
        assert!(library_rendered.contains("fallback_order"));
        assert!(library_rendered.contains("FontId(2)"));
    }

    #[test]
    fn registration_derives_family_and_metrics_from_the_font() {
        let mut library = FontLibrary::new();
        let id = library
            .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
            .unwrap();
        let resource = library.get(&id).unwrap();
        assert_eq!(resource.family(), "Noto Sans CJK JP");
        assert!(library.has_family("noto sans cjk jp"));
        assert!(!library.has_family("Absent Family"));

        let metrics = resource.metrics().unwrap();
        assert_eq!(metrics.ascent().to_bits(), (880.0_f32 / 1000.0).to_bits());
        assert_eq!(metrics.descent().to_bits(), (-120.0_f32 / 1000.0).to_bits());
        assert_eq!(metrics.line_gap().to_bits(), 0.0_f32.to_bits());
        assert_eq!(
            metrics.x_height().map(f32::to_bits),
            Some((543.0_f32 / 1000.0).to_bits())
        );
        assert_eq!(
            metrics.cap_height().map(f32::to_bits),
            Some((733.0_f32 / 1000.0).to_bits())
        );
        assert_eq!(
            metrics.underline_position().map(f32::to_bits),
            Some((-125.0_f32 / 1000.0).to_bits())
        );
        assert_eq!(
            metrics.underline_thickness().map(f32::to_bits),
            Some((50.0_f32 / 1000.0).to_bits())
        );

        let explicit = library
            .register_face(
                Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
                crate::FontFaceOptions::new("Custom", FontStyle::NORMAL).with_index(0),
            )
            .unwrap();
        assert_eq!(library.get(&explicit).unwrap().family(), "Custom");
    }

    #[test]
    fn identifier_equality_and_hashing_observe_registration_identity() {
        use core::hash::{Hash as _, Hasher as _};

        let first = test_id(1);
        let cloned = first.clone();
        let second = test_id(2);
        let foreign = test_id(1);

        assert_eq!(first, cloned);
        assert_ne!(first, foreign);
        assert_ne!(first, second);
        assert_eq!(first.get(), foreign.get());
        assert_eq!(first.slot(), foreign.slot());

        let digest = |id: &FontId| {
            let mut hasher = Digest(0xcbf2_9ce4_8422_2325);
            id.hash(&mut hasher);
            hasher.finish()
        };
        assert_eq!(digest(&first), digest(&cloned));
        assert_ne!(
            digest(&first),
            Digest(0xcbf2_9ce4_8422_2325).finish(),
            "hashing must write the registration identity, not nothing"
        );
    }

    #[test]
    fn metrics_convert_every_design_value_to_its_own_em_fraction() {
        let raw = crate::sfnt::RawMetrics {
            units_per_em: 2_048,
            ascent: 1_800,
            descent: -512,
            line_gap: 256,
            x_height: Some(1_024),
            cap_height: Some(1_434),
            underline_position: Some(-256),
            underline_thickness: Some(102),
        };
        let metrics = em_relative_metrics(raw);
        let em = |value: f32| (value / 2_048.0).to_bits();
        assert_eq!(metrics.ascent().to_bits(), em(1_800.0));
        assert_eq!(metrics.descent().to_bits(), em(-512.0));
        assert_eq!(metrics.line_gap().to_bits(), em(256.0));
        assert_eq!(metrics.x_height().map(f32::to_bits), Some(em(1_024.0)));
        assert_eq!(metrics.cap_height().map(f32::to_bits), Some(em(1_434.0)));
        assert_eq!(
            metrics.underline_position().map(f32::to_bits),
            Some(em(-256.0))
        );
        assert_eq!(
            metrics.underline_thickness().map(f32::to_bits),
            Some(em(102.0))
        );

        let sparse = em_relative_metrics(crate::sfnt::RawMetrics {
            x_height: None,
            cap_height: None,
            underline_position: None,
            underline_thickness: None,
            ..raw
        });
        assert_eq!(sparse.x_height(), None);
        assert_eq!(sparse.cap_height(), None);
        assert_eq!(sparse.underline_position(), None);
        assert_eq!(sparse.underline_thickness(), None);
    }

    #[test]
    fn identifiers_from_another_library_never_resolve_even_in_bounds() {
        let mut first = FontLibrary::new();
        let mut second = FontLibrary::new();
        let first_id = first
            .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
            .unwrap();
        let second_id = second
            .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
            .unwrap();

        assert_ne!(first_id, second_id);
        assert_eq!(first_id.get(), second_id.get());
        assert_eq!(first_id, first_id.clone());
        assert_eq!(format!("{first_id:?}"), "FontId(0)");

        assert!(first.get(&first_id).is_some());
        assert!(first.get(&second_id).is_none());
        assert!(second.get(&first_id).is_none());
        assert_eq!(
            first
                .set_primary(&second_id)
                .expect_err("a foreign identifier must be rejected")
                .code(),
            "font.unknown-id"
        );
        assert_eq!(
            first
                .set_fallback_order([&second_id])
                .expect_err("a foreign identifier must be rejected")
                .code(),
            "font.unknown-id"
        );
    }

    #[test]
    fn cloned_font_libraries_preserve_existing_ids_but_isolate_new_faces() {
        let mut first = FontLibrary::new();
        let mut second = FontLibrary::new();
        let first_id = first
            .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
            .unwrap();
        second
            .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
            .unwrap();

        let mut cloned = first.clone();
        assert!(cloned.get(&first_id).is_some());

        let from_source = first
            .register_face(
                Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
                crate::FontFaceOptions::new("FromSource", FontStyle::NORMAL).with_index(0),
            )
            .unwrap();
        let from_clone = cloned
            .register_face(
                Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
                crate::FontFaceOptions::new("FromClone", FontStyle::NORMAL).with_index(0),
            )
            .unwrap();
        assert_ne!(from_source, from_clone);
        assert_eq!(from_source.get(), from_clone.get());
        assert_eq!(
            first.get(&from_source).map(FontResource::family),
            Some("FromSource")
        );
        assert_eq!(
            cloned.get(&from_clone).map(FontResource::family),
            Some("FromClone")
        );
        assert!(cloned.get(&from_source).is_none());
        assert!(first.get(&from_clone).is_none());
    }
    #[test]
    fn fallback_order_deduplicates_and_appends_every_omitted_face() {
        let mut library = fixture_library();
        let fallback = library.fonts[2].id.clone();
        library.set_fallback_order([&fallback, &fallback]).unwrap();
        assert_eq!(library.fallback_order, ids(&library, &[2, 0, 1]));
    }

    #[test]
    fn candidate_matching_prefers_style_without_repeating_primary_or_fallback() {
        let library = fixture_library();
        let requested = FontStyle::new(500, 90, FontSlant::Italic);
        assert_eq!(
            library.ordered_candidates(&["family".into(), "FAMILY".into()], requested),
            ids(&library, &[1, 0, 2])
        );
        assert_eq!(
            library.ordered_candidates(&["Fallback".into()], FontStyle::NORMAL),
            ids(&library, &[2, 0, 1])
        );
        assert_eq!(
            library.ordered_candidates(&[], FontStyle::NORMAL),
            ids(&library, &[0, 1, 2])
        );
    }

    #[test]
    fn resource_equality_includes_every_rendering_field() {
        let base = resource(test_id(0), 0, "Family", FontStyle::NORMAL);
        let mut changed = base.clone();
        assert_eq!(base, changed);

        changed.id = test_id(1);
        assert_ne!(base, changed);
        changed = base.clone();
        changed.face_index = 1;
        assert_ne!(base, changed);
        changed = base.clone();
        changed.bytes = Arc::from(font_test_data::TINOS_SUBSET);
        assert_ne!(base, changed);
        changed = base.clone();
        changed.family = "Other".into();
        assert_ne!(base, changed);
        changed = base.clone();
        changed.style = FontStyle::new(700, 80, FontSlant::Italic);
        assert_ne!(base, changed);
        changed = base.clone();
        changed
            .default_variations
            .push(FontVariation::try_new(OpenTypeTag::try_new("wght").unwrap(), 650.0).unwrap());
        assert_ne!(base, changed);
        changed = base.clone();
        changed.synthesis = FontSynthesis {
            embolden: true,
            skew: 14 * 64,
        };
        assert_ne!(base, changed);
    }

    #[test]
    fn replay_identity_preserves_default_axes_and_synthetic_rendering() {
        use crate::{DocumentBuilder, LayoutOptions, replay};

        let mut fonts = FontLibrary::new();
        fonts
            .register_font(Arc::<[u8]>::from(font_test_data::TINOS_SUBSET))
            .unwrap();
        let document = DocumentBuilder::new("A").build().unwrap();
        let options = LayoutOptions::try_new(240.0, 16.0).unwrap();
        let original = replay::read(&replay::write(&document, &options, &fonts)).unwrap();
        for tag in ["wght", "abc ", "a,:="] {
            let changed = fonts.fonts.first_mut().unwrap();
            changed.default_variations =
                vec![FontVariation::try_new(OpenTypeTag::try_new(tag).unwrap(), 650.125).unwrap()];
            assert!(!original.matches_fonts(&fonts));
            assert!(
                !original
                    .faces()
                    .first()
                    .unwrap()
                    .matches(fonts.fonts.first().unwrap())
            );
            let captured = replay::read(&replay::write(&document, &options, &fonts)).unwrap();
            assert!(captured.matches_fonts(&fonts));
        }
        fonts.fonts.first_mut().unwrap().default_variations.clear();
        for (embolden, skew) in [(true, 0.0), (false, 14.0), (true, -89.984_375)] {
            fonts.fonts.first_mut().unwrap().synthesis =
                FontSynthesis::try_new(embolden, Some(skew)).unwrap();
            assert!(!original.matches_fonts(&fonts));
            let captured = replay::read(&replay::write(&document, &options, &fonts)).unwrap();
            assert!(captured.matches_fonts(&fonts));
        }
    }

    #[test]
    fn synthesis_accessors_preserve_fixed_renderer_state() {
        let synthesis = FontSynthesis {
            embolden: true,
            skew: 14 * 64,
        };
        assert!(synthesis.embolden());
        assert_eq!(synthesis.skew(), Some(14.0));
        assert_eq!(synthesis.skew_26_6(), Some(14_i32 * 64_i32));
        assert!(!synthesis.is_empty());
        assert!(FontSynthesis::default().is_empty());

        let embolden_only = FontSynthesis {
            embolden: true,
            skew: 0,
        };
        assert!(embolden_only.embolden());
        assert!(!embolden_only.is_empty());
        assert_eq!(embolden_only.skew_26_6(), None);

        let skew_only = FontSynthesis {
            embolden: false,
            skew: 14 * 64,
        };
        assert!(!skew_only.embolden());
        assert!(!skew_only.is_empty());
        assert_eq!(skew_only.skew_26_6(), Some(14_i32 * 64_i32));
    }

    #[cfg(feature = "system-fonts")]
    #[test]
    fn a_system_match_skew_is_held_inside_a_right_angle_or_the_match_is_refused() {
        let italic = FontSynthesis::try_new(true, Some(14.0_f32))
            .expect("fontique's synthetic italic is a slant a renderer can draw");
        assert!(italic.embolden(), "emboldening passes through unchanged");
        assert_eq!(
            italic.skew_26_6(),
            Some(896_i32),
            "14 degrees is 14 * 64 subpixels"
        );

        let upright = FontSynthesis::try_new(false, None).expect("no skew is upright");
        assert!(
            upright.is_empty(),
            "no skew and no emboldening is no synthesis"
        );

        let below_half_a_subpixel = FontSynthesis::try_new(false, Some(0.001_f32))
            .expect("an angle below half a subpixel is upright, which is drawable");
        assert_eq!(
            below_half_a_subpixel.skew_26_6(),
            None,
            "an angle held as zero reads back as no skew"
        );

        let refused = FontSynthesis::try_new(true, Some(127.0_f32))
            .expect_err("the largest skew fontique can report is past a right angle");
        assert!(
            matches!(
                refused,
                LayoutError::InvalidOption {
                    option: crate::OptionKind::SyntheticSkew,
                    ..
                }
            ),
            "refused as the synthetic skew: {refused:?}"
        );
        assert_eq!(
            refused.code(),
            "layout.invalid-option",
            "the stable code is the option code"
        );
    }

    #[cfg(feature = "system-fonts")]
    #[test]
    fn fontique_variations_use_opentype_axis_conventions() {
        assert_eq!(
            fontique_variation(OpenTypeTag::from_bytes(*b"slnt"), 14.0_f32)
                .map(FontVariation::value),
            Ok(-14.0_f32)
        );
        assert_eq!(
            fontique_variation(OpenTypeTag::from_bytes(*b"wght"), 650.0_f32)
                .map(FontVariation::value),
            Ok(650.0_f32)
        );
    }

    #[cfg(feature = "system-fonts")]
    #[test]
    fn fontique_attributes_receive_weight_width_and_slant_without_loss() {
        let attributes = system_attributes(FontStyle::new(625, 87, FontSlant::Oblique));
        assert_eq!(attributes.weight.value().to_bits(), 625.0_f32.to_bits());
        assert_eq!(attributes.width.percentage().to_bits(), 87.0_f32.to_bits());
        assert_eq!(attributes.style, fontique::FontStyle::Oblique(None));

        let italic = system_attributes(FontStyle::new(400, 100, FontSlant::Italic));
        assert_eq!(italic.style, fontique::FontStyle::Italic);
        let normal = system_attributes(FontStyle::NORMAL);
        assert_eq!(normal.style, fontique::FontStyle::Normal);
    }
}
