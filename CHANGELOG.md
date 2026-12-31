# Changelog

The changelog follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Version 0.1.0 introduces two Rust libraries and a command-line tool.
Use the [source checkout](docs/guide.md#work-from-source) until publication.

### Added

`jlreq` lays out Japanese and mixed-script UTF-8 text using fonts you provide.
It returns glyphs in visual order, physical coordinates, source ranges, and the font resources for drawing.
Use Rust 1.88 or later and enable `system-fonts` for optional font discovery.

`DocumentBuilder` lets you add ruby, emphasis marks, and tab stops to horizontal or vertical text.
Use `PageFormat` for page composition or `TextLayout::flow` to divide continuous text into regions.
Editors can query caret positions and selection rectangles.

`jlreq-core` accepts shaped clusters, integer advances, and break opportunities.
It applies Japanese line breaking and spacing rules without external dependencies.
The library supports `no_std` with `alloc` on Rust 1.85 or later.

`jlreq-conformance` checks layout engines through two NDJSON protocols.
Use `jlreq.conformance.paragraph/1` for a paragraph and `jlreq.conformance.document/1` for a document.
The [runner](crates/jlreq-conformance/README.md) requires Rust 1.85 or later and includes a sample engine.

Use `DocumentTrace` to inspect font selection and line breaks.
Save the input with `jlreq::replay::write` and supply the original fonts to reproduce the layout.
The [error reference](docs/error-codes.md) explains failures and diagnostics.

### Fixed

The line search keeps viable candidates when a cluster advance reaches the integer limit.
The [geometry tests](crates/jlreq/tests/geometry.rs) cover vertical text, tab stops, and reuse of the layout engine.

### Security

Set `ResourceLimits` to bound input size, font data, the number of glyphs, and composition work.
Layout returns a typed error if it exceeds a limit, so callers never receive a partial result.
The conformance runner limits message size, case count, and inactivity.
See the [security policy](SECURITY.md) for the default limits.

[Unreleased]: https://github.com/34dipity/jlreq/commits/main/
