<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Emphasis shaping metrics

An emphasis mark is reserved at half its placed base's size, rounded upward independently on both axes.
The core derives this size from each cluster placement, including span metrics and the reduced metrics of a warichu base.
The facade must shape the outline at that reserved block size and apply the corresponding inline condensation.
Shaping every mark at half the paragraph default can draw an outline larger than its reserved band.

[`lower_constructs`](../../crates/jlreq/src/engine/layout.rs) collects each distinct mark size from the prepared bases and shapes it once through the ordinary font selection, shaping, and resource accounting paths.
Uniform shaped annotations and size-dependent emphasis use separate `AttachmentText` variants.
The result mapper selects the emphasis shape by the actual core `Attachment::size`.
A missing size fails with `shaping.emphasis-size`; it never substitutes another size or omits the mark.

The [production-importing Kani harness](../../crates/jlreq/src/engine/preparation/kani_laws.rs) covers every signed 32-bit raw size pair without assumptions.
It checks exact admission, the typed invalid-size error, ceiling division on both axes, and the positive native font-size bridge.
Its covers include minimum and maximum sizes, anisotropic and odd sizes, and invalid inputs.
A production ceiling-to-floor mutation fails the named domain and size assertions.

The typed `Positive26_6::from_core_block` boundary converts a core block extent directly into a native shaping size.
Its [source-bound Kani law](../../crates/jlreq/src/units/kani_laws.rs) checks every signed 32-bit input for exact positive admission and unit preservation, including zero, negative, minimum and maximum sizes.
Dividing the production bridge's units by two fails both named admission and preservation assertions; the restored bridge passes again.

The [native regression](../../crates/jlreq/tests/emphasis_metrics.rs) compares mark metrics with actual public base metrics across both writing modes, mixed span sizes, an odd size, and an inline scale.
Returning the first available shape instead of the requested shape fails its block-size assertion.
The [nested bidi regressions](../../crates/jlreq/tests/bidi_lines.rs) independently check that repeated marks follow their actual visual bases and stay in the reserved geometry.
The private error catalogue invokes the missing-size producer directly.

Font choice, outline shaping, associative-map lookup, and allocation remain native-library boundaries.
The scalar proof does not prove the complete collection traversal or every font outline.
Those obligations remain distinct from the finite native metric and geometry checks.
