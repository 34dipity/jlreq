# Architecture decisions

## Accepted

[Keep the composition core independent of fonts and I/O](0001-no-std-no-io-no-font-in-core.md) · 2026-08-05.

[Accept measured advances from the caller](0002-caller-supplied-metrics.md) · 2026-08-05.

[Separate composition from Unicode processing](0003-layer-above-icu4x.md) · 2026-08-05.

[Share one pipeline across writing modes](0004-writing-mode-abstraction.md) · 2026-08-05.

[Use integer arithmetic for layout](0005-integer-layout-units.md) · 2026-08-05.

[Publish conformance cases with specification references](0006-conformance-suite-as-artifact.md) · 2026-08-05.

[Resolve JLReq fractions independently in caller units](0007-two-scalars-and-the-fixed-point-unit.md) · 2026-08-05.

[Classify each occurrence in context](0008-classification-is-a-function-of-an-occurrence.md) · 2026-08-05.

[Generate specification data and verify transcribed cells](0009-generated-data-and-attested-transcription.md) · 2026-08-05.

[Exclude forbidden breaks before comparing costs](0010-prohibition-is-not-a-penalty-value.md) · 2026-08-05.

[Distinguish positions and lengths on each logical axis](0011-typed-axes-and-direction-as-a-datum.md) · 2026-08-05.

[Keep observable outcomes stable as details grow](0012-outcome-and-detail-compatibility.md) · 2026-08-05.

[Address rules by their location in JLReq](0013-rules-are-addressed-by-specification-address.md) · 2026-08-05.

[Keep each conditional space with its referent](0014-the-conditional-space-is-the-unit-of-spacing.md) · 2026-08-05.

[Keep annotation text in a second stream](0016-annotation-text-is-a-second-stream.md) · 2026-08-06.

[Normalize full-em punctuation before placement](0017-normalized-line-geometry.md) · 2026-08-06.

[Validate shaped clusters as composition units](0018-an-item-is-one-occurrence.md) · 2026-08-06.

[Give each layout fact a single source](0019-one-fact-one-carrier.md) · 2026-08-06.

[Assign Table 6 expansion to the boundary](0021-table-6s-expansion-belongs-to-the-boundary.md) · 2026-08-08.

[Name the project after JLReq](0023-the-project-is-named-jlreq.md) · 2026-08-23.

[Compare independent implementations of the protocol](0024-independent-reference-engines.md) · 2026-08-23.

[Separate text layout, measured composition, and conformance](0025-three-product-layers.md) · 2026-08-28.

[Define defaults for furiwake and font registration](0026-facade-convenience-defaults.md) · 2026-09-01.

[Use the composed layout for editing](0027-the-layout-is-the-editor-surface.md) · 2026-09-01.

[Trace how composition reaches a result](0028-the-trace-is-not-a-diagnostic.md) · 2026-09-06.

[Define the coordinate space for drawing](0029-the-coordinate-system-is-a-contract.md) · 2026-09-06.

[Center constructs in the containing line](0030-a-construct-is-centered-in-its-line.md) · 2026-09-06.

[Reserve annotation space on the drawing side](0031-a-line-reserves-annotation-space-on-the-wrong-side.md) · 2026-09-06.

[Exclude collapsed leading space from reduction](0032-a-forced-break-leaves-a-line-that-under-reports-itself.md) · 2026-09-07.

[Keep inline and block sizes for ruby](0033-one-character-size-is-two-numbers.md) · 2026-09-07.

[Choose region breaks from the caller's plan](0034-the-block-axis-is-a-search-with-no-specification.md) · 2026-09-15.

[Prove general arithmetic and search laws in Lean](0038-the-lean-theorem-layer.md) · 2026-09-26.

[Derive the allocator's initial sums from Rust](0050-source-derived-native-sum-refinement.md) · date unrecorded.

[Derive the ceiling comparison from its production predicate](0051-source-derived-ceiling-comparison-refinement.md) · date unrecorded.

[Preserve the weighted allocation invariant at each step](0052-source-derived-weighted-level-transition.md) · date unrecorded.

## Proposed

[Check implementation bounds alongside general proofs](0039-complementary-verification.md) · 2026-10-13.

[Cancel blocked engine streams when progress stops](0040-cancellable-engine-pipes.md) · 2026-10-13.

[Connect Haskell proofs to production bindings](0041-haskell-native-source-proof-fragments.md) · 2026-10-13.

[Check reference tab arithmetic at its call sites](0042-reference-tab-source-proofs.md) · 2026-10-13.

[Reset line levels before visual reordering](0043-line-bidi-levels-and-lane-ownership.md) · 2026-10-13.

[Limit Rust syntax printing to development tests](0044-development-only-ast-printing.md) · 2026-10-14.

[Read public API contracts from the active Cargo targets](0045-public-api-source-ownership.md) · 2026-10-14.

[Preserve original construct order when choosing a class](0046-construct-class-precedence.md) · 2026-10-14.

[Measure annotations from each source member](0047-source-member-annotation-metrics.md) · 2026-10-14.

[Check centered field growth in Lean and Rust](0048-checked-native-refinements-for-scalar-layout-models.md) · 2026-10-15.

[Limit prefix expansion before a terminal centered tab](0049-effective-prefix-capacity-for-terminal-center-tabs.md) · 2026-10-15.

[Include font selection and rendering state in replay identity](0053-complete-font-state-in-replay-identities.md) · date unrecorded.

[Give each grapheme an editing cell within a ligature](0054-grapheme-cells-for-ligature-editing.md) · date unrecorded.

[Align endnotes with the end of the line](align-endnotes-with-the-end-of-the-line.md) · 2026-12-15.

[Align interlinear marks to the page grid](align-interlinear-marks-to-the-page-grid.md) · 2026-12-15.

[Anchor running heads and page numbers to the basic grid](anchor-running-heads-and-page-numbers-to-the-basic-grid.md) · 2026-12-15.

[Apply main text break rules to warichu](apply-main-text-break-rules-to-warichu.md) · 2026-12-14.

[Carry footnotes before later references](carry-footnotes-before-later-references.md) · 2026-12-14.

[Check JSON syntax before object keys](check-json-syntax-before-object-keys.md) · 2026-12-14.

[Check ruby ranges before run associations](check-ruby-ranges-before-run-associations.md) · 2026-12-16.

[Choose line and column breaks together](choose-line-and-column-breaks-together.md) · 2026-12-14.

[Collect vertical sidenotes by spread](collect-vertical-sidenotes-by-spread.md) · 2026-12-15.

[Credit rules only for checked outcomes](credit-rules-only-for-checked-outcomes.md) · 2026-12-17.

[Define each shared type once, in the core](define-shared-types-in-the-core.md) · 2026-12-26.

[Derive JSON results from consumed characters](derive-json-results-from-consumed-characters.md) · 2026-12-15.

[Derive page geometry from the character grid](derive-page-geometry-from-the-character-grid.md) · 2026-12-14.

[Exclude the interior of character pairs from layout boundaries](exclude-appendix-a-pairs-from-layout-boundaries.md) · 2026-12-16.

[Prove input decisions at engine entry points](extract-input-decisions-from-engine-entry-points.md) · 2026-12-15.

[Identify paragraphs by original source range](identify-paragraphs-by-original-source-range.md) · 2026-12-14.

[Index bilingual passages by section and source line](index-bilingual-passages-by-section-and-source-line.md) · 2026-12-15.

[Keep heading lines together at page boundaries](keep-heading-lines-together-at-page-boundaries.md) · 2026-12-14.

[Keep overflowing illustrations at the weighted boundary](keep-overflowing-illustrations-at-the-weighted-boundary.md) · 2026-12-14.

[Keep reference lines during illustration placement](keep-reference-lines-during-illustration-placement.md) · 2026-12-15.

[Keep ruby runs intact in jidori](keep-ruby-runs-intact-in-jidori.md) · 2026-12-14.

[Keep running head ranges local to their pages](keep-running-head-ranges-local-to-their-pages.md) · 2026-12-15.

[Keep script bands outside page cells](keep-script-bands-outside-page-cells.md) · 2026-12-16.

[Keep weighted level arithmetic connected to its caller](keep-weighted-level-arithmetic-source-bound.md) · 2026-12-15.

[Lay out the outermost warichu once](lay-out-the-outermost-warichu-once.md) · 2026-12-17.

[Name the conformance protocols after their requests](name-the-conformance-protocols-after-their-requests.md) · 2026-12-28.

[Name the rejected option in each error code](name-the-rejected-option-in-each-error-code.md) · 2026-12-27.

[Omit page numbers beside figures and tables](omit-page-numbers-beside-figures-and-tables.md) · 2026-12-15.

[Prefer earlier illustrations on equal cuts](prefer-earlier-illustrations-on-equal-cuts.md) · 2026-12-15.

[Preserve block identity across page breaks](preserve-block-identity-across-page-breaks.md) · 2026-12-14.

[Prove line composition rules independently of engine output](prove-line-composition-rules.md) · 2026-12-13.

[Read JSON with a bounded Rust cursor](read-json-with-a-bounded-rust-cursor.md) · 2026-12-15.

[Refuse paragraphs that exceed the construct or tab stop limit](refuse-paragraphs-above-composition-limits.md) · 2026-12-17.

[Repeat table headers by page parity](repeat-table-headers-by-page-parity.md) · 2026-12-14.

[Replay the page grid and document references](replay-page-grids-and-document-references.md) · 2026-12-14.

[Report request errors in field order](report-request-errors-in-field-order.md) · 2026-12-15.

[Report the first byte over budget](report-the-first-byte-over-budget.md) · 2026-12-14.

[Reserve a separate area for parallel notes](reserve-a-separate-area-for-parallel-notes.md) · 2026-12-16.

[Reserve footnote space during line search](reserve-footnote-space-during-line-search.md) · 2026-12-14.

[Keep source order across footnote fragments](retain-source-order-across-footnote-fragments.md) · 2026-12-14.

[Return search limits as layout refusals](return-search-limits-as-layout-refusals.md) · 2026-12-17.

[Rotate vertical script complexes](rotate-vertical-script-complexes.md) · 2026-12-17.

[Select expansion classes by line head permission](select-expansion-classes-by-line-head-permission.md) · 2026-12-17.

[Select script positions in measured documents](select-script-positions-in-measured-documents.md) · 2026-12-16.

[Share column space between anchored objects](share-column-space-between-anchored-objects.md) · 2026-12-14.

[Share line space with the following paragraph](share-line-space-with-the-following-paragraph.md) · 2026-12-15.

[Size math tokens within declared formulas](size-math-tokens-within-declared-formulas.md) · 2026-12-17.

[Space `%` and `％` after grouped numerals](space-percent-signs-after-grouped-numerals.md) · 2026-12-17.

[Support compatible dependencies and check Unicode data by operation](support-compatible-dependencies-and-check-unicode-data-by-operation.md) · 2026-12-27.

[Tab breaks follow construct permissions](tab-breaks-follow-construct-permissions.md) · 2026-12-13.

[Turn body lines before a spanning heading](turn-body-lines-before-a-spanning-heading.md) · 2026-12-15.

[Use page coordinates for drawing and editing](use-page-coordinates-for-drawing-and-editing.md) · 2026-12-14.

[Validate document requests independently of the sample engine](validate-document-requests-independently-of-the-sample-engine.md) · 2026-12-28.

[Verify reference engines by stage](verify-reference-engines-by-stage.md) · 2026-12-13.

[Wrap body lines in whole character cells](wrap-body-lines-in-whole-character-cells.md) · 2026-12-14.

[Write compact JSON in the Rust engine](write-compact-json-in-the-rust-engine.md) · 2026-12-16.

[Write one replay format for every document](write-one-replay-format-for-every-document.md) · 2026-12-27.

## Superseded

[Separate shared units from specification references](0015-the-crate-graph-and-the-inline-line-seam.md) · 2026-08-05 · [Successor](0022-unified-public-crate-and-process-conformance.md).

[Keep rule addresses out of shared geometry](0020-the-seam-carries-no-rule-address.md) · 2026-08-06 · [Successor](0022-unified-public-crate-and-process-conformance.md).

[Unify the public library and isolate process conformance](0022-unified-public-crate-and-process-conformance.md) · 2026-08-14 · [Successor](0025-three-product-layers.md).
