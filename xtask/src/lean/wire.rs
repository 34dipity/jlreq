// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read the byte budgets before translating a chunk to the remaining capacities.

use std::fmt::Write as _;

use super::center::{Definitions, Error, required};
use super::{Entry, Tree};
use crate::syntax;

const ROOT: &str = "crates/jlreq-conformance/src/sample_engine.rs";
const PROTOCOL: &str = "crates/jlreq-conformance/src/protocol/mod.rs";
const TRANSPORT: &str = "crates/jlreq-conformance/src/transport.rs";
const JSON: &str = "crates/jlreq-conformance/src/strict_json.rs";
const MODEL: &str = "proofs/lean/Jlreq/Wire.lean";
const PARAGRAPH: &str = "proofs/lean/Jlreq/Wire/Paragraph.lean";
const BREAKS: &str = "proofs/lean/Jlreq/Wire/Breaks.lean";
const MATH_TOKENS: &str = "proofs/lean/Jlreq/Wire/MathTokens.lean";
const REPLIES: &str = "proofs/lean/Jlreq/Wire/Replies.lean";
const NOTES: &str = "proofs/lean/Jlreq/Wire/Notes.lean";
const ATTACHMENTS: &str = "proofs/lean/Jlreq/Wire/Attachments.lean";
const REFERENCES: &str = "proofs/lean/Jlreq/Wire/References.lean";
const PREFLIGHT: &str = "proofs/lean/Jlreq/Wire/Preflight.lean";
const CONTINUOUS: &str = "proofs/lean/Jlreq/Wire/Continuous.lean";
const LAYOUT_ROWS: &str = "proofs/lean/Jlreq/Wire/LayoutRows.lean";
const ILLUSTRATION_PRIORITY: &str = "proofs/lean/Jlreq/Wire/IllustrationPriority.lean";
const LINE_SEARCH: &str = "proofs/lean/Jlreq/Wire/LineSearch.lean";
const PARAGRAPH_LIMITS: &str = "proofs/lean/Jlreq/Wire/ParagraphLimits.lean";
const HEADING_ADMISSION: &str = "proofs/lean/Jlreq/Wire/HeadingAdmission.lean";
const NOTE_ADMISSION: &str = "proofs/lean/Jlreq/Wire/NoteAdmission.lean";
const NOTE_ORDER: &str = "proofs/lean/Jlreq/Wire/NoteOrder.lean";
const NOTE_OVERFLOW: &str = "proofs/lean/Jlreq/Wire/NoteOverflow.lean";
const TABLE_ADMISSION: &str = "proofs/lean/Jlreq/Wire/TableAdmission.lean";
const PAGE_FAILURE: &str = "proofs/lean/Jlreq/Wire/PageFailure.lean";
const HEADING_PAIR: &str = "proofs/lean/Jlreq/Wire/HeadingPair.lean";
const TABLE_FAILURE: &str = "proofs/lean/Jlreq/Wire/TableFailure.lean";
const LINE_ADDRESSES: &str = "proofs/lean/Jlreq/Wire/LineAddresses.lean";
const SEARCH_WORK: &str = "proofs/lean/Jlreq/Wire/SearchWork.lean";
const SEARCH_REFUSAL: &str = "proofs/lean/Jlreq/Wire/SearchRefusal.lean";
const SEARCH_PRUNING: &str = "proofs/lean/Jlreq/Wire/SearchPruning.lean";
const REGULAR_WORK: &str = "proofs/lean/Jlreq/Wire/RegularWork.lean";
const EDGE_COSTS: &str = "proofs/lean/Jlreq/Wire/EdgeCosts.lean";
const DISPLAY_FORMULA: &str = "proofs/lean/Jlreq/Wire/DisplayFormula.lean";

const fn bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("sidenote_page", "read_document"),
        ("sidenote_clearance", "validate_separator"),
        ("shared_role", "read_role"),
        ("saved_endnote", "read_endnote"),
        ("saved_sidenote", "read_role"),
        ("saved_spacing", "read_inline_heading"),
        ("saved_span", "read_heading"),
        ("positive_unit", "positive_unit"),
        ("refusal_priority", "check_paragraphs"),
        ("complete_preflight", "check_paragraphs"),
        ("object_references", "check_anchors"),
        ("body_targets", "check_anchors"),
        ("earlier_endnotes", "check_anchors"),
        ("endnote_source", "check_anchors"),
        ("span_absent", "block_heading"),
        ("span_outside", "block_heading"),
        ("span_inside", "block_heading"),
        ("duplicate_reference", "check_anchors"),
        ("bounded_target", "check_anchors"),
        ("metric_exact", "page_grid"),
        ("metric_read", "page_grid"),
        ("metric_diagnostic", "page_grid"),
        ("page_values", "page_grid"),
        ("span_supply", "validate_tabs"),
        ("stop_bounds", "validate_tab_stops"),
        ("constraint_priority", "build"),
        ("internal_break", "validate_break"),
        ("stop_exact", "validate_tab_stop"),
        ("setting_priority", "validate_request"),
        ("measured_priority", "validate_request"),
        ("cluster_partition", "validate_input_clusters"),
        ("ocaml_step", "account_chunk"),
        ("ocaml_records", "read_limited_line"),
        ("racket_step", "account_chunk"),
        ("racket_records", "read_limited_line"),
        ("break_chunks", "append_limited_line"),
        ("gather_chunks", "append_limited_line"),
        ("rust_records", "read_limited_line"),
        ("haskell_records", "read_limited_line"),
        ("framing_pairs", "run_stream"),
        ("haskell_record", "run_stream"),
        ("records_delivered", "run_stream"),
        ("haskell_messages", "run_stream"),
        ("rust_record", "run_stream"),
        ("rust_messages", "run_stream"),
        ("delivery_pairs", "run_stream"),
        ("racket_record", "run_stream"),
        ("racket_messages", "run_stream"),
        ("ocaml_record", "run_stream"),
        ("ocaml_messages", "run_stream"),
        ("haskell_charge", "account_chunk"),
        ("haskell_count_safe", "read_limited_line"),
        ("skip_prefix", "blank_line"),
        ("racket_blank", "blank_line"),
        ("ocaml_blank", "blank_line"),
        ("haskell_blank", "blank_line"),
        ("line_payload", "run_stream"),
        ("alternating_leaves", "validate_spreads"),
        ("first_leaf", "validate_spreads"),
        ("fresh_rules", "validate_rules"),
        ("rule_values", "validate_rules"),
        ("rule_readers", "validate_rules"),
        ("suite_priority", "request_header"),
        ("recorded_grid", "validate_recorded_document"),
        ("recorded_priority", "request_header"),
        ("identity_exact", "envelope_identity"),
        ("header_priority", "request_header"),
        ("member_exact", "request_header"),
        ("header_order", "request_header"),
        ("decoded_header", "request_header"),
        ("rust_pair", "request_header"),
        ("ocaml_pair", "request_header"),
        ("ocaml_envelope", "request_header"),
        ("haskell_pair", "request_header"),
        ("haskell_envelope", "request_header"),
        ("envelope_priority", "request_header"),
        ("accepted_header", "request_header"),
        ("failure_index", "request_header"),
    ]
}

const fn note_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("depth_gap", "half_rounded_up"),
        ("reserve_depth", "take"),
        ("note_fit", "fits_column"),
        ("baseline_room", "grid_span"),
        ("column_room", "paginate"),
        ("margin_cell", "note_input"),
        ("margin_cells", "note_input"),
        ("note_on_title", "paginate"),
        ("capacity_rows", "collect_at"),
        ("native_depth", "append"),
        ("band_blocked", "overflow"),
        ("margin_blocked", "overflow"),
        ("margin_reason", "overflow"),
        ("valid_areas", "paginate"),
        ("note_issues", "overflow"),
        ("first_note_issue", "overflow"),
        ("note_overflow", "overflow"),
        ("overflow_clear", "overflow"),
        ("overflow_answer", "paginate"),
        ("overflow_calls", "run_stream"),
        ("overflow_run", "run_stream"),
        ("overflow_pairs", "run_stream"),
        ("stable_note_rows", "collect_at"),
        ("note_order_unique", "collect_at"),
        ("sorted_note_filter", "collect_at"),
        ("target_order", "collect_at"),
        ("body_note_order", "collect_at"),
        ("note_line_origin", "collect_at"),
        ("registered_names", "paginate"),
        ("placed_domain", "paginate"),
        ("registered_anchor", "paginate"),
        ("note_line_sequence", "collect_at"),
        ("collected_group", "collect_at"),
        ("ordered_group", "collect_at"),
        ("order_notes", "collect_at"),
        ("ordered_line", "collect_at"),
        ("ordered_answer", "paginate"),
        ("ordered_calls", "run_stream"),
        ("ordered_run", "run_stream"),
        ("ordered_pairs", "run_stream"),
        ("note_coverage", "note_input"),
        ("note_jobs", "paginate"),
        ("note_row_count", "collect_at"),
        ("note_guard", "collect_at"),
        ("admitted_note", "collect_at"),
        ("register_notes", "collect_at"),
        ("first_note_refusal", "collect_at"),
        ("note_results", "collect_at"),
        ("note_result", "collect_at"),
        ("note_reports", "collect_at"),
        ("note_tags", "collect_at"),
        ("registration_answer", "paginate"),
        ("registration_calls", "run_stream"),
        ("registration_run", "run_stream"),
        ("registration_pairs", "run_stream"),
    ]
}

const fn display_formula_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("class_priority", "formula_break_penalty"),
        ("display_selection", "formula_break_penalty"),
        ("display_first", "formula_break_penalty"),
        ("scalar_math_class", "single_has_class"),
        ("following_class", "single_cluster_character"),
        ("inside_display", "formula_break_penalty"),
        ("display_fee", "formula_break_penalty"),
        ("inline_fee", "formula_break_penalty"),
        ("display_duplicate", "formula_break_penalty"),
        ("display_priority", "formula_break_penalty"),
        ("display_saving", "candidate_charges"),
        ("three_token_costs", "candidate_charges"),
    ]
}

const fn edge_costs_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("fee_sum", "component_sum"),
        ("line_product", "multiply_up_to"),
        ("fee_repeat", "repeat_up_to"),
        ("component_overrun", "line_overrun"),
        ("short_units", "line_shortfall"),
        ("rounded_parts", "line_shortfall"),
        ("rust_parts", "line_shortfall"),
        ("component_parts", "line_shortfall"),
        ("component_badness", "line_badness"),
        ("fee_total", "candidate_charges"),
        ("edge_cost", "candidate_charges"),
        ("exact_edge", "candidate_charges"),
        ("edge_floor", "candidate_charges"),
    ]
}

const fn regular_work_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("minimum_term", "cluster_own_advance"),
        ("minimum_prefix", "prepare_measurement_indexes"),
        ("cost_rows", "cost_sum"),
        ("cost_scan", "search"),
        ("regular_retry", "buy_off_a_widow"),
        ("regular_keys", "prepare_indexes"),
        ("regular_table", "search"),
        ("cost_ceiling", "component_sum"),
        ("inspect_costs", "search_edge"),
        ("regular_fits", "search_bound_stops"),
        ("unit_charges", "search_edge"),
        ("charge_until", "charge_transitions"),
        ("regular_work", "search"),
        ("regular_path", "backtrack"),
        ("regular_lines", "buy_off_a_widow"),
        ("regular_breaks", "compose_inner"),
        ("priced_breaks", "compose_inner"),
        ("priced_calls", "run_stream"),
        ("priced_pairs", "run_stream"),
        ("regular_dense", "search"),
        ("regular_excess", "charge_transitions"),
    ]
}

const fn search_pruning_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("width_floor", "fast_minimum_width"),
        ("floor_stop", "search_lower_bound_exceeds"),
        ("floor_rank", "search_bound_stops"),
        ("prune_scan", "search_edge"),
        ("regular_inspection", "search"),
        ("inspection_bound", "search_edge"),
        ("fitting_partition", "search_bound_stops"),
        ("dense_inspections", "search"),
        ("count_regular", "search_edge"),
        ("retry_inspections", "buy_off_a_widow"),
    ]
}

const fn search_refusal_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("metered_breaks", "compose_inner"),
        ("metered_input", "compose_inner"),
        ("metered_paragraph", "compose_block"),
        ("metered_exhaustion", "compose_block"),
        ("boundary_charge", "search"),
        ("excess_text", "admit_paragraph"),
        ("measured_work", "prepare_indexes"),
        ("excess_measurement", "compose_block"),
        ("search_failure", "compose_block"),
        ("standalone_exhaustion", "paragraph_response"),
        ("continuous_exhaustion", "text_response"),
        ("note_exhaustion", "collect_at"),
        ("feed_keep", "run_stream"),
        ("close_keep", "run_stream"),
        ("continued_reply", "run_stream"),
        ("registration_checks", "admit_paragraph"),
        ("regular_input", "prepare_indexes"),
        ("registration_breaks", "prepare_indexes"),
        ("recorded_excess", "paragraph_response"),
        ("continued_exhaustion", "run_stream"),
        ("budget_calls", "run_stream"),
        ("registered_exhaustion", "paginate"),
        ("budget_pairs", "run_stream"),
    ]
}

const fn search_work_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("checked_charge", "charged_search_transitions"),
        ("charge_all", "charge_transitions"),
        ("charge_span", "search_edge"),
        ("grow_totals", "measure_candidate_line"),
        ("span_charge", "search_edge"),
        ("work_step", "search_edge"),
        ("work_total", "search"),
        ("merge_visit", "search_edge"),
        ("final_charge", "search"),
        ("origin_charge", "search_edge"),
        ("origin_step", "search_edge"),
        ("origin_capacity", "charged_search_transitions"),
        ("origin_run", "charge_transitions"),
        ("origin_total", "search"),
        ("compact_visits", "search"),
        ("counted_work", "search"),
        ("pass_charges", "buy_off_a_widow"),
        ("retry_work", "buy_off_a_widow"),
        ("unpruned_work", "search"),
        ("unpruned_pairs", "search"),
        ("charged_positions", "prepare_indexes"),
        ("charged_lines", "buy_off_a_widow"),
        ("charge_decision", "compose_inner"),
    ]
}

const fn line_addresses_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("candidate_bytes", "prepare_candidates"),
        ("reachable_bytes", "prepare_candidates"),
        ("address_bytes", "prepare_candidates"),
        ("reachable_lookup", "page_search"),
        ("candidate_item", "prepare_indexes"),
        ("item_bytes", "prepare_indexes"),
        ("visible_byte", "prepare_candidates"),
        ("position_index", "candidate_line"),
        ("line_byte", "candidate_line"),
        ("line_index", "candidate_line"),
        ("line_address", "page_search"),
        ("line_visits", "page_search"),
        ("reached_bytes", "page_failure"),
        ("reached_indices", "page_failure"),
        ("line_attempt", "attach_tables"),
        ("byte_history", "page_failure"),
        ("indexed_failures", "failed_table"),
        ("attempt_index", "attach_tables"),
        ("index_history", "page_search"),
        ("history_fits", "prepare_candidates"),
        ("native_history", "page_search"),
        ("indexed_stop", "page_failure"),
    ]
}

const fn table_failure_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("paragraph_tables", "with_table"),
        ("local_tables", "with_table"),
        ("named_tables", "with_table"),
        ("released_tables", "place_tables"),
        ("table_registrations", "with_table"),
        ("table_names", "with_table"),
        ("table_ordinal", "place_tables"),
        ("table_ordinal_order", "place_tables"),
        ("line_table_ordinal", "place_tables"),
        ("failure_rank", "attach_tables"),
        ("ranked_choice", "attach_tables"),
        ("choose_failure", "attach_tables"),
        ("record_table", "attach_tables"),
        ("maximum_table", "attach_tables"),
        ("failed_name", "failed_table"),
        ("reverse_table", "failed_table"),
        ("failed_at_line", "failed_table"),
        ("registration_bound", "failed_table"),
        ("same_table_stops", "page_failure"),
        ("reached_attempts", "page_failure"),
        ("recorded_stop", "page_failure"),
        ("history_blockage", "page_failure"),
        ("reported_table", "page_failure"),
        ("eligible_tables", "validate_page_plan"),
        ("comparable_histories", "page_search"),
        ("history_calls", "run_stream"),
        ("history_run", "run_stream"),
        ("history_pairs", "run_stream"),
    ]
}

const fn heading_pair_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("block_directions", "unpaired"),
        ("admitted_pair", "validate_page_plan"),
        ("heading_mode", "page_search"),
        ("paired_body", "unpaired"),
        ("rust_pair_modes", "unpaired"),
        ("rust_missing", "unpaired"),
        ("unpaired_bound", "unpaired"),
        ("first_unpaired", "unpaired"),
        ("pair_prefix", "page_search"),
        ("pair_barrier", "page_search"),
        ("pair_reach", "page_search"),
        ("heading_step", "page_search"),
        ("heading_advance", "page_search"),
        ("heading_walk", "page_search"),
        ("before_heading", "page_search"),
        ("heading_bound", "page_search"),
        ("no_complete_pair", "page_search"),
        ("reached_heading", "page_failure"),
        ("same_heading", "page_failure"),
        ("heading_response", "page_failure"),
        ("heading_refusal", "page_failure"),
        ("pair_search", "page_search"),
        ("heading_attempt", "page_search"),
        ("paired_calls", "run_stream"),
        ("paired_run", "run_stream"),
        ("paired_pairs", "run_stream"),
    ]
}

const fn page_result_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("reached_bound", "page_failure"),
        ("reached_page", "page_failure"),
        ("reached_member", "page_failure"),
        ("reached_maximum", "page_failure"),
        ("reached_set", "page_failure"),
        ("reached_index", "page_failure"),
        ("page_block_at", "page_failure"),
        ("blocked_table", "page_failure"),
        ("blocked_paragraph", "page_failure"),
        ("blocked_bound", "page_failure"),
        ("page_problem", "page_failure"),
        ("page_problem_present", "page_failure"),
        ("finish_blocked", "page_failure"),
        ("finish_selected", "paginate"),
        ("unpaired_domain", "paginate"),
        ("finish_page", "paginate"),
        ("same_blockage", "page_failure"),
        ("page_problem_equal", "page_failure"),
        ("same_attempt", "page_search"),
        ("comparable_pages", "paginate"),
        ("page_answer", "paginate"),
        ("eligible_blocks", "paginate"),
        ("page_calls", "run_stream"),
        ("page_run", "run_stream"),
        ("page_pairs", "run_stream"),
    ]
}

const fn pagination_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("reserve_lines", "reserve"),
        ("take_rows", "data_rows"),
        ("table_cells", "covering_cells"),
        ("reserve_groups", "reserve"),
        ("first_fragment", "fragment"),
        ("table_input", "table_input"),
        ("table_inputs", "table_input"),
        ("table_target", "check_table"),
        ("located_tables", "check_tables"),
        ("table_rejected", "check_table"),
        ("table_fits", "check_table"),
        ("table_order", "with_table"),
        ("failed_registration", "check_tables"),
        ("registration_lookup", "check_tables"),
        ("failed_table", "check_tables"),
        ("first_failed_table", "check_tables"),
        ("tables_clear", "check_tables"),
        ("table_problem", "page_failure"),
        ("table_answer", "paginate"),
        ("table_domain", "paginate"),
        ("table_calls", "run_stream"),
        ("table_run", "run_stream"),
        ("table_pairs", "run_stream"),
        ("heading_grid", "paginate"),
        ("span_fits_grid", "measure"),
        ("span_last_start", "last_start"),
        ("declared_blocks", "parse_request"),
        ("heading_guard", "paginate"),
        ("page_block_issue", "paginate"),
        ("admit_blocks", "reserve_block"),
        ("page_offsets", "paginate"),
        ("admitted_jobs", "paginate"),
        ("heading_answer", "paginate"),
        ("heading_calls", "run_stream"),
        ("heading_run", "run_stream"),
        ("heading_pairs", "run_stream"),
        ("count_limit", "paragraph_limit"),
        ("source_end", "admit_paragraph"),
        ("input_limit", "admit_paragraph"),
        ("paragraph_failure", "admit_paragraph"),
        ("limit_record", "text_response"),
        ("limited_paragraph", "paragraph_response"),
        ("discard_rows", "text_response"),
        ("limited_rows", "text_response"),
        ("limited_output", "text_response"),
        ("limit_calls", "run_stream"),
        ("limit_run", "run_stream"),
        ("limit_pairs", "run_stream"),
        ("line_sum", "cost_sum"),
        ("tuple_before", "search_candidate_precedes"),
        ("rank_winner", "search_candidate_precedes"),
        ("partition_floor", "search"),
        ("line_open", "search"),
        ("search_rank", "search_edge"),
        ("line_keys", "prepare_candidates"),
        ("line_table", "search"),
        ("line_search_attained", "search"),
        ("line_search_minimum", "search"),
        ("line_path", "backtrack"),
        ("replace_lines", "buy_off_a_widow"),
        ("line_passes", "buy_off_a_widow"),
        ("line_passes_partition", "buy_off_a_widow"),
        ("searched_paragraph", "compose_inner"),
        ("line_search_calls", "run_stream"),
        ("line_search_run", "run_stream"),
        ("line_search_pairs", "run_stream"),
        ("picture_target", "paginate"),
        ("picture_depth", "first_oversize_illustration"),
        ("picture_flag", "first_oversize_illustration"),
        ("picture_scan", "first_oversize_illustration"),
        ("first_picture", "first_oversize_illustration"),
        ("picture_refusal", "refusal"),
        ("picture_choice", "paginate"),
        ("illustration_calls", "run_stream"),
        ("illustration_run", "run_stream"),
        ("illustration_pairs", "run_stream"),
    ]
}

const fn layout_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("write_unit", "layout_json"),
        ("output_labels", "layout_json"),
        ("output_dimensions", "size_json"),
        ("output_box", "layout_json"),
        ("output_cluster", "layout_json"),
        ("output_symbol", "layout_json"),
        ("output_attachment", "layout_json"),
        ("output_trim", "layout_json"),
        ("output_diagnostic", "layout_json"),
        ("output_array", "layout_json"),
        ("output_line", "layout_json"),
        ("paragraph_rows", "layout_json"),
        ("paragraph_counts", "layout_json"),
        ("standalone_record", "paragraph_response"),
        ("compose_rows", "text_response"),
        ("standalone_answer", "paragraph_response"),
        ("composition_domain", "compose_block"),
        ("paragraph_calls", "run_stream"),
        ("paragraph_run", "run_stream"),
        ("paragraph_pairs", "run_stream"),
        ("tag_item", "text_response"),
        ("store_items", "text_response"),
        ("store_rows", "text_response"),
        ("collect_rows", "text_response"),
        ("continuous_refusal", "text_response"),
        ("continuous_failure", "text_response"),
        ("assembled_groups", "text_response"),
        ("continuous_inputs", "place_document"),
        ("continuous_jobs", "text_response"),
        ("reply_grid", "place_document"),
        ("continuous_fields", "text_response"),
        ("compact_members", "write_json"),
        ("document_envelope_bytes", "run_stream"),
        ("block_refusal", "text_response"),
        ("continuous_record", "text_response"),
        ("continuous_domain", "text_response"),
        ("continuous_output", "text_response"),
        ("continuous_calls", "run_stream"),
        ("continuous_run", "run_stream"),
        ("continuous_pairs", "run_stream"),
        ("body_page_fields", "read_document"),
        ("note_page_fields", "note_input"),
        ("page_build", "parse_request"),
        ("scan_builders_append", "check_paragraphs"),
        ("validation_issue", "check_paragraphs"),
        ("deferred_builders", "check_paragraphs"),
        ("document_build_order", "check_paragraphs"),
        ("document_build", "check_paragraphs"),
        ("decoded_grid", "read_document"),
        ("successful_scan", "check_paragraphs"),
        ("route_layout", "place_document"),
        ("body_routes", "place_document"),
        ("select_layout", "document_response"),
        ("preflight_domain", "run_stream"),
        ("preflight_run", "run_stream"),
        ("preflight_pairs", "run_stream"),
    ]
}

const fn attachment_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("insert_keys", "check_anchors"),
        ("distinct_keys", "check_anchors"),
        ("document_distinct", "check_anchors"),
        ("page_role_present", "read_document"),
        ("role_issue", "read_document"),
        ("reference_byte", "check_anchors"),
        ("reference_entry", "check_anchors"),
        ("reference_member", "check_anchors"),
        ("extend_index", "check_anchors"),
        ("scan_marks", "check_anchors"),
        ("read_note_orientation", "note_input"),
        ("note_orientations", "read_document"),
        ("missing_target", "check_anchors"),
        ("all_targets", "check_anchors"),
        ("note_lookup", "check_anchors"),
        ("object_lookup", "check_anchors"),
        ("object_coverage", "check_anchors"),
        ("skip_index", "check_anchors"),
        ("reference_checks", "check_anchors"),
        ("resolved_references", "check_anchors"),
        ("reference_domain", "run_stream"),
        ("reference_run", "run_stream"),
        ("reference_pairs", "run_stream"),
        ("attachment_mark", "read_anchor"),
        ("weight_pair", "figure_input"),
        ("picture_weights", "figure_input"),
        ("attachment_unit", "wrap_input"),
        ("wrap_settings", "wrap_input"),
        ("read_picture", "figure_input"),
        ("row_depth", "table_input"),
        ("table_group", "table_input"),
        ("data_rows", "table_input"),
        ("group_depth", "table_input"),
        ("group_sum_bound", "table_input"),
        ("table_choice", "table_input"),
        ("table_parts", "table_input"),
        ("read_table", "table_input"),
        ("paged_list", "read_document"),
        ("attachments_after_notes", "read_document"),
        ("attachment_run", "run_stream"),
        ("attachment_pairs", "run_stream"),
        ("attachment_domain", "run_stream"),
        ("margin_measure", "note_input"),
        ("document_band", "read_document"),
        ("note_input_fields", "note_input"),
        ("note_geometry", "note_input"),
        ("vacant_note", "note_input"),
        ("paragraph_coverage", "measured_text"),
        ("note_body", "note_input"),
        ("read_note", "note_input"),
        ("document_items", "document_items"),
        ("measured_notes", "read_document"),
        ("compact_domain", "run_stream"),
        ("note_run", "run_stream"),
        ("note_pairs", "run_stream"),
        ("note_domain", "run_stream"),
    ]
}

const fn refusal_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("output_bytes", "write_quoted"),
        ("output_lt", "write_json"),
        ("output_order", "write_json"),
        ("rust_hex_digit", "write_quoted"),
        ("writer_control", "write_quoted"),
        ("writer_scalar", "write_quoted"),
        ("byte_output", "write_quoted"),
        ("quoted_text", "write_quoted"),
        ("quoted_bytes", "write_quoted"),
        ("sorted_members", "write_json"),
        ("member_bytes", "write_json"),
        ("joined_items", "write_json"),
        ("member_permutation", "write_json"),
        ("string_token", "write_quoted"),
        ("rendered_object", "write_json"),
        ("compact_chars", "write_json"),
        ("printable_reply", "write_json"),
        ("compact_json", "write_json"),
        ("native_record", "run_stream"),
        ("compact_run", "run_stream"),
        ("compact_pairs", "run_stream"),
        ("rust_refused", "unanswered"),
        ("point_reply", "refusal_json"),
        ("recorded_point", "validate_response"),
        ("reply_envelope", "run_stream"),
        ("read_reply", "run_stream"),
        ("reply_tree", "paragraph_response"),
        ("reply_run", "run_stream"),
        ("tab_source", "validate_tabs"),
        ("page_tab_issue", "validate_tabs"),
        ("page_preflight", "parse_request"),
        ("generated_candidates", "add_automatic_breaks"),
        ("measured_math", "single_cluster_character"),
        ("adjacent_atom", "boundary_touches_math_token"),
        ("atom_refuses", "blocked_break_boundaries"),
        ("caller_offset", "refuse_breaks_inside_constructs"),
        ("caller_run", "run_stream"),
        ("single_math_rows", "single_has_class"),
        ("scalar_listed", "single_has_class"),
        ("listed_key", "fold"),
        ("selected_math_class", "is_math_token"),
        ("racket_listings", "single_has_class"),
        ("racket_math_key", "fold"),
        ("selected_singleton", "single_cluster_character"),
        ("math_token", "is_math_token"),
        ("classified_run", "run_stream"),
        ("classified_pairs", "run_stream"),
        ("written_boundary", "boundaries_strictly_inside"),
        ("boundary_mask", "boundaries_strictly_inside"),
        ("byte_mask", "blocked_break_boundaries"),
        ("beside_token", "boundary_touches_math_token"),
        ("ruby_held", "blocked_break_boundaries"),
        ("row_held", "blocked_break_boundaries"),
        ("point_held", "blocked_break_boundaries"),
        ("minimum_break", "refuse_breaks_inside_constructs"),
        ("fold_blocked", "refuse_breaks_inside_constructs"),
        ("first_blocked_offset", "refuse_breaks_inside_constructs"),
        ("refused_offset", "refuse_breaks_inside_constructs"),
        ("refusal_run", "run_stream"),
        ("refusal_pairs", "run_stream"),
    ]
}

const fn paragraph_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("stop_issue", "validate_tab_stops"),
        ("stacked_lane", "stacks_text_off_the_line"),
        ("in_lane_prefix", "outside_lanes"),
        ("lane_mask", "line_tab_mask"),
        ("tab_character", "line_tab_mask"),
        ("input_tab", "line_tab_mask"),
        ("mandatory_points", "validate_breaks"),
        ("iterated_tabs", "validate_tabs"),
        ("terminal_supply", "validate_tabs"),
        ("start_counts", "validate_tabs"),
        ("reached_supply", "validate_tabs"),
        ("interval_counts", "validate_tabs"),
        ("tab_supply", "validate_tabs"),
        ("tab_issue", "validate_tabs"),
        ("builder_issue", "parse_request"),
        ("builder_run", "run_stream"),
        ("builder_pairs", "run_stream"),
        ("nesting_accepted", "validate_construct_nesting"),
        ("distinct_offsets", "validate_breaks"),
        ("offset_domain", "validate_break"),
        ("offset_issue", "validate_breaks"),
        ("declared_splits", "validate_construct_breaks"),
        ("measured_ordinal", "cluster_ordinal"),
        ("subline_capacity", "validate_construct_breaks"),
        ("split_matches", "validate_construct_breaks"),
        ("furiwake_issue", "validate_construct_breaks"),
        ("break_issue", "parse_request"),
        ("break_run", "run_stream"),
        ("break_pairs", "run_stream"),
        ("reading_issue", "parse_construct"),
        ("annotation_issue", "parse_construct"),
        ("base_issue", "validate_construct"),
        ("construct_domain", "validate_construct"),
        ("construct_issue", "parse_request"),
        ("assigned_domain", "run_stream"),
        ("construct_run", "run_stream"),
        ("construct_pairs", "run_stream"),
        ("cluster_piece", "validate_clusters"),
        ("key_pieces", "validate_clusters"),
        ("effective_frame", "parse_shaped_text"),
        ("key_permitted", "covers_multiple_keys"),
        ("input_spans", "parse_shaped_text"),
        ("measured_key", "validate_clusters"),
        ("key_issue", "validate_clusters"),
        ("text_edge", "cluster_boundary"),
        ("profile_value", "profile_style"),
        ("effective_choice", "apply_style_setting"),
        ("write_slot", "apply_style_setting"),
        ("indexed_answer", "parse_style"),
        ("native_choice", "parse_style"),
        ("style_values", "answers"),
        ("style_values_total", "answers"),
        ("supplied_style", "parse_style"),
        ("supplied_admission", "validate_style"),
        ("block_styles", "parse_style"),
        ("assigned_run", "run_stream"),
        ("assigned_pairs", "run_stream"),
        ("style_answer", "validate_style"),
        ("style_inputs", "validate_style"),
        ("exclusion_defaults", "validate_style"),
        ("fold_answer", "validate_style"),
        ("style_override", "validate_style"),
        ("style_profile", "validate_style"),
        ("resolved_exclusions", "compatible_kinsoku"),
        ("style_name", "validate_style"),
        ("style_object", "validate_style"),
        ("style_order", "validate_style"),
        ("read_style", "validate_style"),
        ("style_run", "run_stream"),
        ("style_pairs", "run_stream"),
        ("style_error_pairs", "run_stream"),
        ("style_exclusions", "compatible_kinsoku"),
    ]
}

const fn measured_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("same_measure", "i32_value"),
        ("same_mark", "only_fields"),
        ("note_dimension", "note_input"),
        ("clusters_empty", "validate_input_clusters"),
        ("option_domain", "validate_text"),
        ("block_domain", "read_document"),
        ("frame_preserves", "run_stream"),
        ("lookup_domain", "parse_json"),
        ("input_budget", "validate_text"),
        ("break_offset", "validate_break"),
        ("break_fields", "validate_break"),
        ("stop_character", "validate_tab_stop"),
        ("stop_fields", "validate_tab_stop"),
        ("indent_field", "validate_text"),
        ("option_checks", "validate_text"),
        ("option_result", "validate_text"),
        ("paragraph_fields", "validate_text"),
        ("paragraph_blocks", "read_document"),
        ("option_run", "run_stream"),
        ("option_pairs", "run_stream"),
        ("option_independence", "run_stream"),
        ("option_error_pairs", "run_stream"),
        ("construct_count", "positive_u16"),
        ("input_scalar", "one_char"),
        ("construct_side", "annotated_fields"),
        ("ruby_fields", "validate_construct"),
        ("construct_payload", "validate_construct"),
        ("construct_fields", "validate_construct"),
        ("construct_array", "validate_items"),
        ("ruby_advance", "parse_construct"),
        ("ruby_walk", "parse_construct"),
        ("ruby_associations", "parse_construct"),
        ("mono_base", "cluster_span"),
        ("ruby_bases", "validate_construct"),
        ("checked_ruby", "parse_construct"),
        ("cluster_edges", "cluster_boundary"),
        ("pair_neighbors", "splits_appendix_pair"),
        ("pair_flag", "splits_appendix_pair"),
        ("layout_edge", "cluster_boundary"),
        ("annotation_fields", "validate_annotation"),
        ("annotation_empty", "validate_annotation"),
        ("annotation_coverage", "validate_annotation"),
        ("span_boundary", "validate_ruby_slice"),
        ("ruby_interval", "validate_ruby_slice"),
        ("ruby_slice", "validate_ruby_slice"),
        ("ruby_run_fields", "validate_construct"),
        ("ruby_run_array", "validate_construct"),
        ("native_bounds", "offset"),
        ("cluster_fields", "validate_input_clusters"),
        ("input_clusters", "validate_input_clusters"),
        ("measured_check", "validate_text"),
        ("measured_blocks", "read_document"),
        ("measured_run", "run_stream"),
        ("measured_pairs", "run_stream"),
        ("measured_independence", "run_stream"),
        ("measured_error_pairs", "run_stream"),
    ]
}

const fn request_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("string_length", "parse_json"),
        ("bounded_json", "parse_json"),
        ("field_domain", "request_header"),
        ("item_domain", "parse_json"),
        ("bounded_stream", "run_stream"),
        ("recorded_domain", "run_stream"),
        ("haskell_boundary", "validate_input_clusters"),
        ("racket_boundary", "validate_input_clusters"),
        ("ocaml_boundary", "validate_input_clusters"),
        ("rust_spans", "validate_input_clusters"),
        ("haskell_spans", "validate_input_clusters"),
        ("folded_spans", "validate_input_clusters"),
        ("source_coverage", "validate_input_clusters"),
        ("covered_end", "validate_input_clusters"),
        ("input_indent", "endnote_input"),
        ("input_span", "block_heading"),
        ("input_role", "paragraph_block"),
        ("fresh_geometry", "measured_text"),
        ("inherited_order", "measured_text"),
        ("prepared_block", "paragraph_block"),
        ("input_blocks", "read_document"),
        ("block_failure", "read_document"),
        ("block_run", "run_stream"),
        ("block_delivery_pairs", "run_stream"),
        ("block_independence", "run_stream"),
        ("block_error_pairs", "run_stream"),
        ("frame_conflict", "read_document"),
        ("document_frame", "read_document"),
        ("frame_priority", "read_document"),
        ("frame_run", "run_stream"),
        ("frame_delivery_pairs", "run_stream"),
        ("frame_error_pairs", "run_stream"),
        ("band_measure", "parallel_measure"),
        ("measured_kind", "read_document"),
        ("parallel_selection", "read_document"),
        ("parallel_area_measure", "note_input"),
        ("page_insertion", "label_pages"),
        ("page_numbers", "label_pages"),
        ("head_combination", "empty_document"),
        ("requested_labels", "page_labels"),
        ("page_metrics", "page_grid"),
        ("line_minima", "line_minima"),
        ("page_span", "grid_span"),
        ("requested_axes", "page_grid"),
        ("parallel_direction", "parallel_grid"),
        ("parallel_fits", "parallel_grid"),
        ("read_parallel_area", "parallel_grid"),
        ("parallel_grid", "parallel_grid"),
        ("parallel_dimensions", "parallel_grid"),
        ("requested_grid", "read_document_grid"),
        ("request_geometry", "expected_grid"),
        ("recorded_checks", "request_header"),
        ("recorded_run", "run_stream"),
        ("recorded_independence", "run_stream"),
        ("recorded_delivery_pairs", "run_stream"),
        ("recorded_error_pairs", "run_stream"),
    ]
}

const fn saved_response_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("saved_fields", "only_fields"),
        ("saved_offsets", "offset_pair"),
        ("saved_units", "i32_value"),
        ("ocaml_single_scalar", "one_char"),
        ("saved_line", "validate_line"),
        ("saved_paragraph", "validate_response"),
        ("refusal_endpoints", "validate_document_response"),
        ("document_refusal", "validate_document_response"),
        ("continuous_spreads", "validate_document_rows"),
        ("continuous_response", "validate_document_response"),
        ("column_consumption", "validate_columns"),
        ("saved_column", "validate_columns"),
        ("saved_page", "validate_spreads"),
        ("saved_partition", "validate_spreads"),
        ("saved_links", "continuation"),
        ("fragment_flags", "validate_table"),
        ("saved_table", "validate_table"),
        ("saved_picture", "validate_figure"),
        ("saved_object_row", "validate_document_rows"),
        ("separator_edges", "validate_separator"),
        ("saved_separator", "validate_separator"),
        ("saved_text_row", "validate_document_rows"),
        ("facing_mark", "facing_page"),
        ("pending_marks", "validate_footnotes"),
        ("pending_member", "validate_footnotes"),
        ("parallel_step", "validate_footnotes"),
        ("saved_note_step", "validate_footnotes"),
        ("saved_row_fold", "validate_footnotes"),
        ("saved_body_only", "validate_footnotes"),
        ("saved_rows", "validate_document_rows"),
        ("recorded_column", "expected_grid"),
        ("recorded_dimensions", "expected_grid"),
        ("recorded_capacity", "expected_grid"),
        ("saved_paged", "validate_document_response"),
        ("saved_document", "validate_recorded_document"),
    ]
}

const fn reader_bindings() -> &'static [(&'static str, &'static str)] {
    &[
        ("note_continuation", "verify_link"),
        ("note_channels", "verify_link"),
        ("note_origin", "verify_link"),
        ("recorded_length", "validate_document_rows"),
        ("margin_notes", "record"),
        ("sidenote_edge", "record"),
        ("occupied_columns", "validate_columns"),
        ("column_capacity", "expected_grid"),
        ("token_range", "number_syntax"),
        ("script_choice", "script_position"),
        ("script_default", "script_position"),
        ("script_edges", "place_attached_run"),
        ("racket_pair", "request_header"),
        ("racket_envelope", "request_header"),
        ("token_zero", "read_number"),
        ("number_priority", "parse_json"),
        ("haskell_decimal", "parse_json"),
        ("ocaml_decimal", "parse_json"),
        ("racket_decimal", "parse_json"),
        ("json_traversals", "parse_json"),
        ("complete_decimal", "parse_json"),
        ("prefix_boundary", "parse_json"),
        ("valid_numbers", "parse_json"),
        ("reader_answers", "parse_json"),
        ("checked_tree", "parse_json"),
        ("json_success", "parse_json"),
        ("json_answers", "parse_json"),
        ("json_delivery_pairs", "run_stream"),
        ("request_answers", "run_stream"),
        ("request_diagnostic", "run_stream"),
        ("request_success", "run_stream"),
        ("header_delivery_pairs", "run_stream"),
        ("probe_success", "request_header"),
        ("failure_prefix", "run_stream"),
        ("header_independence", "run_stream"),
        ("early_pairs", "run_stream"),
        ("rust_json", "parse_json"),
        ("haskell_json", "parse_json"),
        ("racket_json", "parse_json"),
        ("ocaml_json", "parse_json"),
        ("repeated_exact", "visit_map"),
        ("key_scope", "parse_json"),
        ("syntax_first", "parse_json"),
        ("read_chunks", "run_stream"),
        ("stream_partition", "run"),
        ("stream_error", "run_stream"),
        ("charge_first", "account_chunk"),
        ("charge_split", "append_limited_line"),
    ]
}

pub(super) fn check(tree: &Tree, entries: &[Entry]) -> Result<(), Error> {
    if !tree.paths.contains(ROOT) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    for &(suffix, binding) in bindings()
        .iter()
        .chain(reader_bindings())
        .chain(saved_response_bindings())
        .chain(paragraph_bindings())
        .chain(refusal_bindings())
        .chain(attachment_bindings())
        .chain(layout_bindings())
        .chain(note_bindings())
        .chain(display_formula_bindings())
        .chain(edge_costs_bindings())
        .chain(regular_work_bindings())
        .chain(search_pruning_bindings())
        .chain(search_refusal_bindings())
        .chain(search_work_bindings())
        .chain(line_addresses_bindings())
        .chain(table_failure_bindings())
        .chain(heading_pair_bindings())
        .chain(page_result_bindings())
        .chain(pagination_bindings())
        .chain(measured_bindings())
        .chain(request_bindings())
    {
        let name = format!("Jlreq.Wire.{suffix}");
        if !entries
            .iter()
            .any(|entry| entry.name == name && entry.rust == binding)
        {
            return Err(Error::Missing(name));
        }
    }
    let model = Definitions::read(tree, MODEL, "Wire")?;
    saved_titles(tree, &model)?;
    document_order(tree, &model)?;
    request_fields(tree, &model)?;
    paragraph(tree, &model)?;
    decoded_keys(tree, &model)?;
    framing(tree, &model)
}

fn saved_titles(tree: &Tree, model: &Definitions) -> Result<(), Error> {
    tree.primitives(required(tree, "crates/jlreq/src/document.rs")?, NOTE_SOURCE)?;
    tree.primitives(required(tree, "crates/jlreq/src/pages.rs")?, NOTE_ROLE)?;
    let source = required(tree, "crates/jlreq/src/replay.rs")?;
    for (compact, selected) in [
        ("compact.is_none()", "compact.isNone"),
        ("compact.is_some()", "compact.isSome"),
    ] {
        if tree
            .primitives(source, &SAVED_ROLES.replace("COMPACT", compact))
            .is_ok()
        {
            return model.check(&TITLE_FIELDS.replace("COMPACT", selected));
        }
    }
    Err(Error::Unsupported("replay heading and reference fields"))
}

const NOTE_SOURCE: &str = r#"
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlockRole {
    Body,
    Heading(crate::BlockHeading),
    Spanning(crate::SpanningHeading),
    Inline(crate::InlineHeading),
    Footnote(Anchor),
    Sidenote(Anchor),
    Parallel(Anchor),
    Endnote(crate::Endnote),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentBlock {
    pub(crate) id: String,
    pub(crate) role: BlockRole,
    pub(crate) range: Range<usize>,
}

impl DocumentBlock {
    #[must_use]
    pub const fn heading(&self) -> Option<crate::BlockHeading> {
        match self.role {
            BlockRole::Heading(title) => Some(title),
            BlockRole::Spanning(span) => Some(span.heading()),
            BlockRole::Body
            | BlockRole::Inline(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_) => None,
        }
    }

    #[must_use]
    pub const fn spanning_heading(&self) -> Option<crate::SpanningHeading> {
        match self.role {
            BlockRole::Spanning(span) => Some(span),
            BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Inline(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_) => None,
        }
    }

    #[must_use]
    pub const fn inline_heading(&self) -> Option<crate::InlineHeading> {
        match self.role {
            BlockRole::Inline(title) => Some(title),
            BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_) => None,
        }
    }

    #[must_use]
    pub const fn endnote(&self) -> Option<&crate::Endnote> {
        match &self.role {
            BlockRole::Endnote(note) => Some(note),
            BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Inline(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_) => None,
        }
    }

    pub(crate) fn margin_note(&self) -> Option<(&Anchor, bool)> {
        self.footnote()
            .map(|anchor| (anchor, false))
            .or_else(|| self.sidenote().map(|anchor| (anchor, true)))
    }

    pub(crate) fn note_anchor(&self) -> Option<&Anchor> {
        self.margin_note()
            .map(|(anchor, _)| anchor)
            .or_else(|| self.parallel_note())
            .or_else(|| self.endnote().map(crate::Endnote::anchor))
    }

    #[must_use]
    pub const fn parallel_note(&self) -> Option<&Anchor> {
        if let BlockRole::Parallel(anchor) = &self.role {
            Some(anchor)
        } else {
            None
        }
    }

    #[must_use]
    pub const fn footnote(&self) -> Option<&Anchor> {
        match &self.role {
            BlockRole::Footnote(anchor) => Some(anchor),
            BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Endnote(_)
            | BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Inline(_) => None,
        }
    }

    #[must_use]
    pub const fn sidenote(&self) -> Option<&Anchor> {
        match &self.role {
            BlockRole::Sidenote(anchor) => Some(anchor),
            BlockRole::Parallel(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_)
            | BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Inline(_) => None,
        }
    }
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }
}
impl<'a> References<'a> {
    fn new(text: &str, blocks: &'a [DocumentBlock]) -> Self {
        let names = blocks
            .iter()
            .filter(|block| matches!(block.role, BlockRole::Body))
            .map(|block| (block.id(), &block.range))
            .collect();
        let boundaries = icu_segmenter::GraphemeClusterSegmenter::new()
            .segment_str(text)
            .collect();
        Self { names, boundaries }
    }
    fn validate_notes(&self, blocks: &[DocumentBlock]) -> Result<(), LayoutError> {
        for block in blocks {
            if let Some(anchor) = block.note_anchor() {
                let target = self.resolve(anchor)?;
                if block.endnote().is_some() && target >= block.range.start {
                    return Err(invalid_anchor());
                }
            }
        }
        Ok(())
    }
    fn resolve(&self, anchor: &Anchor) -> Result<usize, LayoutError> {
        let span = self
            .names
            .get(anchor.block_id())
            .ok_or_else(invalid_anchor)?;
        Self::resolve_in(span, &self.boundaries, anchor.offset()).ok_or_else(invalid_anchor)
    }
    fn resolve_in(span: &Range<usize>, boundaries: &[usize], offset: usize) -> Option<usize> {
        span.start
            .checked_add(offset)
            .filter(|byte| span.contains(byte) && boundaries.binary_search(byte).is_ok())
    }
    fn bind<T>(&self, items: Vec<Anchored<T>>) -> Result<Vec<(Anchored<T>, usize)>, LayoutError> {
        items
            .into_iter()
            .map(|item| self.resolve(&item.anchor).map(|offset| (item, offset)))
            .collect()
    }
}
impl DocumentBuilder {
    pub fn endnote(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        note: crate::Endnote,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Endnote(note),
        })
    }
    pub fn footnote(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Footnote(anchor),
        })
    }
    pub fn sidenote(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Sidenote(anchor),
        })
    }
    pub fn parallel_note(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Parallel(anchor),
        })
    }
    pub(crate) fn block(&mut self, block: DocumentBlock) -> Result<&mut Self, LayoutError> {
        if block.id.is_empty() {
            return Err(LayoutError::invalid_document(
                "document.invalid-block-id",
                Some(block.range),
                "a block needs a nonempty name",
            ));
        }
        if block.range.is_empty() || self.text.get(block.range()).is_none() {
            return Err(invalid_block_range(block.range));
        }
        self.blocks.push(block);
        Ok(self)
    }
    pub fn build(&self) -> Result<Document, LayoutError> {
        self.clone().finish()
    }
    pub(crate) fn finish(mut self) -> Result<Document, LayoutError> {
        validate_blocks(&self.text, &mut self.blocks, &self.images, &self.tables)?;
        let (images, tables) = if self.images.is_empty()
            && self.tables.is_empty()
            && self.blocks.iter().all(|b| b.note_anchor().is_none())
        {
            (Vec::new(), Vec::new())
        } else {
            let refs = References::new(&self.text, &self.blocks);
            refs.validate_notes(&self.blocks)?;
            (refs.bind(self.images)?, refs.bind(self.tables)?)
        };
        self.spans.sort_by_key(|(range, _)| range.start);
        self.paragraph_styles.sort_by_key(|(range, _)| range.start);
        self.constructs.sort_by_key(|construct| {
            let range = construct.range();
            (range.start, range.end)
        });
        self.mandatory_breaks.sort_unstable();
        self.mandatory_breaks.dedup();
        self.discretionary_breaks.sort_unstable();
        self.discretionary_breaks.dedup();
        self.prohibited_breaks.sort_unstable();
        self.prohibited_breaks.dedup();
        if let Some(offset) = self
            .mandatory_breaks
            .iter()
            .chain(self.discretionary_breaks.iter())
            .find(|offset| self.prohibited_breaks.binary_search(offset).is_ok())
        {
            return Err(LayoutError::invalid_document(
                "document.conflicting-break",
                Some(*offset..*offset),
                "an offset cannot be both a requested and a prohibited break",
            ));
        }
        for construct in &self.constructs {
            if let DocumentConstruct::Ruby {
                kind,
                base,
                annotation,
                runs,
                ..
            } = construct
            {
                validate_ruby_runs(
                    &self.text,
                    base,
                    annotation,
                    RubyRunInput { kind: *kind, runs },
                )?;
            }
        }
        Ok(Document {
            labels: self.labels,
            images,
            tables,
            blocks: self.blocks,
            text: self.text,
            spans: self.spans,
            paragraph_styles: self.paragraph_styles,
            constructs: self.constructs,
            mandatory_breaks: self.mandatory_breaks,
            discretionary_breaks: self.discretionary_breaks,
            prohibited_breaks: self.prohibited_breaks,
        })
    }
}
fn validate_blocks(
    text: &str,
    blocks: &mut [DocumentBlock],
    images: &[Anchored<Illustration>],
    tables: &[Anchored<Table>],
) -> Result<(), LayoutError> {
    let mut ids = std::collections::BTreeSet::new();
    for block in blocks.iter() {
        check_name(block.id(), Some(block.range()), &mut ids)?;
    }
    for picture in images {
        check_name(&picture.id, None, &mut ids)?;
    }
    for table in tables {
        check_name(&table.id, None, &mut ids)?;
    }
    blocks.sort_by_key(|block| block.range.start);
    let mut ranges = paragraph_ranges(text);
    for block in blocks {
        if !ranges.any(|range| range == block.range) {
            return Err(invalid_block_range(block.range()));
        }
    }
    Ok(())
}
"#;

const NOTE_ROLE: &str = r"
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endnote {
    anchor: crate::Anchor,
    pub(crate) format: jlreq_core::Endnote,
}
impl Endnote {
    #[must_use]
    pub const fn new(anchor: crate::Anchor) -> Self {
        Self {
            anchor,
            format: jlreq_core::Endnote::new(),
        }
    }
    #[must_use]
    pub const fn anchor(&self) -> &crate::Anchor {
        &self.anchor
    }
    pub fn with_first_line_characters(mut self, count: i32) -> Result<Self, LayoutError> {
        self.format = self.format.with_first_line_characters(count)?;
        Ok(self)
    }
    #[must_use]
    pub const fn with_single_cell_indent(mut self) -> Self {
        self.format = self.format.with_single_cell_indent();
        self
    }
    pub fn with_line_gap(self, gap: f32) -> Result<Self, LayoutError> {
        self.gap(block_extent(non_negative(gap, OptionKind::LineGap)?))
    }
    pub(crate) fn gap(mut self, gap: jlreq_core::BlockExtent) -> Result<Self, LayoutError> {
        self.format = self.format.with_line_gap(gap)?;
        Ok(self)
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFragment {
    page: usize,
    column: i32,
    lines: Range<usize>,
    previous: Option<usize>,
    next: Option<usize>,
    separator: Option<Rect>,
}
";

const SAVED_ROLES: &str = r#"fn write_records(out: &mut String, document: &Document) {
    if let Some(labels) = document.page_labels() {
        write_labels(out, labels);
    }
    for block in document.blocks() {
        out.push_str(RecordKind::Block.name());
        field_range(out, BlockField::Range, &block.range);
        field_quoted(out, BlockField::Id, block.id());
        if let Some(anchor) = block.footnote() {
            field_quoted(out, BlockField::Target, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(anchor) = block.sidenote() {
            field_quoted(out, BlockField::Sidenote, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(anchor) = block.parallel_note() {
            field_quoted(out, BlockField::Parallel, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(note) = block.endnote() {
            write_endnote(out, note);
        }
        if let Some(title) = block.inline_heading() {
            write_inline_heading(out, title);
        }
        if let Some(heading) = block.heading() {
            field_i32(out, BlockField::Span, heading.line_span());
            if let Some(span) = block.spanning_heading() {
                field_i32(out, BlockField::Columns, span.columns());
                if let Some(start) = span.requested_column() {
                    field_i32(out, BlockField::FirstColumn, start);
                }
            }
            field_name(out, BlockField::Start, heading.start().name());
            field_name(
                out,
                BlockField::Even,
                if heading.moves_from_even_page() {
                    "move"
                } else {
                    "keep"
                },
            );
        }
        out.push('\n');
    }
    write_images(out, document);
    write_tables(out, document);
    write_spans(out, document);
    write_paragraphs(out, document);
    write_breaks(out, document);
    for construct in &document.constructs {
        write_construct(out, construct);
    }
}

fn write_endnote(out: &mut String, note: &crate::Endnote) {
    field_quoted(out, BlockField::Endnote, note.anchor().block_id());
    field_usize(out, BlockField::Offset, note.anchor().offset());
    if let Some(count) = note.format.first_line_characters() {
        field_i32(out, BlockField::FirstLine, count);
    }
    if note.format.continuation_indent() == 1_i32 {
        field_i32(out, BlockField::Continuation, 1);
    }
    if let Some(gap) = note.format.requested_line_gap() {
        field_i32(
            out,
            BlockField::LineGap,
            crate::units::raw_block_extent(gap),
        );
    }
}

fn write_inline_heading(out: &mut String, title: crate::InlineHeading) {
    use crate::units::{raw_block_extent, raw_inline_extent};

    field_name(
        out,
        BlockField::Heading,
        if title.is_cut_in() {
            "cut-in"
        } else {
            "run-in"
        },
    );
    if let Some(gap) = title.gap() {
        field_i32(out, BlockField::Gap, raw_inline_extent(gap));
    }
    if let Some((indent, line_gap)) = title.cut_in_spacing() {
        field_i32(out, BlockField::Indent, raw_inline_extent(indent));
        field_i32(out, BlockField::LineGap, raw_block_extent(line_gap));
    }
    if title.uses_compact_foot() {
        field_name(out, BlockField::Compact, "true");
    }
}

fn read_endnote(
    fields: &Fields<'_, BlockField>,
    target: &str,
) -> Result<crate::document::BlockRole, LayoutError> {
    use BlockField as Key;
    if read_heading(fields)?.is_some()
        || [
            Key::Heading,
            Key::Sidenote,
            Key::Parallel,
            Key::Target,
            Key::Gap,
            Key::Indent,
            Key::Compact,
        ]
        .into_iter()
        .any(|key| fields.get(key).is_some())
    {
        return Err(malformed(
            "an endnote cannot also be a heading or another kind of note",
        ));
    }
    let byte = fields
        .get(Key::Offset)
        .ok_or_else(|| malformed("an endnote requires an offset"))?;
    let mut note = crate::Endnote::new(crate::Anchor::new(target, number(byte)?));
    if let Some(n) = fields.get(Key::FirstLine) {
        note = note.with_first_line_characters(number(n)?)?;
    }
    match fields.get(Key::Continuation) {
        None | Some("2") => {},
        Some("1") => note = note.with_single_cell_indent(),
        _ => {
            return Err(malformed(
                "an endnote continuation indent must be one or two cells",
            ));
        },
    }
    if let Some(n) = fields.get(Key::LineGap) {
        note = note.gap(crate::units::block_extent(number(n)?))?;
    }
    Ok(crate::document::BlockRole::Endnote(note))
}

fn read_role(fields: &Fields<'_, BlockField>) -> Result<crate::document::BlockRole, LayoutError> {
    use crate::document::BlockRole;
    if let Some(target) = fields.get(BlockField::Endnote) {
        return read_endnote(fields, target);
    }
    if fields.get(BlockField::FirstLine).is_some() || fields.get(BlockField::Continuation).is_some()
    {
        return Err(malformed(
            "endnote line lengths and indents require a target",
        ));
    }
    match (
        read_heading(fields)?,
        read_inline_heading(fields)?,
        fields.get(BlockField::Target),
        fields.get(BlockField::Sidenote),
        fields.get(BlockField::Parallel),
        fields.get(BlockField::Offset),
    ) {
        (None, None, None, None, None, None) => Ok(BlockRole::Body),
        (Some(title), None, None, None, None, None) => Ok(title),
        (None, Some(title), None, None, None, None) => Ok(BlockRole::Inline(title)),
        (None, None, None, None, Some(target), Some(offset)) => Ok(BlockRole::Parallel(
            crate::Anchor::new(target, number(offset)?),
        )),
        (None, None, None, Some(target), None, Some(offset)) => Ok(BlockRole::Sidenote(
            crate::Anchor::new(target, number(offset)?),
        )),
        (None, None, Some(target), None, None, Some(offset)) => Ok(BlockRole::Footnote(
            crate::Anchor::new(target, number(offset)?),
        )),
        _ => Err(malformed(
            "expected a single heading style or one note target with an offset",
        )),
    }
}

fn read_heading(
    fields: &Fields<'_, BlockField>,
) -> Result<Option<crate::document::BlockRole>, LayoutError> {
    use crate::{HeadingStart, document::BlockRole};
    let columns = fields.get(BlockField::Columns);
    let first = fields.get(BlockField::FirstColumn);
    let start = fields.get(BlockField::Start);
    let even = fields.get(BlockField::Even);
    let Some(span) = fields.get(BlockField::Span) else {
        if start.is_some() || even.is_some() || columns.is_some() || first.is_some() {
            return Err(malformed("a heading requires a line span"));
        }
        return Ok(None);
    };
    let boundary = [
        HeadingStart::Auto,
        HeadingStart::Column,
        HeadingStart::Page,
        HeadingStart::Recto,
        HeadingStart::Verso,
    ]
    .into_iter()
    .find(|value| value.name() == start.unwrap_or("auto"))
    .ok_or_else(unknown_field)?;
    let heading = crate::BlockHeading::new(number(span)?)?.with_start(boundary);
    let heading = match even {
        None | Some("keep") => heading,
        Some("move") => heading.move_from_even_page(),
        _ => return Err(unknown_field()),
    };
    let Some(columns) = columns else {
        if first.is_some() {
            return Err(malformed("a starting column requires a column span"));
        }
        return Ok(Some(BlockRole::Heading(heading)));
    };
    let mut title = crate::SpanningHeading::new(heading, number(columns)?)?;
    if let Some(index) = first {
        title = title.with_first_column(number(index)?)?;
    }
    Ok(Some(BlockRole::Spanning(title)))
}

fn read_inline_heading(
    fields: &Fields<'_, BlockField>,
) -> Result<Option<crate::InlineHeading>, LayoutError> {
    use crate::units::{block_extent, inline_extent};
    let gap = fields.get(BlockField::Gap);
    let indent = fields.get(BlockField::Indent);
    let line_gap = fields.get(BlockField::LineGap);
    let compact = fields.get(BlockField::Compact);
    let mut title = match fields.get(BlockField::Heading) {
        None if [gap, indent, line_gap, compact].iter().all(Option::is_none) => return Ok(None),
        Some("run-in") if COMPACT => crate::InlineHeading::run_in(),
        Some("cut-in") => crate::InlineHeading::cut_in(),
        _ => {
            return Err(malformed(
                "expected a run-in or cut-in heading and matching fields",
            ));
        },
    };
    if let Some(width) = gap {
        title = title.with_gap(inline_extent(number(width)?))?;
    }
    match (indent, line_gap) {
        (None, None) => {},
        (Some(x), Some(y)) => {
            title =
                title.with_cut_in_spacing(inline_extent(number(x)?), block_extent(number(y)?))?;
        },
        _ => return Err(malformed("a cut-in heading needs both indent and line gap")),
    }
    match compact {
        Some("true") => Ok(Some(title.with_compact_foot()?)),
        None | Some("false") => Ok(Some(title)),
        _ => Err(malformed("expected a Boolean for compact-foot")),
    }
}

impl Reader {
    fn read_block(&mut self, rest: &str) -> Result<(), LayoutError> {
        let fields = fields_of::<BlockField>(rest)?;
        let range = fields
            .get(BlockField::Range)
            .ok_or_else(|| malformed("a block needs a source range"))
            .and_then(range_of)?;
        let id = fields
            .get(BlockField::Id)
            .ok_or_else(|| malformed("a block needs a name"))?;
        self.blocks.push(crate::DocumentBlock {
            id: id.to_owned(),
            range,
            role: read_role(&fields)?,
        });
        Ok(())
    }
}"#;

const TITLE_FIELDS: &str = r"def savedEndnote (conflict : Bool) (offset : Option Nat)
    (first : Option Int) (indent : Option Nat) (gap : Option Int) :
    Option (Nat × Option Int × Nat × Option Int) :=
  if conflict then none else
  match offset with
  | none => none
  | some atByte =>
    if 0 < first.getD 1 ∧ first.getD 1 < 2147483648 ∧
        (indent.getD 2 = 1 ∨ indent.getD 2 = 2) ∧
        0 ≤ gap.getD 0 ∧ gap.getD 0 < 2147483648 then
      some (atByte,first,indent.getD 2,gap)
    else none

def savedMargin (endFields : Bool) (block : Option Nat) (title : Option Bool)
    (foot side : Option String) (offset : Option Nat) : Option (Bool × String × Nat) :=
  if endFields then none else
  match block, title, foot, side, offset with
  | none, none, none, some target, some atByte => some (true,target,atByte)
  | none, none, some target, none, some atByte => some (false,target,atByte)
  | _, _, _, _, _ => none

def replayRole : Option Nat → Option String → Option Nat → Option (Option Nat ⊕ String × Nat)
  | none, none, none => some (.inl none)
  | some h, none, none => some (.inl (some h))
  | none, some id, some byte => some (.inr (id, byte))
  | _, _, _ => none

def sharedRole (block : Option Nat) (title : Option Bool) (target : Option String) (offset : Option Nat) :
    Option (Bool ⊕ (Option Nat ⊕ String × Nat)) :=
  match title, block, target, offset with
  | none, b, id, byte => (replayRole b id byte).map Sum.inr
  | some t, none, none, none => some (.inl t)
  | _, _, _, _ => none

def savedTitle (cut : Bool) (gap : Option Nat) (indent lineGap : Option Nat) (compact : Option Bool) :
    Option (Bool × Option Nat × Option (Nat × Nat) × Bool) :=
  match indent, lineGap with
  | none, none =>
    if cut || COMPACT then some (cut,gap,none,compact.getD false) else none
  | some left, some between =>
    if cut then some (true,gap,some (left,between),compact.getD false) else none
  | _, _ => none

def savedSpan (height width first : Option Int) : Option (Int × Int × Option Int) :=
  match height,width with
  | some h,some w =>
    if 0 < h ∧ h < 2147483648 ∧ (columnDecision 0 (some w) first).isSome then
      some (h,w,first)
    else none
  | _,_ => none";

fn envelope(root: &str, model: &Definitions) -> Result<(), Error> {
    for comparison in ["!=", "=="] {
        if model
            .primitives(root, &ENTRY.replace("METADATA", comparison))
            .is_ok()
        {
            return model.check(&ENVELOPE.replace("METADATA", comparison));
        }
    }
    Err(Error::Unsupported("request envelope"))
}

const ENVELOPE: &str = r#"def recordedChecks (reader : SavedReader) : RecordedCheck :=
  (savedParagraph reader, requestGeometry reader)

def recordedProbe : JsonContent :=
  requestSpec (recordedChecks .spec) (fun _ _ _ _ => .inr "accepted")

def recordedStream (chunks : List (List UInt8)) : Transcript :=
  readStream (send (jsonResponse recordedProbe)) chunks

def recordedRun (reader : SavedReader) (next : RequestContent) : List (List UInt8) → Transcript :=
  match reader with
  | .rust => rustWire (recordedChecks .rust,next)
  | .haskell => haskellWire (recordedChecks .haskell,next)
  | .ocaml => ocamlWire (recordedChecks .ocaml,next)
  | .racket => racketWire (recordedChecks .racket,next)
  | .spec => readStream (send (jsonResponse (requestSpec (recordedChecks .spec) next)))

def headerProbe : JsonContent := fun line input =>
  match earliest (envelopeChecks (fun _ _ => true) input) with
  | some code => .inl (lineReason line (headerMessage code))
  | none => .inr "accepted"

def probeStream (chunks : List (List UInt8)) : Transcript :=
  readStream (send (jsonResponse headerProbe)) chunks

def rustWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  rustMessages (rustTree (rustRequest handlers.1 handlers.2))

def haskellWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  haskellMessages (haskellTree (haskellRequest handlers.1 handlers.2))

def ocamlWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  ocamlMessages (ocamlTree (ocamlRequest handlers.1 handlers.2))

def racketWire (handlers : RequestHandlers) : List (List UInt8) → Transcript :=
  racketMessages (racketTree (racketRequest handlers.1 handlers.2))

def rustRecording (checks : RecordedCheck) (h : EnvelopeHeader) (answer : JsonDatum) : Bool :=
  !((h.version == some paragraphProtocol && !checks.1 answer) ||
    (h.version == some documentProtocol && !checks.2 (h.request.getD .null) answer))

def recordedCase (checks : RecordedCheck) (h : EnvelopeHeader) (answer : JsonDatum) : Bool :=
  if h.version == some paragraphProtocol then checks.1 answer
  else checks.2 (h.request.getD .null) answer

def racketRecording (checks : RecordedCheck) (h : EnvelopeHeader) (answer : JsonDatum) : Bool :=
  if h.version == some documentProtocol then checks.2 (h.request.getD .null) answer
  else checks.1 answer

def lineReason (line : Nat) (reason : String) : String :=
  "line " ++ toString line ++ ": " ++ reason

def requestAnswer (issue : JsonDatum → Option Nat) (next : RequestContent) : JsonContent := fun line value =>
  match issue value with
  | some index => .inl ("line " ++ toString line ++ ": " ++ headerMessage index)
  | none =>
    let h := projectHeader (match value with | .object fields => fields | _ => [])
    next line (h.version.getD "") (h.identifier.getD "") (h.request.getD .null)

def requestSpec (checks : RecordedCheck) (next : RequestContent) : JsonContent :=
  requestAnswer (fun value => earliest (envelopeChecks (recordedCase checks) value)) next

def rustRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue rustMismatch incrementalRules (rustRecording checks))

def haskellRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue haskellMismatch countedRules (recordedCase checks))

def ocamlRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue ocamlMismatch countedRules (recordedCase checks))

def racketRequest (checks : RecordedCheck) : RequestContent → JsonContent :=
  requestAnswer (envelopeIssue racketMismatch incrementalRules (racketRecording checks))

def racketMismatch (expected rules : Bool) : Bool :=
  !(expected == rules)

def ocamlMismatch (expected rules : Bool) : Bool :=
  expected != rules

def haskellMismatch (expected rules : Bool) : Bool :=
  !(expected == rules)

def rustMismatch (expected rules : Bool) : Bool :=
  expected METADATA rules

def objectBody : Option JsonDatum → Bool
  | some (.object _) => true
  | _ => false

def inspectHeader (mismatch : Bool → Bool → Bool) (labels : JsonDatum → Bool)
    (recorded : EnvelopeHeader → JsonDatum → Bool) (h : EnvelopeHeader) : Option Nat :=
  let known := h.version == some paragraphProtocol || h.version == some documentProtocol
  let supported := h.revision == some specRevision
  let identified := decide (0 < (h.identifier.getD "").length)
  if !known then some 1
  else if !supported then some 2
  else if !identified then some 3
  else if !h.request.isSome then some 4
  else if !objectBody h.request then some 5
  else if !h.closed then some 6
  else if mismatch h.expected.isSome h.rules.isSome then some 7
  else match h.rules,h.expected with
  | some names,some answer =>
    if !labels names then some 8
    else if !recorded h answer then some 9
    else none
  | _,_ => none

def envelopeIssue (mismatch : Bool → Bool → Bool) (labels : JsonDatum → Bool)
    (recorded : EnvelopeHeader → JsonDatum → Bool) : JsonDatum → Option Nat
  | .object fields => inspectHeader mismatch labels recorded (projectHeader fields)
  | _ => some 0

def headerChecks (recorded : EnvelopeHeader → JsonDatum → Bool) (h : EnvelopeHeader) : List Bool :=
  [true,[some paragraphProtocol,some documentProtocol].contains h.version,
   h.revision == some specRevision, h.identifier.any (fun value => 0 < value.length),
   h.request.isSome, objectBody h.request, h.closed, h.expected.isSome == h.rules.isSome,
   h.rules.all suiteRules, h.expected.all (recorded h)]

def envelopeChecks (recorded : EnvelopeHeader → JsonDatum → Bool) : JsonDatum → List Bool
  | .object fields => headerChecks recorded (projectHeader fields)
  | _ => [false]

def headerMessage : Nat → String
  | 0 => "message must be an object"
  | 1 => "unsupported protocol"
  | 2 => "unsupported specification"
  | 3 => "id must be a non-empty string"
  | 4 => "request is required"
  | 5 => "request must be an object"
  | 6 => "unexpected envelope field"
  | 7 => "expected and rules must occur together"
  | 8 => "invalid suite rules"
  | _ => "invalid expected response""#;

fn framing(tree: &Tree, model: &Definitions) -> Result<(), Error> {
    let reader = required(tree, TRANSPORT)?;
    envelope(required(tree, ROOT)?, model)?;
    tree.primitives(
        required(
            tree,
            "crates/jlreq-conformance/src/sample_engine/protocol.rs",
        )?,
        REQUEST_ERROR,
    )?;
    let (patterns, tests) = pattern_test(reader)?;
    let grammar = READER.replace("PATTERNS", &patterns);
    model.check(&STREAM.replace("TESTS", &tests))?;
    for (rust, lean) in [("<", "<"), ("<=", "≤"), (">", ">"), (">=", "≥")] {
        if tree
            .primitives(reader, &grammar.replace("ORDER", rust))
            .is_ok()
        {
            return model.check(&CAPACITY.replace("ORDER", lean));
        }
    }
    Err(Error::Unsupported("input framing or byte budgets"))
}

fn document_order(tree: &Tree, model: &Definitions) -> Result<(), Error> {
    let source = required(tree, ROOT)?;
    for (scan, order) in [
        ("body.chain(notes)", "body ++ notes"),
        ("notes.chain(body)", "notes ++ body"),
    ] {
        if tree
            .primitives(source, &SCAN.replace("BLOCKS", scan))
            .is_ok()
        {
            return model.check(&FAULT.replace("ORDER", order));
        }
    }
    Err(Error::Unsupported("paragraph validation order"))
}

const SCAN: &str = r"
fn check_paragraphs(input: &validation::DocumentInput<'_>) -> Result<(), RunError> {
    let body = input.blocks.iter().map(|block| &block.paragraph);
    let notes = input.notes.iter().map(|note| &note.paragraph);
    for paragraph in BLOCKS {
        if let Err(Unanswered::Invalid(error)) = parse_request(paragraph) {
            return Err(error.into());
        }
    }
    Ok(())
}
";

const FAULT: &str = r"def builderFault : List (Except Nat (Option Nat)) → Option Nat
  | [] => none
  | .error message :: _ => some message
  | .ok _ :: rest => builderFault rest

def documentFault (body notes : List (Except Nat (Option Nat))) : Option Nat :=
  builderFault (ORDER)";

fn pattern_test(reader: &str) -> Result<(String, String), Error> {
    let parsed = syntax::parse_file(reader).map_err(|error| Error::Syntax(error.to_string()))?;
    if parsed
        .items
        .iter()
        .any(|item| matches!(item, syn::Item::Macro(_) | syn::Item::ExternCrate(_)))
        || parsed
            .items
            .iter()
            .filter(|item| matches!(item, syn::Item::Use(_)))
            .count()
            != 1
    {
        return Err(Error::Unsupported("byte pattern bindings"));
    }
    let mut functions = parsed.items.into_iter().filter_map(|item| {
        let syn::Item::Fn(function) = item else {
            return None;
        };
        (function.sig.ident == "blank_line").then_some(function)
    });
    let (Some(function), None) = (functions.next(), functions.next()) else {
        return Err(Error::Missing("blank_line".to_owned()));
    };
    let [syn::Stmt::Expr(syn::Expr::MethodCall(call), None)] = function.block.stmts.as_slice()
    else {
        return Err(Error::Unsupported("blank line iteration"));
    };
    let Some(syn::Expr::Closure(test)) = call.args.first() else {
        return Err(Error::Unsupported("blank line closure"));
    };
    let syn::Expr::Macro(body) = test.body.as_ref() else {
        return Err(Error::Unsupported("byte pattern test"));
    };
    let bytes = body
        .mac
        .parse_body_with(|input: syn::parse::ParseStream<'_>| {
            input.parse::<syn::Ident>()?;
            input.parse::<syn::Token![,]>()?;
            syn::punctuated::Punctuated::<syn::LitByte, syn::Token![|]>::parse_separated_nonempty(
                input,
            )
        })
        .map_err(|error| Error::Syntax(error.to_string()))?;
    let patterns = bytes
        .iter()
        .map(|byte| byte.token().to_string())
        .collect::<Vec<_>>()
        .join(" | ");
    let tests = bytes
        .iter()
        .map(|byte| format!("b == {}", byte.value()))
        .collect::<Vec<_>>()
        .join(" || ");
    Ok((patterns, tests))
}

const CAPACITY: &str = "def charge : Capacity → Nat → Nat → Capacity
  | .inl failure, _, _ => .inl failure
  | .inr (line, stream), content, extra =>
    if content > line ∧ (¬ content + extra > stream ∨ line ORDER stream) then .inl true
    else if content + extra > stream then .inl false
    else .inr (line - content, stream - (content + extra))";

const REQUEST_ERROR: &str = r"
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequestError(String);

impl From<String> for RequestError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for RequestError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
";

const READER: &str = r#"
use std::{fmt, io::BufRead};

pub(crate) fn decode_line(bytes: &[u8]) -> Result<Option<&str>, std::str::Utf8Error> {
    let line = std::str::from_utf8(bytes)?;
    Ok((!blank_line(bytes)).then_some(line))
}

fn blank_line(line: &[u8]) -> bool {
    line.iter()
        .all(|byte| matches!(byte, PATTERNS))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkLimit {
    Total,
    Message,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LineLimits {
    pub(crate) message_bytes: usize,
    pub(crate) total_bytes: usize,
}

#[derive(Debug)]
pub(crate) struct LineBuffer<'a> {
    pub(crate) line: &'a mut Vec<u8>,
    pub(crate) total: &'a mut usize,
}

#[derive(Debug, Clone, Copy)]
struct ChunkCounts {
    line: usize,
    total: usize,
    content: usize,
    consumed: usize,
}

fn account_chunk(counts: ChunkCounts, limits: LineLimits) -> Result<usize, ChunkLimit> {
    let stream = limits.total_bytes.checked_sub(counts.total);
    let message = limits.message_bytes.checked_sub(counts.line);
    let over_stream = stream.is_none_or(|left| counts.consumed > left);
    let over_message = message.is_none_or(|left| counts.content > left);
    if over_message && (!over_stream || message ORDER stream) {
        return Err(ChunkLimit::Message);
    }
    if over_stream {
        return Err(ChunkLimit::Total);
    }
    counts
        .total
        .checked_add(counts.consumed)
        .ok_or(ChunkLimit::Total)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadError(String);

impl From<String> for ReadError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A line feed counts toward the stream total and stays out of the line buffer.
pub(crate) fn has_line_feed(line: &[u8], before: usize, after: usize) -> bool {
    after
        .checked_sub(before)
        .is_some_and(|read| read > line.len())
}

/// Read one bounded NDJSON line into reusable storage.
///
/// The returned boolean is false only when the reader reaches EOF before producing another line.
/// The byte counters include a consumed newline, as required by the conformance protocol's stream limits.
pub(crate) fn read_limited_line(
    reader: &mut dyn BufRead,
    buffer: LineBuffer<'_>,
    limits: LineLimits,
    stream_name: &str,
) -> Result<bool, ReadError> {
    buffer.line.clear();
    append_limited_line(reader, buffer, limits, stream_name)
}

pub(crate) fn append_limited_line(
    reader: &mut dyn BufRead,
    buffer: LineBuffer<'_>,
    limits: LineLimits,
    stream_name: &str,
) -> Result<bool, ReadError> {
    let LineBuffer { line, total } = buffer;
    loop {
        let available = reader
            .fill_buf()
            .map_err(|error| format!("could not read {stream_name}: {error}"))?;
        let Some(chunk) = available.split_inclusive(|byte| *byte == b'\n').next() else {
            return Ok(!line.is_empty());
        };
        let terminated = chunk.strip_suffix(b"\n");
        let bytes = terminated.unwrap_or(chunk);
        let complete = terminated.is_some();
        let consumed = chunk.len();
        *total = account_chunk(
            ChunkCounts {
                line: line.len(),
                total: *total,
                content: bytes.len(),
                consumed,
            },
            limits,
        )
        .map_err(|limit| match limit {
            ChunkLimit::Total => {
                format!(
                    "{stream_name} exceeds the {} byte total limit",
                    limits.total_bytes
                )
            },
            ChunkLimit::Message => {
                format!(
                    "{stream_name} message exceeds the {} byte line limit",
                    limits.message_bytes
                )
            },
        })?;
        line.extend_from_slice(bytes);
        reader.consume(consumed);
        if complete {
            return Ok(true);
        }
    }
}
"#;

const ENTRY: &str = r#"
mod protocol;
mod strict_json;
mod transport;
mod validation;
#[path = "sample_engine/protocol.rs"]
mod paragraph;
use std::{
    fmt,
    io::{self, BufRead, Write},
    process::ExitCode,
};

use jlreq_core::PagePosition;
use paragraph::{RequestError, Unanswered, layout_json, parse_request, refusal_json};
use serde_json::{Value, json};
use strict_json::parse_json;
use transport::{LineBuffer, LineLimits, ReadError, decode_line, read_limited_line};
use validation::{
    DOCUMENT_PROTOCOL, IdentityError, SPEC, ValidationError, envelope_identity, read_document,
    validate_envelope,
};

const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const MAX_STREAM_BYTES: usize = 256 * 1024 * 1024;
const MAX_MESSAGES: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Eq)]
enum RunError {
    InvalidUtf8 { line: usize },
    Message(String),
    Read(ReadError),
    Request(RequestError),
    Validation(ValidationError),
}

impl From<String> for RunError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&str> for RunError {
    fn from(message: &str) -> Self {
        Self::Message(message.to_owned())
    }
}

impl From<RequestError> for RunError {
    fn from(error: RequestError) -> Self {
        Self::Request(error)
    }
}

impl From<ReadError> for RunError {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

impl From<ValidationError> for RunError {
    fn from(error: ValidationError) -> Self {
        Self::Validation(error)
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf8 { line } => write!(formatter, "line {line}: input is not UTF-8"),
            Self::Message(message) => formatter.write_str(message),
            Self::Read(error) => fmt::Display::fmt(error, formatter),
            Self::Request(error) => fmt::Display::fmt(error, formatter),
            Self::Validation(error) => fmt::Display::fmt(error, formatter),
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("jlreq: {error}");
            ExitCode::from(2)
        },
    }
}

fn run() -> Result<(), RunError> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    run_stream(&mut input, &mut output, MAX_MESSAGES)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvelopeError {
    Object,
    Identity(IdentityError),
    MissingRequest,
    Body,
    ExtraField,
    Metadata,
    Rules,
    Expected,
}

impl EnvelopeError {
    const fn message(self) -> &'static str {
        match self {
            Self::Object => "message must be an object",
            Self::Identity(IdentityError::Protocol) => "unsupported protocol",
            Self::Identity(IdentityError::Specification) => "unsupported specification",
            Self::Identity(IdentityError::Identifier) => "id must be a non-empty string",
            Self::MissingRequest => "request is required",
            Self::Body => "request must be an object",
            Self::ExtraField => "unexpected envelope field",
            Self::Metadata => "expected and rules must occur together",
            Self::Rules => "invalid suite rules",
            Self::Expected => "invalid expected response",
        }
    }
}

fn validate_recorded_document(request: &Value, expected: &Value) -> Result<(), ValidationError> {
    validation::validate_document_response(expected)?;
    let Ok(input) = validation::read_document_grid(request) else {
        return Ok(());
    };
    validation::expected_grid(input.grid, expected)
}

fn request_header(value: &Value) -> Result<(&str, &str, &Value), EnvelopeError> {
    let fields = value.as_object().ok_or(EnvelopeError::Object)?;
    let (protocol, id) = envelope_identity(
        fields.get("protocol").and_then(Value::as_str),
        fields.get("spec").and_then(Value::as_str),
        fields.get("id").and_then(Value::as_str),
    )
    .map_err(EnvelopeError::Identity)?;
    let request = fields.get("request").ok_or(EnvelopeError::MissingRequest)?;
    if !request.is_object() {
        return Err(EnvelopeError::Body);
    }
    if fields.keys().any(|name| {
        !matches!(
            name.as_str(),
            "protocol" | "spec" | "id" | "request" | "expected" | "rules"
        )
    }) {
        return Err(EnvelopeError::ExtraField);
    }
    if fields.contains_key("expected") METADATA fields.contains_key("rules") {
        return Err(EnvelopeError::Metadata);
    }
    if let (Some(rules), Some(expected)) = (fields.get("rules"), fields.get("expected")) {
        if validation::validate_rules(rules).is_err() {
            return Err(EnvelopeError::Rules);
        }
        if (protocol == validation::PROTOCOL && validation::validate_response(expected).is_err())
            || (protocol == DOCUMENT_PROTOCOL
                && validate_recorded_document(request, expected).is_err())
        {
            return Err(EnvelopeError::Expected);
        }
    }
    Ok((protocol, id, request))
}

fn compose_block(request: &Value) -> Result<jlreq_core::Layout, Unanswered> {
    let (paragraph, style) = parse_request(request)?;
    jlreq_core::compose(&paragraph, &style).map_err(|error| {
        if let Some((jlreq_core::CompositionResource::SearchTransitions, _, _)) =
            error.resource_limit()
        {
            Unanswered::Refused {
                code: error.code(),
                range: 0..paragraph.text().source().len(),
            }
        } else {
            format!("{}: {}", error.code(), error).into()
        }
    })
}

fn paragraph_response(request: &Value) -> Result<Value, RunError> {
    match compose_block(request) {
        Ok(layout) => Ok(layout_json(&layout)),
        Err(Unanswered::Refused { code, range }) => Ok(refusal_json(code, &range)),
        Err(Unanswered::Invalid(error)) => Err(error.into()),
    }
}

fn write_quoted(output: &mut dyn Write, text: &str) -> io::Result<()> {
    output.write_all(b"\"")?;
    for byte in text.bytes() {
        match byte {
            b'"' => output.write_all(b"\\\"")?,
            b'\\' => output.write_all(b"\\\\")?,
            0x08 => output.write_all(b"\\b")?,
            b'\t' => output.write_all(b"\\t")?,
            b'\n' => output.write_all(b"\\n")?,
            0x0c => output.write_all(b"\\f")?,
            b'\r' => output.write_all(b"\\r")?,
            0..=0x1f => {
                let digit = |n: u8| {
                    n.checked_add(if n < 10 { b'0' } else { b'a' - 10 })
                        .ok_or(io::ErrorKind::InvalidData)
                };
                output.write_all(&[
                    b'\\',
                    b'u',
                    b'0',
                    b'0',
                    digit(byte / 16)?,
                    digit(byte % 16)?,
                ])?;
            },
            _ => output.write_all(&[byte])?,
        }
    }
    output.write_all(b"\"")
}

fn write_json(output: &mut dyn Write, value: &Value) -> io::Result<()> {
    match value {
        Value::Null => output.write_all(b"null"),
        Value::Bool(true) => output.write_all(b"true"),
        Value::Bool(false) => output.write_all(b"false"),
        Value::Number(number) => {
            let integer = number.as_i64().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "expected a protocol integer")
            })?;
            write!(output, "{integer}")
        },
        Value::String(text) => write_quoted(output, text),
        Value::Array(items) => {
            output.write_all(b"[")?;
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.write_all(b",")?;
                }
                write_json(output, item)?;
            }
            output.write_all(b"]")
        },
        Value::Object(fields) => {
            let mut entries: Vec<_> = fields.iter().collect();
            entries.sort_unstable_by(|(left, _), (right, _)| left.as_bytes().cmp(right.as_bytes()));
            output.write_all(b"{")?;
            for (index, (key, item)) in entries.into_iter().enumerate() {
                if index > 0 {
                    output.write_all(b",")?;
                }
                write_quoted(output, key)?;
                output.write_all(b":")?;
                write_json(output, item)?;
            }
            output.write_all(b"}")
        },
    }
}

fn run_stream(
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    max_messages: usize,
) -> Result<(), RunError> {
    let mut total_bytes = 0_usize;
    let mut line = Vec::new();
    let mut line_number = 0_usize;
    let mut message_count = 0_usize;
    let mut previous_total = 0_usize;
    let mut read_next = true;
    while read_next
        && read_limited_line(
            input,
            LineBuffer {
                line: &mut line,
                total: &mut total_bytes,
            },
            LineLimits {
                message_bytes: MAX_MESSAGE_BYTES,
                total_bytes: MAX_STREAM_BYTES,
            },
            "input",
        )?
    {
        if total_bytes == previous_total {
            return Err("input reader made no progress".into());
        }
        read_next = transport::has_line_feed(&line, previous_total, total_bytes);
        previous_total = total_bytes;
        line_number = line_number
            .checked_add(1)
            .ok_or("input line count overflow")?;
        let line = match decode_line(&line) {
            Ok(Some(message)) => message,
            Ok(None) => continue,
            Err(_) => return Err(RunError::InvalidUtf8 { line: line_number }),
        };
        message_count = message_count
            .checked_add(1)
            .filter(|count| *count <= max_messages)
            .ok_or_else(|| format!("input exceeds the {max_messages} message limit"))?;
        let envelope: Value = parse_json(line).map_err(|error| {
            if error == strict_json::JsonFault::Syntax {
                format!("line {line_number}: invalid JSON")
            } else {
                format!("line {line_number}: {error}")
            }
        })?;
        let (protocol, id, request) = request_header(&envelope)
            .map_err(|reason| format!("line {line_number}: {}", reason.message()))?;
        validate_envelope(&envelope, false).map_err(|error| match error.wire {
            Some(reason) => RunError::Message(format!("line {line_number}: {reason}")),
            None => RunError::Validation(error),
        })?;
        let response = if protocol == DOCUMENT_PROTOCOL {
            document_response(request)?
        } else {
            paragraph_response(request)?
        };
        write_json(
            output,
            &json!({
                "protocol": protocol,
                "spec": SPEC,
                "id": id,
                "response": response,
            }),
        )
        .map_err(|error| format!("could not encode response {id:?}: {error}"))?;
        output
            .write_all(b"\n")
            .and_then(|()| output.flush())
            .map_err(|error| format!("could not write response {id:?}: {error}"))?;
    }
    Ok(())
}
"#;

const STREAM: &str = r#"def blank (bytes : List UInt8) : Bool :=
  bytes.all fun b => TESTS

def decode (bytes : ByteArray) : Option (List Char) :=
  bytes.utf8Decode?.map Array.toList

structure Reader where
  stream : Nat
  messages : Nat
  number : Nat
  bytes : List UInt8
  replies : List (List UInt8)
  error : Option (List UInt8)

def diagnostic (message : String) : List UInt8 :=
  ("jlreq: " ++ message ++ "\n").toUTF8.data.toList

def stop (s : Reader) (message : String) : Reader :=
  { s with error := some (diagnostic message) }

def dispatch (answer : Handler) (s : Reader) : Reader :=
  let raw := s.bytes.reverse
  let next := { s with bytes := [], number := s.number + 1 }
  match decode ⟨raw.toArray⟩ with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if blank raw then next
    else if s.messages = 0 then stop s "input exceeds the 200000 message limit"
    else match answer s.number chars with
      | .inl failure => { s with error := some failure }
      | .inr line => { next with messages := s.messages - 1, replies := line :: s.replies }

def byteStep (answer : Handler) (s : Reader) (byte : UInt8) : Reader :=
  if s.error.isSome then s
  else if s.stream = 0 then stop s "input exceeds the 268435456 byte total limit"
  else
    let charged := { s with stream := s.stream - 1 }
    if byte = 10 then dispatch answer charged
    else if s.bytes.length = 1048576 then stop s "input message exceeds the 1048576 byte line limit"
    else { charged with bytes := byte :: s.bytes }

def feed (answer : Handler) (s : Reader) (input : List UInt8) : Reader :=
  input.foldl (byteStep answer) s

def close (answer : Handler) (s : Reader) : List (List UInt8) × List UInt8 × Nat :=
  let last := if s.error.isSome || s.bytes.isEmpty then s else dispatch answer s
  match last.error with
  | none => (last.replies.reverse, [], 0)
  | some failure => (last.replies.reverse, failure, 2)

def readStream (answer : Handler) (chunks : List (List UInt8)) :
    List (List UInt8) × List UInt8 × Nat :=
  close answer (chunks.foldl (feed answer) ⟨268435456, 200000, 1, [], [], none⟩)

def remaining (s : Reader) : Reader :=
  { s with stream := 268435456 - s.stream }

def countedStep (program : ByteLoop) (answer : Handler) (s : Reader) (byte : UInt8) : Reader :=
  if s.error.isSome then s
  else if s.stream = program.total then stop s "input exceeds the 268435456 byte total limit"
  else if byte = program.delimiter then dispatch answer { s with stream := s.stream + 1 }
  else if s.bytes.length = program.limit then stop s "input message exceeds the 1048576 byte line limit"
  else { s with stream := s.stream + 1, bytes := byte :: s.bytes }

def countedInput (program : ByteLoop) (answer : Handler) (chunks : List (List UInt8)) : Reader :=
  chunks.foldl (fun s part => part.foldl (countedStep program answer) s) ⟨0, 200000, 1, [], [], none⟩

def ocamlLoop : ByteLoop :=
  ⟨268435456, 10, 1048576⟩

def racketLoop : ByteLoop :=
  ⟨268435456, 10, 1048576⟩

def haskellLoop : ChunkLoop :=
  ⟨16384, 10, 1048576, 268435456, false⟩

def haskellCharge (program : ChunkLoop) (total size added : Nat) (delimiter : Bool) : Capacity :=
  let count := size + added
  let used := total + count + (if delimiter then 1 else 0)
  if count > program.limit ∧ (if program.ties then total + program.limit ≤ program.total
      else total + program.limit < program.total) then .inl true
  else if used > program.total then .inl false
  else .inr (program.limit - count, program.total - used)

def rawPart (part : Part) : List UInt8 := part.1 ++ if part.2 then [10] else []

def recordParts : List UInt8 → List Part
  | [] => []
  | b :: rest =>
    if b = 10 then ([], true) :: recordParts rest else
    match recordParts rest with
    | [] => [([b], false)]
    | (bytes, last) :: tail => (b :: bytes, last) :: tail

def gather (pieces : List (List UInt8)) : List UInt8 := pieces.reverse.flatten

def rustCharge (s : Reader) (n : Nat) (lf : Bool) : Capacity :=
  charge (.inr (1048576 - s.bytes.length, s.stream)) n (if lf then 1 else 0)

def overflow (s : Reader) (line : Bool) : Transcript :=
  (s.replies.reverse, diagnostic (if line then "input message exceeds the 1048576 byte line limit"
    else "input exceeds the 268435456 byte total limit"), 2)

def afterPart (answer : Handler) (s : Reader) (bytes : List UInt8) (lf : Bool) (stream : Nat) : Reader :=
  let next := { s with stream, bytes := bytes.reverse }
  if lf then dispatch answer next else next

def Buffer.payload : Buffer → List UInt8
  | .vector bytes => bytes
  | .pieces parts => gather parts

def Buffer.next (buffer : Buffer) (bytes : List UInt8) (lf : Bool) : Buffer :=
  match buffer with
  | .vector old => .vector (if lf then [] else old ++ bytes)
  | .pieces parts => .pieces (if lf then [] else bytes :: parts)

def Buffer.finish (buffer : Buffer) (bytes : List UInt8) : List UInt8 :=
  (buffer.next bytes false).payload

def Buffer.check (buffer : Buffer) (s : Reader) (n : Nat) (lf : Bool) : Capacity :=
  match buffer with
  | .vector _ => rustCharge s n lf
  | .pieces _ =>
    haskellCharge haskellLoop (268435456 - (s.stream + s.bytes.length)) s.bytes.length n lf

def readParts (answer : Handler) (s : Reader) (buffer : Buffer) : List Part → Transcript
  | [] => close answer { s with bytes := buffer.payload.reverse }
  | (bytes,lf) :: tail =>
    if s.error.isSome then close answer s else
    match buffer.check s bytes.length lf with
    | .inl err => overflow s err
    | .inr (_, budget) =>
      let next := afterPart answer s (buffer.finish bytes) lf budget
      readParts answer next (buffer.next bytes lf) tail

def rustInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  readParts answer ⟨268435456,200000,1,[],[],none⟩ (.vector []) (chunks.flatMap recordParts)

def haskellInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  readParts answer ⟨268435456,200000,1,[],[],none⟩ (.pieces []) (chunks.flatMap recordParts)

def ocamlInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  close answer (remaining (countedInput ocamlLoop answer chunks))

def racketInput (answer : Handler) (chunks : List (List UInt8)) : Transcript :=
  close answer (remaining (countedInput racketLoop answer chunks))

def send (answer : Content) : Handler := fun number input =>
  match answer number input with
  | .inl message => .inl (diagnostic message)
  | .inr response => .inr (response.toUTF8.data.toList ++ [10])

def haskellDelivery : Delivery :=
  ⟨1, Char.ofNat 10⟩

def writeReply (code : Delivery) (answer : Content) (s : Reader) (chars : List Char) : Reader :=
  match answer s.number chars with
  | .inl message => stop s message
  | .inr response =>
    let bytes := (response ++ String.singleton code.last).toUTF8.data.toList
    { s with
      number := s.number + 1
      bytes := []
      messages := s.messages - code.charge
      replies := bytes :: s.replies }

def haskellRecord (answer : Content) (s : Reader) : Reader :=
  match decode s.bytes.reverse.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some text =>
    if haskellBlank text then { s with number := s.number + 1, bytes := [] }
    else if s.messages = 0 then stop s "input exceeds the 200000 message limit"
    else writeReply haskellDelivery answer s text

def endWith (respond : Reader → Reader) (s : Reader) : Transcript :=
  let last := if s.error.isSome || s.bytes.isEmpty then s else respond s
  match last.error with
  | none => (last.replies.reverse, [], 0)
  | some failure => (last.replies.reverse, failure, 2)

def deliverParts (respond : Reader → Reader) (s : Reader) (buffer : Buffer) : List Part → Transcript
  | [] => endWith respond { s with bytes := buffer.payload.reverse }
  | (bytes,lf) :: rest =>
    if s.error.isSome then endWith respond s else
    match buffer.check s bytes.length lf with
    | .inl err => overflow s err
    | .inr (_, budget) =>
      let charged := { s with bytes := (buffer.finish bytes).reverse, stream := budget }
      deliverParts respond (if lf then respond charged else charged) (buffer.next bytes lf) rest

def haskellMessages (answer : Content) (chunks : List (List UInt8)) : Transcript :=
  deliverParts (haskellRecord answer) ⟨268435456,200000,1,[],[],none⟩ (.pieces []) (chunks.flatMap recordParts)

def printReply (answer : Content) (s : Reader) (chars : List Char) : Reader :=
  match answer s.number chars with
  | .inl reason => stop s reason
  | .inr json =>
    { s with
      messages := s.messages - 1
      number := s.number + 1
      bytes := []
      replies := (json.toUTF8.data.toList ++ [10]) :: s.replies }

def ocamlRecord (answer : Content) (s : Reader) : Reader :=
  let line := s.bytes.reverse
  match decode line.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if ocamlBlank line then { s with bytes := [], number := s.number + 1 }
    else if s.messages = 0 then stop s "input exceeds the 200000 message limit"
    else printReply answer s chars

def readByte (program : ByteLoop) (respond : Reader → Reader) (s : Reader) (byte : UInt8) : Reader :=
  if s.error.isSome then s
  else if s.stream = program.total then stop s "input exceeds the 268435456 byte total limit"
  else if byte = program.delimiter then respond { s with stream := s.stream + 1 }
  else if s.bytes.length = program.limit then stop s "input message exceeds the 1048576 byte line limit"
  else { s with stream := s.stream + 1, bytes := byte :: s.bytes }

def byteMessages (program : ByteLoop) (respond : Reader → Reader)
    (chunks : List (List UInt8)) : Transcript :=
  let state := chunks.foldl (fun s part => part.foldl (readByte program respond) s)
    ⟨0, 200000, 1, [], [], none⟩
  endWith respond (remaining state)

def ocamlMessages (answer : Content) : List (List UInt8) → Transcript :=
  byteMessages ocamlLoop (ocamlRecord answer)

def racketRecord (answer : Content) (s : Reader) : Reader :=
  match decode s.bytes.reverse.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if racketBlank chars then { s with bytes := [], number := s.number + 1 }
    else if 200000 - s.messages = 200000 then stop s "input exceeds the 200000 message limit"
    else printReply answer s chars

def racketMessages (answer : Content) : List (List UInt8) → Transcript :=
  byteMessages racketLoop (racketRecord answer)

def rustRecord (answer : Content) (s : Reader) : Reader :=
  let line := s.bytes.reverse
  match decode line.toByteArray with
  | none => stop s ("line " ++ toString s.number ++ ": input is not UTF-8")
  | some chars =>
    if blank line then { s with bytes := [], number := s.number + 1 }
    else if 200000 - s.messages + 1 ≤ 200000 then printReply answer s chars
    else stop s "input exceeds the 200000 message limit"

def rustMessages (answer : Content) (chunks : List (List UInt8)) : Transcript :=
  deliverParts (rustRecord answer) ⟨268435456,200000,1,[],[],none⟩ (.vector []) (chunks.flatMap recordParts)

def racketAlphabet : Alphabet :=
  ⟨57, 70, 102⟩

def racketDigit (c : Nat) : Option Nat :=
  if 48 ≤ c ∧ c ≤ racketAlphabet.decimal then some (c - 48)
  else if 65 ≤ c ∧ c ≤ racketAlphabet.upper then some (10 + (c - 65))
  else if 97 ≤ c ∧ c ≤ racketAlphabet.lower then some (10 + (c - 97))
  else none

def scanDigits : Nat → List Nat → Option Nat
  | acc, [] => some acc
  | acc, c :: rest => do
    let digit ← racketDigit c
    scanDigits (acc * 16 + digit) rest

def readHex4 (input : List Nat) : Option Nat :=
  if input.length < 4 then none else scanDigits 0 (input.take 4)

def haskellBlank (chars : List Char) : Bool :=
  chars.all [Char.ofNat 32, Char.ofNat 9, Char.ofNat 13].contains

def ocamlBlank (bytes : List UInt8) : Bool :=
  bytes.all [32, 9, 10, 13].contains

def skipChars (alphabet : List Char) : List Char → Nat → Nat
  | [], index => index
  | c :: cs, index =>
    if alphabet.contains c then skipChars alphabet cs (index + 1) else index

def racketBlank (chars : List Char) : Bool :=
  decide (skipChars [Char.ofNat 32, Char.ofNat 9, Char.ofNat 10, Char.ofNat 13] chars 0 = chars.length)"#;

fn request_fields(tree: &Tree, model: &Definitions) -> Result<(), Error> {
    let production = required(tree, "crates/jlreq-conformance/src/validation.rs")?;
    let runner = "crates/jlreq-conformance/src/main.rs";
    tree.module_link(runner, "validation")?;
    tree.module_link(runner, "protocol")?;
    recorded_fields(model, production)?;
    measured_fields(model, production)?;
    page_fields(model, production)?;
    document_fields(model, production)?;
    note_fields(model, production)?;
    paragraph_options(tree, production)?;
    setting_fields(model, production)?;
    script_placement(tree, model)?;
    let revision = specification(tree)?;
    model.primitives(production, &IDENTITY.replace("SPEC_REVISION", &revision))?;
    model.check(&HEADER.replace("SPEC_REVISION", &revision))
}

fn specification(tree: &Tree) -> Result<String, Error> {
    let core = required(tree, "crates/jlreq-core/src/lib.rs")?;
    let parsed = syntax::parse_file(core).map_err(|error| Error::Syntax(error.to_string()))?;
    let mut items = parsed.items.into_iter().filter_map(|item| {
        let syn::Item::Const(item) = item else {
            return None;
        };
        (item.ident == "SPECIFICATION").then_some(item)
    });
    let (Some(mut spec), None) = (items.next(), items.next()) else {
        return Err(Error::Missing("SPECIFICATION".to_owned()));
    };
    spec.attrs.retain(|attr| !attr.path().is_ident("doc"));
    let syn::Expr::Lit(literal) = spec.expr.as_ref() else {
        return Err(Error::Unsupported("specification identifier"));
    };
    let syn::Lit::Str(revision) = &literal.lit else {
        return Err(Error::Unsupported("specification string"));
    };
    if !spec.attrs.is_empty()
        || !revision
            .value()
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-'))
    {
        return Err(Error::Unsupported("conditional specification identifier"));
    }
    Ok(revision.value())
}

fn page_input(stmt: &syn::Stmt) -> Result<&syn::Expr, Error> {
    if let syn::Stmt::Local(local) = stmt
        && let Some(init) = &local.init
    {
        return Ok(&init.expr);
    }
    Err(Error::Unsupported("page metric reader"))
}

fn page_counts(stmt: &syn::Stmt) -> Result<[&syn::Expr; 3], Error> {
    let unsupported = Error::Unsupported("named counts of a page");
    let syn::Expr::Struct(counts) = page_input(stmt)? else {
        return Err(unsupported);
    };
    let mut values = counts.fields.iter().map(|field| &field.expr);
    match [values.next(), values.next(), values.next(), values.next()] {
        [Some(characters), Some(lines), Some(columns), None] => Ok([characters, lines, columns]),
        _ => Err(unsupported),
    }
}

fn page_metric(input: &syn::Expr) -> Result<(&'static str, &'static str), Error> {
    let unsupported = Error::Unsupported("page metric reader");
    let syn::Expr::Try(read) = input else {
        return Err(unsupported);
    };
    let syn::Expr::Call(call) = read.expr.as_ref() else {
        return Err(unsupported);
    };
    let syn::Expr::Path(function) = call.func.as_ref() else {
        return Err(unsupported);
    };
    if function.path.is_ident("count") {
        return Ok(("count", "true"));
    }
    if function.path.is_ident("gap") {
        return Ok(("gap", "false"));
    }
    Err(unsupported)
}

const FRAME: &str = r#"def documentKeys : SavedCheck
  | .object fields =>
    fields.all fun entry =>
      ["writing_mode","page","line_extent","blocks","notes","illustrations","tables"].contains (String.ofList entry.1)
  | _ => false

def rustFrameConflict (page extent : Bool) : Bool := page PRESENCE extent

def frameConflict (reader : SavedReader) (page extent : Bool) : Bool :=
  match reader with
  | .rust => rustFrameConflict page extent
  | .racket => page == extent
  | .haskell | .ocaml =>
    match page,extent with
    | true,false | false,true => false
    | _,_ => true
  | .spec => !(page ^^ extent)

def documentMeasure (reader : SavedReader) (request : JsonDatum) (grid : RequestedGrid) : Except String Nat :=
  match grid with
  | .page size _ => .ok size.2.2
  | _ =>
    let width := noteField "line_extent" request
    if savedMeasure reader .dimension width then .ok (noteNumber "line_extent" request)
    else .error "invalid line_extent"

def frameMessage : String := "expected a page grid or a line extent"

def readFrame (reader : SavedReader) (request : JsonDatum) : Except String DocumentFrame := do
  if !documentKeys request then return ← .error "unexpected document field"
  let vertical ← pageDirection reader request
  if frameConflict reader (savedPresent "page" request) (savedPresent "line_extent" request) then
    return ← .error frameMessage
  let grid ← readGrid reader request
  let measure ← documentMeasure reader request grid
  let .array blocks := noteField "blocks" request | .error "invalid blocks"
  return ⟨vertical,grid,measure,blocks⟩

def ambiguousMeasure (request : JsonDatum) : Prop :=
  savedPresent "page" request = savedPresent "line_extent" request

def frameAnswer (reader : SavedReader) (next : FrameContent) : RequestContent := fun line version id request =>
  if version == documentProtocol then
    match readFrame reader request with
    | .error reason => .inl (lineReason line reason)
    | .ok frame => next line id (.document request frame)
  else next line id (.paragraph request)

def frameRun (reader : SavedReader) (next : FrameContent) : List (List UInt8) → Transcript :=
  recordedRun reader (frameAnswer reader next)

def frameMarker : FrameContent := fun _ id _ => .inr id

def sixTranscripts (rust hs ml rk : Transcript) : Prop :=
  rust = hs ∧ rust = ml ∧ rust = rk ∧ hs = ml ∧ hs = rk ∧ ml = rk"#;

fn document_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    let parsed =
        syntax::parse_file(production).map_err(|error| Error::Syntax(error.to_string()))?;
    let mut functions = parsed.items.into_iter().filter_map(|item| {
        let syn::Item::Fn(function) = item else {
            return None;
        };
        (function.sig.ident == "page_grid").then_some(function)
    });
    let (Some(reader), None) = (functions.next(), functions.next()) else {
        return Err(Error::Missing("page_grid".to_owned()));
    };
    let [_, _, _, _, em, counts, line_gap, column_gap, _] = reader.block.stmts.as_slice() else {
        return Err(Error::Unsupported("six page dimensions"));
    };
    let em = page_input(em)?;
    let [characters, lines, columns] = page_counts(counts)?;
    let [line_gap, column_gap] = [page_input(line_gap)?, page_input(column_gap)?];
    let mut grammar = DOCUMENT.to_owned();
    let mut projected = METRICS.to_owned();
    for input in [em, characters, lines, columns, line_gap, column_gap] {
        let (call, positive) = page_metric(input)?;
        grammar = grammar.replacen("READ_METRIC", call, 1);
        projected = projected.replacen("POSITIVE_METRIC", positive, 1);
    }
    for comparison in ["==", "!="] {
        if model
            .primitives(production, &grammar.replace("PRESENCE", comparison))
            .is_ok()
        {
            model.check(&FRAME.replace("PRESENCE", comparison))?;
            return model.check(&projected);
        }
    }
    Err(Error::Unsupported("document measure and block inputs"))
}

const TARGETS: &str = r#"def duplicateName : String := "duplicate block identifier"

def referenceError (ids : List String) (body refs : List (String × Nat)) : Option String :=
  if ids.Nodup then
    if refs.all (fun mark => body.contains mark) then none
    else some "a footnote must reference the start of a body cluster"
  else some duplicateName

def figureTarget : String := "an illustration must reference the start of a body cluster"

def tableTarget : String := "a table must reference the start of a body cluster"

def objectTargets (ids : List String) (body figures tables notes : List (String × Nat)) : Option String :=
  if ids.Nodup then
    if !(figures.all fun mark => body.contains mark) then some figureTarget
    else if !(tables.all fun mark => body.contains mark) then some tableTarget
    else referenceError ids body notes
  else some duplicateName

def startsOf (key : String) (spans : List (Nat × Nat)) : List (String × Nat) :=
  spans.map fun span => (key,span.1)

def bodyMarks (blocks : List (String × Bool × List (Nat × Nat))) : List (String × Nat) :=
  blocks.flatMap fun block => if block.2.1 then [] else startsOf block.1 block.2.2

def markBlock (entry : (String × Bool × List (Nat × Nat)) × Option (String × Nat)) :
    List (String × Nat) :=
  if entry.2.isSome then [] else bodyMarks [entry.1]

def endnoteTargets (seen : List (String × Nat)) :
    List ((String × Bool × List (Nat × Nat)) × Option (String × Nat)) → Bool
  | [] => true
  | item :: tail =>
    (item.2.all fun hit => decide (hit ∈ seen)) && endnoteTargets (seen ++ markBlock item) tail

def noteLabel (side : Bool) : String := if side then "sidenote" else "footnote"

def noteKind (page : Option Bool) (kind : String) : String ⊕ Bool :=
  let side := kind == "sidenote"
  if page != some side then
    .inl (if side then "a sidenote requires a vertical page" else "a footnote requires a horizontal page")
  else if side || kind == "footnote" then .inr side else .inl "invalid footnote"

def sideSeparator (limit left depth rule width : Nat) : Bool :=
  if limit < left + depth then false
  else decide (left + depth ≤ rule ∧ rule + width ≤ limit)

def columnDecision (columns : Int) (span first : Option Int) : Option Bool :=
  match span with
  | none => if first.isSome then none else some true
  | some width =>
    let offset := first.getD 0
    if 2 ≤ width ∧ width < 2147483648 ∧ 0 ≤ offset ∧ offset < 2147483648 then
      some (decide (offset ≤ columns - width))
    else none"#;

const BLOCK_INPUT: &str = r#"def closedInput (keys : List String) : SavedCheck
  | .object fields => fields.all fun field => keys.contains (String.ofList field.1)
  | _ => false

def optionalUnit (reader : SavedReader) (kind : SavedMeasure) (value : JsonDatum) (key : String) :
    Option (Option Nat) :=
  match noteMember key value with
  | none => some none
  | some item =>
    if savedMeasure reader kind item then some (some (noteNumber key value)) else none

def inputChoice (value : JsonDatum) (key fallback : String) (choices : List String) : Option String := do
  let some item := noteMember key value | return fallback
  let chosen ← ruleString item
  guard (choices.contains chosen)
  return chosen

def rustEndnoteIndent : Nat := INDENT

def validEndnoteIndent (reader : SavedReader) (indent : Nat) : Bool :=
  match reader with
  | .rust => indent == 1 || indent == rustEndnoteIndent
  | .haskell => decide (0 < indent ∧ indent ≤ 2)
  | .ocaml => !(indent != 1 && indent != 2)
  | .racket => decide (0 < indent) && !decide (2 < indent)
  | .spec => decide (indent = 1 ∨ indent = 2)

def validBlockSpan (reader : SavedReader) (columns first : Option Nat) : Bool :=
  match reader with
  | .rust | .ocaml =>
    if columns.isNone && first.isNone then true else decide (2 ≤ columns.getD 0)
  | .haskell => (columns.map (fun n => decide (n ≥ 2))).getD first.isNone
  | .racket => !(columns.any (fun n => decide (n < 2)) || (first.isSome && columns.isNone))
  | .spec => match columns with
    | some count => decide (2 ≤ count)
    | none => first.isNone

def inputEndnote (reader : SavedReader) (value : JsonDatum) : Option RequestedRole := do
  guard (closedInput ["kind","id","text","anchor","first_line_characters","continuation_indent","line_gap"] value)
  let anchor := noteField "anchor" value
  guard (savedMark reader anchor)
  let target ← ruleString (noteField "block_id" anchor)
  let cells ← optionalUnit reader .dimension value "first_line_characters"
  let indent := (← optionalUnit reader .dimension value "continuation_indent").getD 2
  guard (validEndnoteIndent reader indent)
  let gap ← optionalUnit reader .extent value "line_gap"
  return .endnote target (noteNumber "offset" anchor) cells indent gap

def inputSpacing (reader : SavedReader) (value : JsonDatum) : Option (Option (Nat × Nat)) := do
  let some spacing := noteMember "spacing" value | return none
  guard (closedInput ["indent","line_gap"] spacing)
  guard (savedMeasure reader .extent (noteField "indent" spacing))
  guard (savedMeasure reader .extent (noteField "line_gap" spacing))
  return some (noteNumber "indent" spacing,noteNumber "line_gap" spacing)

def inputShared (reader : SavedReader) (cut : Bool) (value : JsonDatum) : Option RequestedRole := do
  let extra := if cut then ["spacing","compact_foot"] else []
  guard (closedInput (["kind","id","text","gap"] ++ extra) value)
  let gap ← optionalUnit reader .extent value "gap"
  let spacing ← inputSpacing reader value
  let compact ← match noteMember "compact_foot" value with
    | none => some false
    | some (.truth flag) => some flag
    | _ => none
  return .shared cut gap spacing compact

def inputHeading (reader : SavedReader) (value : JsonDatum) : Option RequestedRole := do
  guard (closedInput ["kind","id","text","line_span","column_span","first_column","even_page_end","break_before"] value)
  guard (savedMeasure reader .dimension (noteField "line_span" value))
  let even ← inputChoice value "even_page_end" "keep" ["keep","move"]
  let boundary ← inputChoice value "break_before" "auto" ["auto","column","page","recto","verso"]
  let columns ← optionalUnit reader .dimension value "column_span"
  let first ← optionalUnit reader .extent value "first_column"
  if !validBlockSpan reader columns first then return ← none
  return .heading (noteNumber "line_span" value) (even == "move") boundary columns first

def inputRole (reader : SavedReader) (value : JsonDatum) : Option RequestedRole :=
  match ruleString (noteField "kind" value) with
  | some "paragraph" => if closedInput ["kind","id","text"] value then some .body else none
  | some "run-in-heading" => inputShared reader false value
  | some "cut-in-heading" => inputShared reader true value
  | some "heading" => inputHeading reader value
  | some "endnote" => inputEndnote reader value
  | _ => none

def freshGeometry (reader : SavedReader) (fields : List (List Char × JsonDatum)) : Bool :=
  match reader with
  | .haskell => fields.all fun item => item.1 != "line_extent".toList && item.1 != "writing_mode".toList
  | .rust | .ocaml | .racket =>
    !((memberValue "line_extent" fields).isSome || (memberValue "writing_mode" fields).isSome)
  | .spec => (memberValue "line_extent" fields).isNone && (memberValue "writing_mode" fields).isNone

def inheritedText (frame : DocumentFrame) (fields : List (List Char × JsonDatum)) : JsonDatum :=
  let mode := if frame.vertical then "vertical-rl" else "horizontal-tb"
  .object (("writing_mode".toList,.text mode.toList) :: ("line_extent".toList,.number frame.measure) :: fields)

def reverseDimensions (frame : DocumentFrame) (fields : List (List Char × JsonDatum)) : JsonDatum :=
  let mode := if frame.vertical then "vertical-rl" else "horizontal-tb"
  .object (("line_extent".toList,.number frame.measure) :: ("writing_mode".toList,.text mode.toList) :: fields)

def PreparedBlock.endnote (block : PreparedBlock) : Bool :=
  match block.role with
  | .endnote .. => true
  | _ => false

def prepareBlock (reader : SavedReader) (frame : DocumentFrame) (value : JsonDatum) : Except String PreparedBlock := do
  let some role := inputRole reader value
    | .error (if ruleString (noteField "kind" value) == some "endnote" then "invalid endnote" else "invalid block")
  let some name := ruleString (noteField "id" value) | .error "invalid block id"
  if name.isEmpty then return ← .error "invalid block id"
  let .object fields := noteField "text" value | .error "invalid block text"
  if !freshGeometry reader fields then return ← .error "invalid block text"
  return ⟨name,role,inheritedText frame fields⟩

def emptySource (value : JsonDatum) : Bool :=
  match noteField "source" value with
  | .text chars => chars.isEmpty
  | _ => false

def readBlock (reader : SavedReader) (check : TextCheck) (frame : DocumentFrame) (item : JsonDatum) :
    Except String PreparedBlock := do
  let prepared ← prepareBlock reader frame item
  let text ← check prepared.text
  if prepared.endnote && emptySource prepared.text then return ← .error "invalid endnote"
  return { prepared with text }

def readBlocks (reader : SavedReader) (check : TextCheck) (frame : DocumentFrame) :
    List JsonDatum → Except String (List PreparedBlock)
  | [] => .ok []
  | item :: rest => do
    let block ← readBlock reader check frame item
    let remaining ← readBlocks reader check frame rest
    return block :: remaining

def blockAnswer (reader : SavedReader) (check : TextCheck) (next : BlockContent) : FrameContent :=
  fun line id input =>
    match input with
    | .paragraph value => next line id (.paragraph value)
    | .document request frame =>
      match readBlocks reader check frame frame.blocks with
      | .error reason => .inl (lineReason line reason)
      | .ok inputs => next line id (.document request frame inputs)

def blockRun (reader : SavedReader) (check : TextCheck) (next : BlockContent) : List (List UInt8) → Transcript :=
  frameRun reader (blockAnswer reader check next)

def firstBlockProbe : FrameContent := fun line id input =>
  match input with
  | .paragraph _ => .inr id
  | .document _ frame =>
    match frame.blocks with
    | [] => .inr id
    | item :: _ =>
      match prepareBlock .spec frame item with
      | .error reason => .inl (lineReason line reason)
      | .ok _ => .inr id"#;

fn endnote_indent(production: &str) -> Result<String, Error> {
    let parsed =
        syntax::parse_file(production).map_err(|error| Error::Syntax(error.to_string()))?;
    let selected = parsed.items.iter().find_map(|item| {
        let syn::Item::Fn(reader) = item else {
            return None;
        };
        (reader.sig.ident == "endnote_input").then_some(reader)
    });
    let unsupported = Error::Unsupported("endnote continuation indent");
    let Some(reader) = selected else {
        return Err(unsupported);
    };
    let [_, _, _, _, syn::Stmt::Expr(syn::Expr::If(test), _), _, _] = reader.block.stmts.as_slice()
    else {
        return Err(unsupported);
    };
    let [syn::Stmt::Expr(syn::Expr::Match(choice), _)] = test.then_branch.stmts.as_slice() else {
        return Err(unsupported);
    };
    let [_, normal, _] = choice.arms.as_slice() else {
        return Err(unsupported);
    };
    let syn::Pat::Lit(syn::ExprLit {
        lit: syn::Lit::Int(count),
        ..
    }) = &normal.pat
    else {
        return Err(unsupported);
    };
    Ok(count.base10_digits().to_owned())
}

fn note_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    let indent = endnote_indent(production)?;
    let elements = ELEMENTS.replace("INDENT", &indent);
    for operator in ["!=", "=="] {
        if model
            .primitives(production, &elements.replace("OPERATOR", operator))
            .is_ok()
        {
            model.check(&BLOCK_INPUT.replace("INDENT", &indent))?;
            model.check(&NOTE_KINDS.replace("OPERATOR", operator))?;
            return model.check(TARGETS);
        }
    }
    Err(Error::Unsupported(
        "measured document elements and parallel note cell",
    ))
}

const NOTE_KINDS: &str = r#"def parallelLabel : String := "parallel"

def bandCells (area : JsonDatum) : Nat :=
  noteNumber "characters_per_line" area

def bandMeasure (reader : SavedReader) (band : NoteBand) (width : Nat) : Option Nat :=
  let span := band.cell * band.cells
  match reader with
  | .rust => if width OPERATOR band.cell then none else some span
  | .haskell => if width == band.cell then some (max 1 (span - span % width)) else none
  | .ocaml => if band.cell != width then none else some (max 1 (span - span % width))
  | .racket => if !(band.cell == width) then none else some (max 1 (span - span % width))
  | .spec => if band.cell == width then some span else none

def measuredKind (reader : SavedReader) (page : Option Bool) (area : Option NoteBand)
    (kind : String) (width : Nat) : String ⊕ (Bool ⊕ Nat) :=
  if kind == "parallel" then
    match page,area with
    | some _,some band =>
      match bandMeasure reader band width with
      | some size => .inr (.inr size)
      | none => .inl "invalid parallel note"
    | _,_ => .inl "a parallel note requires a reserved area on the page"
  else
    match noteKind page kind with
    | .inl error => .inl error
    | .inr side => .inr (.inl side)"#;

const ELEMENTS: &str = r#"fn cut_in_fields(block: &Map<String, Value>) -> Result<crate::protocol::CutIn, ValidationError> {
    let length = |items: &Map<String, Value>, key: &str| non_negative_i32(items.get(key), key);
    let spacing = if let Some(value) = block.get("spacing") {
        let spacing = object(value, "spacing")?;
        only_fields(spacing, &["indent", "line_gap"], "spacing")?;
        Some((length(spacing, "indent")?, length(spacing, "line_gap")?))
    } else {
        None
    };
    let compact_foot = block
        .get("compact_foot")
        .map(|value| value.as_bool().ok_or("invalid compact_foot"))
        .transpose()?;
    Ok(crate::protocol::CutIn {
        spacing,
        foot: compact_foot.map(|enabled| {
            if enabled {
                crate::protocol::CutInFoot::Compact
            } else {
                crate::protocol::CutInFoot::Full
            }
        }),
    })
}

fn shared_heading(block: &Map<String, Value>, cut: bool) -> Result<Heading, ValidationError> {
    if cut {
        only_fields(
            block,
            &["id", "kind", "text", "gap", "spacing", "compact_foot"],
            "cut-in heading",
        )?;
    } else {
        only_fields(block, &["id", "kind", "text", "gap"], "run-in heading")?;
    }
    let gap = block
        .get("gap")
        .map(|width| non_negative_i32(Some(width), "gap"))
        .transpose()?;
    let cut_in = cut.then(|| cut_in_fields(block)).transpose()?;
    let fields = crate::protocol::InlineHeading { gap, cut_in };
    Ok(Heading::Inline(fields))
}

fn block_heading(block: &Map<String, Value>) -> Result<Option<Heading>, ValidationError> {
    use crate::protocol::BreakBefore;
    let kind = string(block.get("kind"), "block kind")?;
    if matches!(kind, "run-in-heading" | "cut-in-heading") {
        return shared_heading(block, kind == "cut-in-heading").map(Some);
    }
    if kind == "paragraph" {
        only_fields(block, &["id", "kind", "text"], "paragraph")?;
        return Ok(None);
    }
    only_fields(
        block,
        &[
            "id",
            "kind",
            "text",
            "line_span",
            "column_span",
            "first_column",
            "even_page_end",
            "break_before",
        ],
        "heading",
    )?;
    required_string(block, "kind", "heading")?;
    let span = positive_i32(block.get("line_span"), "line_span")?;
    let start = if let Some(value) = block.get("break_before") {
        Some(match string(Some(value), "break_before")? {
            "auto" => BreakBefore::Auto,
            "column" => BreakBefore::Column,
            "page" => BreakBefore::Page,
            "recto" => BreakBefore::Recto,
            "verso" => BreakBefore::Verso,
            _ => return Err("unknown heading boundary".into()),
        })
    } else {
        None
    };
    let even_end = block
        .get("even_page_end")
        .map(|choice| enum_string(Some(choice), "even_page_end", &["keep", "move"]))
        .transpose()?;
    let fields = crate::protocol::BlockHeading {
        lines: span,
        start,
        even_end: even_end.map(|choice| {
            if choice == "move" {
                crate::protocol::EvenPageEnd::Move
            } else {
                crate::protocol::EvenPageEnd::Keep
            }
        }),
    };
    if !block.contains_key("column_span") && !block.contains_key("first_column") {
        return Ok(Some(Heading::Block(fields)));
    }
    let columns = positive_i32(block.get("column_span"), "column_span")?;
    if columns < 2 {
        return Err("a spanning heading needs at least two columns".into());
    }
    let first_column = if let Some(column) = block.get("first_column") {
        Some(non_negative_i32(Some(column), "first_column")?)
    } else {
        None
    };
    let spanning = crate::protocol::SpanningHeading {
        title: fields,
        columns,
        first_column,
    };
    Ok(Some(Heading::Spanning(spanning)))
}

fn endnote_input(block: &Map<String, Value>) -> Result<EndnoteInput<'_>, ValidationError> {
    only_fields(
        block,
        &[
            "id",
            "kind",
            "text",
            "anchor",
            "first_line_characters",
            "continuation_indent",
            "line_gap",
        ],
        "endnote",
    )?;
    let mark = read_anchor(required(block, "anchor")?)?;
    let mut format = crate::protocol::Endnote::default();
    if let Some(value) = block.get("first_line_characters") {
        let cells = positive_i32(Some(value), "first_line_characters")?;
        format.first_line = Some(cells);
    }
    if let Some(value) = block.get("continuation_indent") {
        match positive_i32(Some(value), "continuation_indent")? {
            1 => format.indent = Some(Indent::One),
            INDENT => format.indent = Some(Indent::Two),
            _ => return Err("invalid endnote indent".into()),
        }
    }
    if let Some(value) = block.get("line_gap") {
        let gap = non_negative_i32(Some(value), "line_gap")?;
        format.line_gap = Some(gap);
    }
    Ok((mark, format))
}

fn paragraph_block<'a>(
    value: &'a Value,
    mode: &str,
    measure: i32,
) -> Result<DocumentBlock<'a>, ValidationError> {
    let block = object(value, "block").map_err(|e| e.field("invalid block"))?;
    let (heading, endnote) = if block.get("kind").and_then(Value::as_str) == Some("endnote") {
        let note = endnote_input(block).map_err(|e| e.field("invalid endnote"))?;
        (None, Some(note))
    } else {
        let heading = block_heading(block).map_err(|e| e.field("invalid block"))?;
        (heading, None)
    };
    let id =
        non_empty_string(block.get("id"), "block id").map_err(|e| e.field("invalid block id"))?;
    let fields = required(block, "text")
        .and_then(|text| object(text, "text"))
        .map_err(|e| e.field("invalid block text"))?;
    let paragraph = measured_text(fields, mode, measure)?;
    if endnote.is_some() {
        non_empty_string(fields.get("source"), "endnote source")
            .map_err(|e| e.field("invalid endnote"))?;
    }
    Ok(DocumentBlock {
        id,
        paragraph,
        heading,
        endnote,
    })
}

fn measured_text(
    fields: &Map<String, Value>,
    mode: &str,
    measure: i32,
) -> Result<Value, ValidationError> {
    if fields.contains_key("line_extent") || fields.contains_key("writing_mode") {
        return Err(
            ValidationError::from("block text cannot override document geometry")
                .field("invalid block text"),
        );
    }
    let mut paragraph = fields.clone();
    paragraph.insert("line_extent".to_owned(), Value::from(measure));
    paragraph.insert("writing_mode".to_owned(), Value::from(mode));
    let text = Value::Object(paragraph);
    validate_text(&text, TextFormat::Document)?;
    Ok(text)
}

fn margin_measure(width: i32, cell: i32) -> i32 {
    if cell > width {
        return 1;
    }
    let Some(spare) = width.checked_rem(cell) else {
        return 1;
    };
    width.checked_sub(spare).unwrap_or(1)
}

const fn parallel_measure(area: crate::protocol::ParallelArea, cell: i32) -> Option<i32> {
    if cell OPERATOR area.cell {
        return None;
    }
    Some(area.line_extent)
}

fn note_input<'a>(
    value: &'a Value,
    grid: PageGrid,
    mode: &str,
    parallel: bool,
) -> Result<NoteInput<'a>, ValidationError> {
    let fields = object(value, "note")?;
    only_fields(fields, &["id", "kind", "text", "anchor"], "note")?;
    let side = !parallel && mode == "vertical-rl";
    let kind = if parallel {
        "parallel"
    } else if side {
        "sidenote"
    } else {
        "footnote"
    };
    required_string(fields, "kind", kind)?;
    let id = non_empty_string(fields.get("id"), "note id")?;
    let anchor = object(required(fields, "anchor")?, "anchor")?;
    only_fields(anchor, &["block_id", "offset"], "anchor")?;
    let target = non_empty_string(anchor.get("block_id"), "anchor block")?;
    let byte = offset(anchor.get("offset"), "anchor offset")?;
    let text = object(required(fields, "text")?, "note text")?;
    let dimensions = object(required(text, "size")?, "note size")?;
    let cell = positive_i32(dimensions.get("inline"), "inline")?;
    let measure = if parallel {
        let area = grid.band.ok_or("missing parallel area")?;
        parallel_measure(area, cell).ok_or("invalid parallel note cell")?
    } else {
        margin_measure(grid.metrics.line_extent, cell)
    };
    let paragraph = measured_text(text, mode, measure)?;
    let note = NoteInput {
        side,
        parallel,
        id,
        target,
        byte,
        paragraph,
    };
    let measured = object(&note.paragraph, "note text")?;
    non_empty_string(measured.get("source"), "footnote source")?;
    Ok(note)
}

fn wrap_input(value: &Value) -> Result<crate::protocol::Wrap, ValidationError> {
    let fields = object(value, "wrap")?;
    only_fields(fields, &["side", "gap", "minimum_cells"], "wrap")?;
    let side = match string(fields.get("side"), "side")? {
        "inline-start" => crate::protocol::Side::InlineStart,
        "inline-end" => crate::protocol::Side::InlineEnd,
        _ => return Err("invalid illustration side".into()),
    };
    let gap = fields
        .get("gap")
        .map(|n| non_negative_i32(Some(n), "gap"))
        .transpose()?;
    let minimum_cells = fields
        .get("minimum_cells")
        .map_or(Ok(9), |n| positive_i32(Some(n), "minimum_cells"))?;
    Ok(crate::protocol::Wrap {
        side,
        gap,
        minimum_cells,
    })
}

fn read_anchor(value: &Value) -> Result<(&str, usize), ValidationError> {
    let anchor = object(value, "anchor")?;
    only_fields(anchor, &["block_id", "offset"], "anchor")?;
    Ok((
        non_empty_string(anchor.get("block_id"), "anchor block")?,
        offset(anchor.get("offset"), "anchor offset")?,
    ))
}

fn table_input(value: &Value) -> Result<TableInput<'_>, ValidationError> {
    let fields = object(value, "table")?;
    only_fields(
        fields,
        &[
            "id",
            "anchor",
            "inline",
            "rows",
            "header",
            "caption",
            "gap",
            "repeat_header",
            "split_rule",
        ],
        "table",
    )?;
    let id = non_empty_string(fields.get("id"), "table id")?;
    let (target, byte) = read_anchor(required(fields, "anchor")?)?;
    let inline = positive_i32(fields.get("inline"), "inline")?;
    let heights = |name: &str| -> Result<Vec<_>, ValidationError> {
        let Some(group) = fields.get(name) else {
            return Ok(Vec::new());
        };
        array(group, name)?
            .iter()
            .map(|item| positive_i32(Some(item), "row depth"))
            .collect()
    };
    let rows = heights("rows")?;
    if rows.is_empty() {
        return Err("a table needs a data row".into());
    }
    let gap = fields
        .get("gap")
        .map(|n| non_negative_i32(Some(n), "gap"))
        .transpose()?;
    let repeat_header = if let Some(flag) = fields.get("repeat_header") {
        Some(enum_string(
            Some(flag),
            "repeat_header",
            &["page", "every"],
        )?)
    } else {
        None
    };
    let split_rule = if let Some(flag) = fields.get("split_rule") {
        Some(enum_string(
            Some(flag),
            "split_rule",
            &["continuation", "both"],
        )?)
    } else {
        None
    };
    Ok(TableInput {
        mark: AnchorInput { id, target, byte },
        inline,
        rows,
        caption: heights("caption")?,
        header: heights("header")?,
        gap,
        repeat_header: repeat_header.map(|rule| {
            if rule == "every" {
                crate::protocol::RepeatHeader::Every
            } else {
                crate::protocol::RepeatHeader::Page
            }
        }),
        split_rule: split_rule.map(|rule| {
            if rule == "both" {
                crate::protocol::SplitRule::Both
            } else {
                crate::protocol::SplitRule::Continuation
            }
        }),
    })
}

fn figure_input(value: &Value) -> Result<FigureInput<'_>, ValidationError> {
    let fields = object(value, "illustration")?;
    only_fields(
        fields,
        &["id", "anchor", "size", "weight", "wrap"],
        "illustration",
    )?;
    let id = non_empty_string(fields.get("id"), "illustration id")?;
    let (target, byte) = read_anchor(required(fields, "anchor")?)?;
    let size = dimensions(required(fields, "size")?, "illustration size")?;
    let weight = if let Some(ratio) = fields.get("weight") {
        let [inside, outside] = array(ratio, "illustration weight")? else {
            return Err("expected two illustration weights".into());
        };
        Some([
            positive_i32(Some(inside), "inside")?,
            positive_i32(Some(outside), "outside")?,
        ])
    } else {
        None
    };
    let item = crate::protocol::Illustration { size, weight };
    let wrap = fields.get("wrap").map(wrap_input).transpose()?;
    Ok((AnchorInput { id, target, byte }, item, wrap))
}

fn non_empty_string<'a>(value: Option<&'a Value>, name: &str) -> Result<&'a str, ValidationError> {
    let value = string(value, name)?;
    if value.is_empty() {
        Err(format!("{name} must not be empty").into())
    } else {
        Ok(value)
    }
}

pub(crate) fn required_string(
    object: &Map<String, Value>,
    name: &str,
    expected: &str,
) -> Result<(), ValidationError> {
    match object.get(name).and_then(Value::as_str) {
        Some(actual) if actual == expected => Ok(()),
        actual => Err(mismatch(name, actual, format_args!("{expected:?}"))),
    }
}

fn mismatch(name: &str, actual: Option<&str>, expected: fmt::Arguments<'_>) -> ValidationError {
    match actual {
        Some(actual) => format!("{name} is {actual:?}, expected {expected}").into(),
        None => format!("{name} is required and must be a string").into(),
    }
}"#;

const METRICS: &str = r#"def readMetric (entry : Option Int × Bool × String) : Option Int :=
  if entry.2.1 then positiveUnit entry.1 else
    match entry.1 with
    | none => none
    | some n => if n < -2147483648 ∨ n > 2147483647 then none
      else if n < 0 then none else some n

def checkedMetrics : List (Option Int × Bool × String) → Except String (List Int)
  | [] => .ok []
  | entry :: rest =>
    match readMetric entry with
    | none => .error entry.2.2
    | some n => (checkedMetrics rest).map (n :: ·)

def pageInputs (read : String → Option Int) : List (Option Int × Bool × String) :=
  [(read "em",POSITIVE_METRIC,"invalid page em"),
   (read "characters_per_line",POSITIVE_METRIC,"invalid page characters_per_line"),
   (read "lines_per_column",POSITIVE_METRIC,"invalid page lines_per_column"),
   (read "columns",POSITIVE_METRIC,"invalid page columns"),
   (read "line_gap",POSITIVE_METRIC,"invalid page line_gap"),
   (read "column_gap",POSITIVE_METRIC,"invalid page column_gap")]

def pageScalars (read : String → Option Int) : List (Option Int × Int) :=
  [(read "em",1),
   (read "characters_per_line",1),
   (read "lines_per_column",1),
   (read "columns",1),
   (read "line_gap",0),
   (read "column_gap",0)]"#;

fn requested_labels(model: &Definitions, production: &str) -> Result<(), Error> {
    for (guard, duplicate) in [
        ("!pages.insert(page)", "!fresh"),
        ("pages.insert(page)", "fresh"),
    ] {
        let fields = LABEL_FIELDS.replace("DUPLICATE", guard);
        for missing in ["||", "&&"] {
            if model
                .primitives(production, &fields.replace("MISSING", missing))
                .is_ok()
            {
                let labels = REQUESTED_LABELS.replace("DUPLICATE", duplicate);
                return model.check(&labels.replace("MISSING", missing));
            }
        }
    }
    Err(Error::Unsupported("page numbers and running heads"))
}

const REQUESTED_LABELS: &str = r#"def rustRepeatedPage (fresh : Bool) : Bool := DUPLICATE

def unusedPage (reader : SavedReader) (seen : List Nat) (n : Nat) : Bool :=
  match reader with
    | .rust => !rustRepeatedPage (!seen.contains n)
    | _ => !seen.contains n

def insertPages (reader : SavedReader) (seen : List Nat) : List Nat → Bool
  | [] => true
  | n :: rest => unusedPage reader seen n && insertPages reader (n :: seen) rest

def physicalPageCount : List Nat → Nat
  | [] => 0
  | n :: rest => if n ∈ rest then physicalPageCount rest else physicalPageCount rest + 1

def uniquePages (reader : SavedReader) (pages : List Nat) : Bool :=
  match reader with
  | .haskell => decide (physicalPageCount pages = pages.length)
  | .spec => decide pages.Nodup
  | _ => insertPages reader [] pages

def pageNumbers (reader : SavedReader) : SavedCheck
  | .array items => items.all (savedMeasure reader .dimension) &&
      uniquePages reader (items.map fun item => (readOrdinal (some item)).getD 0)
  | _ => false

def runningTitle (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("text",hasRuleText),("size",savedSize reader)]

def requestedEdge : SavedCheck :=
  savedChoice ["top-outer","top-center","bottom-outer","bottom-center","fore-edge"]

def labelFields (reader : SavedReader) : List (String × SavedCheck) :=
  [("odd_head",runningTitle reader),("even_head",runningTitle reader),
    ("page_number",savedSize reader),
    ("gap",savedMeasure reader .extent),("inset",savedFlag),
    ("head_position",requestedEdge),("number_position",requestedEdge),
    ("pair_spacing",savedChoice ["double","one-and-half"]),
    ("number_clearance",savedChoice ["adjacent","overlap"]),
    ("omit_heads_on",pageNumbers reader),("omit_numbers_on",pageNumbers reader),
    ("bottom_center_numbers_on",pageNumbers reader)]

def optionalRecord (checks : List (String × SavedCheck)) : SavedCheck
  | .object fields =>
    (fields.all fun field => (savedNames checks).contains field.1) &&
    (checks.all fun test => (memberValue test.1 fields).all test.2)
  | _ => false

def rustMissingHead (odd even number : Bool) : Bool :=
  !odd && (even MISSING !number)

def headCombination (reader : SavedReader) (odd even number : Bool) : Bool :=
  match reader with
    | .rust => !rustMissingHead odd even number
    | .ocaml => !(!odd && (even || !number))
    | _ => odd || (!even && number)

def requestedLabels (reader : SavedReader) (value : JsonDatum) : Bool :=
  optionalRecord (labelFields reader) value &&
    headCombination reader (savedPresent "odd_head" value)
      (savedPresent "even_head" value) (savedPresent "page_number" value)"#;

const LABEL_FIELDS: &str = r#"fn dimensions(value: &Value, role: &str) -> Result<crate::protocol::Size, ValidationError> {
    let size = object(value, role)?;
    only_fields(size, &["inline", "block"], role)?;
    Ok(crate::protocol::Size {
        inline: positive_i32(size.get("inline"), "inline")?,
        block: positive_i32(size.get("block"), "block")?,
    })
}

pub(crate) fn label_size(value: &Value) -> Result<crate::protocol::Size, ValidationError> {
    dimensions(value, "label size")
}

fn running_head(value: &Value) -> Result<(&str, crate::protocol::Size), ValidationError> {
    let head = object(value, "running head")?;
    only_fields(head, &["text", "size"], "running head")?;
    let text = non_empty_string(head.get("text"), "running head")?;
    Ok((text, label_size(required(head, "size")?)?))
}

fn label_position(
    value: Option<&Value>,
    fallback: crate::protocol::LabelPosition,
) -> Result<crate::protocol::LabelPosition, ValidationError> {
    use crate::protocol::LabelPosition;
    let Some(v) = value else {
        return Ok(fallback);
    };
    match v.as_str() {
        Some("top-outer") => Ok(LabelPosition::TopOuter),
        Some("top-center") => Ok(LabelPosition::TopCenter),
        Some("bottom-outer") => Ok(LabelPosition::BottomOuter),
        Some("bottom-center") => Ok(LabelPosition::BottomCenter),
        Some("fore-edge") => Ok(LabelPosition::ForeEdge),
        _ => Err("invalid label position".into()),
    }
}

fn label_pages(value: Option<&Value>) -> Result<BTreeSet<usize>, ValidationError> {
    let mut pages = BTreeSet::new();
    if let Some(list) = value {
        for item in array(list, "page numbers")? {
            let n = positive_i32(Some(item), "physical page")?;
            let page = usize::try_from(n).map_err(|e| e.to_string())?;
            if DUPLICATE {
                return Err("repeated page number".into());
            }
        }
    }
    Ok(pages)
}

pub(crate) type LabelInput<'a> = (
    crate::protocol::RunningHeads<'a>,
    Option<crate::protocol::Size>,
    crate::protocol::LabelStyle,
    [BTreeSet<usize>; 3],
);

fn page_labels(data: &Value) -> Result<LabelInput<'_>, ValidationError> {
    let labels = object(data, "labels")?;
    only_fields(
        labels,
        &[
            "odd_head",
            "even_head",
            "page_number",
            "gap",
            "inset",
            "head_position",
            "number_position",
            "pair_spacing",
            "number_clearance",
            "omit_heads_on",
            "omit_numbers_on",
            "bottom_center_numbers_on",
        ],
        "labels",
    )?;
    let odd = labels.get("odd_head").map(running_head).transpose()?;
    let even = labels.get("even_head").map(running_head).transpose()?;
    let number = labels.get("page_number").map(label_size).transpose()?;
    let header = label_position(
        labels.get("head_position"),
        crate::protocol::LabelPosition::TopOuter,
    )?;
    let footer = label_position(
        labels.get("number_position"),
        crate::protocol::LabelPosition::BottomOuter,
    )?;
    let gap = labels
        .get("gap")
        .map(|v| non_negative_i32(Some(v), "gap"))
        .transpose()?;
    let inset = labels
        .get("inset")
        .map(|v| v.as_bool().ok_or("invalid label inset"))
        .transpose()?;
    let narrow = match labels.get("pair_spacing") {
        None => false,
        Some(v) if v == "one-and-half" => true,
        Some(v) if v == "double" => false,
        _ => return Err("invalid label spacing".into()),
    };
    let allow_adjacent = match labels.get("number_clearance") {
        None => false,
        Some(v) if v == "overlap" => true,
        Some(v) if v == "adjacent" => false,
        _ => return Err("invalid number clearance".into()),
    };
    let style = crate::protocol::LabelStyle {
        header,
        footer,
        gap,
        outer_inset: inset.map(|enabled| {
            if enabled {
                crate::protocol::OuterInset::OneEm
            } else {
                crate::protocol::OuterInset::Flush
            }
        }),
        narrow,
        allow_adjacent,
    };
    let heads = crate::protocol::RunningHeads { odd, even };
    let exceptions = [
        label_pages(labels.get("omit_heads_on"))?,
        label_pages(labels.get("omit_numbers_on"))?,
        label_pages(labels.get("bottom_center_numbers_on"))?,
    ];
    Ok((heads, number, style, exceptions))
}

fn empty_document(
    document: &Map<String, Value>,
    grid: Option<PageSettings>,
) -> Result<DocumentInput<'_>, ValidationError> {
    let labels = document
        .get("page")
        .and_then(|page| page.get("labels"))
        .map(page_labels)
        .transpose()
        .map_err(|e| e.field("invalid page labels"))?;
    let input = DocumentInput {
        grid,
        labels,
        blocks: Vec::new(),
        notes: Vec::new(),
        figures: Vec::new(),
        tables: Vec::new(),
    };
    if input.labels.as_ref().is_some_and(|(copy, number, ..)| {
        copy.odd.is_none() && (copy.even.is_some() MISSING number.is_none())
    }) {
        return Err(ValidationError::message("invalid page labels"));
    }
    Ok(input)
}"#;

fn page_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    requested_labels(model, production)?;
    parallel_area(model, production)?;
    requested_grid(model, production)
}

fn parallel_area(model: &Definitions, production: &str) -> Result<(), Error> {
    for operator in ["!=", "=="] {
        if model
            .primitives(production, &PARALLEL_AREA.replace("OPERATOR", operator))
            .is_ok()
        {
            return model.check(&PARALLEL_FIELDS.replace("OPERATOR", operator));
        }
    }
    Err(Error::Unsupported(
        "parallel note area and page orientation",
    ))
}

const PARALLEL_AREA: &str = r#"fn invalid_area() -> ValidationError {
    ValidationError::from(
        "parallel notes need positive cells and counts, nonnegative gaps and a compatible edge",
    )
}

fn parallel_edge(name: &str) -> Result<crate::protocol::ParallelNoteEdge, ValidationError> {
    use crate::protocol::ParallelNoteEdge;
    Ok(match name {
        "head" => ParallelNoteEdge::Head,
        "foot" => ParallelNoteEdge::Foot,
        "right" => ParallelNoteEdge::Right,
        "fore-edge" => ParallelNoteEdge::ForeEdge,
        _ => return Err("invalid parallel note edge".into()),
    })
}

fn parallel_grid(
    page: &Value,
    grid: PageGrid,
    mode: crate::protocol::WritingMode,
) -> Result<PageGrid, ValidationError> {
    let Some(value) = page.get("parallel_area") else {
        return Ok(grid);
    };
    let fields = object(value, "parallel_area")?;
    only_fields(
        fields,
        &[
            "edge",
            "em",
            "characters_per_line",
            "line_gap",
            "note_gap",
            "clearance",
            "adjustment",
        ],
        "parallel_area",
    )?;
    let edge = parallel_edge(string(fields.get("edge"), "edge")?)?;
    let cell = positive_i32(fields.get("em"), "em")?;
    let count = positive_i32(fields.get("characters_per_line"), "characters_per_line")?;
    let line_extent = cell.checked_mul(count).ok_or_else(invalid_area)?;
    if edge.writing_mode() OPERATOR mode {
        return Err("parallel note edge conflicts with writing mode".into());
    }
    let distance = |name| {
        fields
            .get(name)
            .map(|v| non_negative_i32(Some(v), name))
            .transpose()
    };
    let half = cell.checked_sub(cell.div_euclid(2)).ok_or_else(invalid_area)?;
    let line = distance("line_gap")?.unwrap_or(half);
    let between = distance("note_gap")?;
    let clearance = distance("clearance")?;
    let selected = fields
        .get("adjustment")
        .map(|v| string(Some(v), "adjustment"))
        .transpose()?;
    let spread = match selected {
        Some("spread") => {
            if mode != crate::protocol::WritingMode::VerticalRl {
                return Err(invalid_area());
            }
            true
        },
        None | Some("page") => false,
        _ => return Err("invalid parallel note adjustment".into()),
    };
    let mut metrics = grid.metrics;
    let body = metrics.body.em;
    if cell >= body {
        return Err(invalid_grid());
    }
    let gap = clearance
        .or_else(|| body.checked_add(body))
        .ok_or_else(invalid_grid)?;
    let extra = line_extent.checked_add(gap).ok_or_else(invalid_grid)?;
    metrics.size.inline = metrics
        .size
        .inline
        .checked_add(extra)
        .ok_or_else(invalid_grid)?;
    Ok(PageGrid {
        metrics,
        band: Some(crate::protocol::ParallelArea {
            edge,
            cell,
            characters: count,
            line_extent,
            line_gap: line,
            note_gap: between.unwrap_or(line),
            clearance,
            spread,
        }),
    })
}"#;

const PARALLEL_FIELDS: &str = r#"def rustWrongParallelMode (edge vertical : Bool) : Bool := edge OPERATOR vertical

def parallelDirection (reader : SavedReader) (side : String) (vertical : Bool) : Bool :=
  let top := side == "head" || side == "foot"
  let outside := side == "right" || side == "fore-edge"
  match reader with
  | .rust => (top || outside) && !(rustWrongParallelMode top vertical)
  | .haskell | .racket => if vertical then top else outside
  | .ocaml => (vertical && top) || (!vertical && outside)
  | .spec => if vertical then top else outside

def parallelFits (reader : SavedReader) (body cell count inline clearance : Nat) : Bool :=
  let extra := cell * count + clearance
  match reader with
  | .rust => cell < body && decide (cell * count ≤ 2147483647) && decide (clearance ≤ 2147483647) &&
      decide (extra ≤ 2147483647) && decide (inline + extra ≤ 2147483647)
  | .haskell => decide (cell < body ∧ inline + cell * count + clearance ≤ 2147483647)
  | .ocaml => decide (cell * count ≤ 2147483647) &&
      !(decide (cell ≥ body) || decide (inline + cell * count + clearance > 2147483647))
  | .racket => decide (cell < body) && decide (inline + cell * count + clearance ≤ 2147483647)
  | .spec => decide (cell < body ∧ inline + extra ≤ 2147483647)

def parallelKeys : SavedCheck
  | .object fields =>
    fields.all fun entry =>
      ["edge","em","characters_per_line","line_gap","note_gap","clearance","adjustment"].contains
        (String.ofList entry.1)
  | _ => false

def areaDistance (reader : SavedReader) (area : JsonDatum) (key : String) (fallback : Nat) : Option Nat :=
  match noteMember key area with
  | none => some fallback
  | some v => if savedMeasure reader .extent v then readOrdinal (some v) else none

def readParallelArea (reader : SavedReader) (vertical : Bool) (body inline : Nat) (area : JsonDatum) :
    Option (String × Nat × Nat × Nat × Nat × Nat × Bool) := do
  if !(parallelKeys area) then return ← none
  let edge ← ruleString (noteField "edge" area)
  guard (parallelDirection reader edge vertical)
  guard (savedMeasure reader .dimension (noteField "em" area))
  guard (savedMeasure reader .dimension (noteField "characters_per_line" area))
  let cell := noteNumber "em" area
  let count := noteNumber "characters_per_line" area
  let line ← areaDistance reader area "line_gap" ((cell + 1) / 2)
  let gap ← areaDistance reader area "note_gap" line
  let clearance ← areaDistance reader area "clearance" (body + body)
  let unit ← match noteMember "adjustment" area with
    | none => some "page"
    | some v => ruleString v
  guard (unit == "page" || (vertical && unit == "spread"))
  guard (parallelFits reader body cell count inline clearance)
  return (edge,cell,cell * count,line,gap,clearance,unit == "spread")

def pageParallelArea (page : JsonDatum) : Option JsonDatum :=
  noteMember "parallel_area" page

def gridBodyCell (page : JsonDatum) : Nat :=
  noteNumber "em" page

def parallelGrid (reader : SavedReader) (vertical : Bool) (size : GridSize) (page : JsonDatum) :
    Option GridSize := do
  let some area := pageParallelArea page | return size
  let (width,height,measure) := size
  let inline := if vertical then height else width
  let (_,_,span,_,_,clearance,_) ← readParallelArea reader vertical (gridBodyCell page) inline area
  let extra := span + clearance
  return if vertical then (width,height + extra,measure) else (width + extra,height,measure)"#;

fn requested_grid(model: &Definitions, production: &str) -> Result<(), Error> {
    for (mode, vertical) in [("VerticalRl", "true"), ("HorizontalTb", "false")] {
        let grid = GRID_READER.replace("DIRECTION", mode);
        for orphan in ["orphan_minimum_lines", "widow_minimum_lines"] {
            if model
                .primitives(production, &grid.replace("ORPHAN_KEY", orphan))
                .is_ok()
            {
                let page = REQUEST_GRID.replace("VERTICAL_MODE", vertical);
                return model.check(&page.replace("ORPHAN_KEY", orphan));
            }
        }
    }
    Err(Error::Unsupported("page orientation and paragraph limits"))
}

const REQUEST_GRID: &str = r#"def rustVerticalPage : Bool := VERTICAL_MODE

def haskellVerticalPage : Bool :=
  true

def ocamlVerticalPage : Bool :=
  true

def racketVerticalPage : Bool :=
  true

def pageDirection (reader : SavedReader) (request : JsonDatum) : Except String Bool :=
  match ruleString (noteField "writing_mode" request) with
  | none => .error "writing_mode must be a string"
  | some "horizontal-tb" => .ok false
  | some "vertical-rl" => .ok (match reader with
    | .rust => rustVerticalPage
    | .haskell => haskellVerticalPage
    | .ocaml => ocamlVerticalPage
    | .racket => racketVerticalPage
    | .spec => true)
  | some _ => .error "invalid writing_mode"

def pageKeys : SavedCheck
  | .object fields =>
    fields.all fun entry =>
      ["em","characters_per_line","lines_per_column","columns","line_gap","column_gap",
        "orphan_minimum_lines","widow_minimum_lines","parallel_area","labels"].contains (String.ofList entry.1)
  | _ => false

def signedField (page : JsonDatum) (key : String) : Option Int :=
  match noteField key page with
  | .number n => some n
  | _ => none

def measuredMetrics (reader : SavedReader) :
    List (Option Int × Bool × String) → Except String (List Int)
  | [] => .ok []
  | (value,positive,reason) :: rest =>
    match value with
    | none => .error reason
    | some n =>
      if savedMeasure reader (if positive then .dimension else .extent) (.number n) then
        (measuredMetrics reader rest).map (n :: ·)
      else .error reason

def pageMetrics (reader : SavedReader) (page : JsonDatum) : Except String (List Int) :=
  let fields := pageInputs (signedField page)
  match reader with
  | .rust => checkedMetrics fields
  | _ => measuredMetrics reader fields

def rustOrphanField : String := "ORPHAN_KEY"

def checkedMinimum (reader : SavedReader) (n : Int) : Bool :=
  match reader with
  | .rust => decide (0 ≤ n ∧ n ≤ 65535) && !decide (n = 0)
  | .ocaml => !(decide (n < 1) || decide (n > 65535))
  | _ => decide (1 ≤ n ∧ n ≤ 65535)

def lineMinimum (reader : SavedReader) : Option JsonDatum → Option Nat
  | none => some 1
  | some (.number n) => if checkedMinimum reader n then some n.toNat else none
  | some _ => none

def lineMinima (reader : SavedReader) (page : JsonDatum) : Except String (Nat × Nat) := do
  let first := match reader with | .rust => rustOrphanField | _ => "orphan_minimum_lines"
  let some orphan := lineMinimum reader (noteMember first page)
    | .error "invalid page orphan_minimum_lines"
  let some widow := lineMinimum reader (noteMember "widow_minimum_lines" page)
    | .error "invalid page widow_minimum_lines"
  return (orphan,widow)

def spanAllowed (reader : SavedReader) (body count gap : Nat) : Bool :=
  let cells := body * count
  let spaces := gap * (count - 1)
  match reader with
  | .rust => decide (cells ≤ 2147483647) && decide (spaces ≤ 2147483647) &&
      decide (cells + spaces ≤ 2147483647)
  | .haskell => decide (count * body + (count - 1) * gap ≤ 2147483647)
  | .ocaml => !decide (cells + spaces > 2147483647)
  | .racket => decide (cells + (count - 1) * gap ≤ 2147483647)
  | .spec => decide (cells + spaces ≤ 2147483647)

def requestedAxes (reader : SavedReader) (vertical : Bool) (page : JsonDatum) : Option GridSize :=
  let em := noteNumber "em" page
  let characters := noteNumber "characters_per_line" page
  let lines := noteNumber "lines_per_column" page
  let columns := noteNumber "columns" page
  let lineGap := noteNumber "line_gap" page
  let columnGap := noteNumber "column_gap" page
  let measure := em * characters
  let inline := measure * columns + columnGap * (columns - 1)
  let block := em * lines + lineGap * (lines - 1)
  if spanAllowed reader em characters 0 && spanAllowed reader measure columns columnGap &&
      spanAllowed reader em lines lineGap then
    some (if vertical then (block,inline,measure) else (inline,block,measure))
  else none

def readPage (reader : SavedReader) (request page : JsonDatum) : Except String RequestedGrid := do
  let vertical ← pageDirection reader request
  if !pageKeys page then return ← .error "invalid page"
  let _ ← pageMetrics reader page
  let some size := requestedAxes reader vertical page
    | .error "page dimension exceeds i32"
  let _ ← lineMinima reader page
  let some expanded := parallelGrid reader vertical size page
    | .error "invalid parallel note area"
  if !(noteMember "labels" page).all (requestedLabels reader) then
    return ← .error "invalid page labels"
  let columns := noteNumber "columns" page
  if h : columns < 2147483648 then
    return .page expanded ⟨columns,h⟩
  else .error "invalid page columns"

def readGrid (reader : SavedReader) (request : JsonDatum) : Except String RequestedGrid :=
  if !objectBody (some request) then .error "document must be an object" else
  match noteMember "page" request with
  | none => .ok .continuous
  | some page => readPage reader request page

def requestedGrid (reader : SavedReader) (request : JsonDatum) : RequestedGrid :=
  (readGrid reader request).toOption.getD .invalid

def requestGeometry (reader : SavedReader) (request expected : JsonDatum) : Bool :=
  savedDocument reader (requestedGrid reader request) expected"#;

const GRID_READER: &str = r#"fn line_minima(value: &Value) -> Result<(u16, u16), ValidationError> {
    let minimum = |field: &str, message| {
        value.get(field).map_or(Ok(1), |n| {
            positive_u16(Some(n), field).map_err(|e| e.field(message))
        })
    };
    Ok((
        minimum("ORPHAN_KEY", "invalid page orphan_minimum_lines")?,
        minimum("widow_minimum_lines", "invalid page widow_minimum_lines")?,
    ))
}

pub(crate) fn read_document_grid(value: &Value) -> Result<DocumentInput<'_>, ValidationError> {
    let document = object(value, "document")?;
    let Some(page) = document.get("page") else {
        return empty_document(document, None);
    };
    let mode = input_writing_mode(document.get("writing_mode"))?;
    let dimensions = page_grid(page)?;
    let limits = line_minima(page)?;
    let direction = match mode {
        "horizontal-tb" => crate::protocol::WritingMode::HorizontalTb,
        "vertical-rl" => crate::protocol::WritingMode::DIRECTION,
        _ => return Err("unknown writing mode".into()),
    };
    let dimensions = parallel_grid(page, dimensions, direction)
        .map_err(|e| e.field("invalid parallel note area"))?;
    empty_document(document, Some((dimensions, direction, limits)))
}"#;

const DOCUMENT: &str = r#"fn page_grid(value: &Value) -> Result<PageGrid, ValidationError> {
    let page = object(value, "page").map_err(|e| e.field("invalid page"))?;
    only_fields(
        page,
        &[
            "em",
            "characters_per_line",
            "lines_per_column",
            "columns",
            "line_gap",
            "column_gap",
            "orphan_minimum_lines",
            "widow_minimum_lines",
            "parallel_area",
            "labels",
        ],
        "page",
    )
    .map_err(|e| e.field("invalid page"))?;
    let count = |key: &str, reason| positive_i32(page.get(key), key).map_err(|e| e.field(reason));
    let gap = |key: &str, reason| non_negative_i32(page.get(key), key).map_err(|e| e.field(reason));
    let em = READ_METRIC("em", "invalid page em")?;
    let counts = crate::protocol::GridCounts {
        characters_per_line: READ_METRIC("characters_per_line", "invalid page characters_per_line")?,
        lines_per_column: READ_METRIC("lines_per_column", "invalid page lines_per_column")?,
        columns: READ_METRIC("columns", "invalid page columns")?,
    };
    let line_gap = READ_METRIC("line_gap", "invalid page line_gap")?;
    let column_gap = READ_METRIC("column_gap", "invalid page column_gap")?;
    checked_grid(crate::protocol::BodyGrid {
        em,
        counts,
        line_gap,
        column_gap,
    })
}

fn invalid_grid() -> ValidationError {
    ValidationError::from(
        "page counts and dimensions must be positive i32 values and gaps must be nonnegative",
    )
}

fn checked_grid(body: crate::protocol::BodyGrid) -> Result<PageGrid, ValidationError> {
    let metrics = crate::protocol::page_metrics(body)
        .ok_or_else(|| invalid_grid().field("page dimension exceeds i32"))?;
    Ok(PageGrid {
        metrics,
        band: None,
    })
}

fn document_fields(value: &Value) -> Result<&Map<String, Value>, ValidationError> {
    let document = object(value, "document")?;
    only_fields(
        document,
        &[
            "writing_mode",
            "page",
            "line_extent",
            "blocks",
            "notes",
            "illustrations",
            "tables",
        ],
        "document",
    )
    .map_err(|e| e.field("unexpected document field"))?;
    Ok(document)
}

fn document_items<'a>(
    document: &'a Map<String, Value>,
    key: &str,
    reason: &'static str,
) -> Result<&'a [Value], ValidationError> {
    match document.get(key) {
        None => Ok(&[]),
        Some(items) => array(items, key).map_err(|e| e.field(reason)),
    }
}

pub(crate) fn read_document(value: &Value) -> Result<DocumentInput<'_>, ValidationError> {
    let document = document_fields(value)?;
    let mode = input_writing_mode(document.get("writing_mode"))?;
    if document.contains_key("page") PRESENCE document.contains_key("line_extent") {
        return Err(ValidationError::message(
            "expected a page grid or a line extent",
        ));
    }
    let mut input = read_document_grid(value)?;
    let grid = input.grid;
    let measure = match grid {
        Some((page, ..)) => page.metrics.line_extent,
        None => positive_i32(document.get("line_extent"), "line_extent")
            .map_err(|e| e.field("invalid line_extent"))?,
    };
    input.blocks = required(document, "blocks")
        .and_then(|v| array(v, "blocks"))
        .map_err(|e| e.field("invalid blocks"))?
        .iter()
        .map(|item| paragraph_block(item, mode, measure))
        .collect::<Result<Vec<_>, _>>()?;
    for item in document_items(document, "notes", "invalid notes")? {
        if item.get("kind").and_then(Value::as_str) == Some("parallel") {
            let (page, _, _) = grid
                .filter(|(page, ..)| page.band.is_some())
                .ok_or_else(|| {
                    ValidationError::message("a parallel note requires a reserved area on the page")
                })?;
            input.notes.push(
                note_input(item, page, mode, true)
                    .map_err(|e| e.or_field("invalid parallel note"))?,
            );
            continue;
        }
        let side = item.get("kind").and_then(Value::as_str) == Some("sidenote");
        let required = if side {
            "a sidenote requires a vertical page"
        } else {
            "a footnote requires a horizontal page"
        };
        let (page, _, _) = grid
            .filter(|_| side == (mode == "vertical-rl"))
            .ok_or_else(|| ValidationError::message(required))?;
        let reason = if side {
            "invalid sidenote"
        } else {
            "invalid footnote"
        };
        input
            .notes
            .push(note_input(item, page, mode, false).map_err(|e| e.or_field(reason))?);
    }
    for picture in document_items(document, "illustrations", "invalid illustrations")? {
        grid.ok_or_else(|| ValidationError::message("an illustration requires a page"))?;
        input
            .figures
            .push(figure_input(picture).map_err(|e| e.field("invalid illustration"))?);
    }
    for table in document_items(document, "tables", "invalid tables")? {
        if grid.is_none() {
            return Err(ValidationError::message("a table requires a page"));
        }
        input
            .tables
            .push(table_input(table).map_err(|e| e.field("invalid table"))?);
    }
    if input.grid.is_none() && input.blocks.iter().any(|block| block.heading.is_some()) {
        return Err(ValidationError::message(
            "a block heading needs a page grid",
        ));
    }
    if input.grid.is_none() && input.blocks.iter().any(|block| block.endnote.is_some()) {
        return Err(ValidationError::message("an endnote needs a page grid"));
    }
    check_anchors(&input)?;
    Ok(input)
}

fn check_anchors(input: &DocumentInput<'_>) -> Result<(), ValidationError> {
    let mut ids = BTreeSet::new();
    if input.blocks.iter().any(|block| !ids.insert(block.id))
        || input.notes.iter().any(|note| !ids.insert(note.id))
        || input
            .figures
            .iter()
            .any(|(figure, _, _)| !ids.insert(figure.id))
        || input.tables.iter().any(|table| !ids.insert(table.mark.id))
    {
        return Err("duplicate block identifier".into());
    }
    if input.notes.is_empty()
        && input.figures.is_empty()
        && input.tables.is_empty()
        && input.blocks.iter().all(|block| block.endnote.is_none())
    {
        return Ok(());
    }
    let mut marks = BTreeSet::new();
    for block in &input.blocks {
        if block.heading.is_some() {
            continue;
        }
        if let Some((mark, _)) = block.endnote {
            if !marks.contains(&mark) {
                return Err(
                    "an endnote must reference the start of an earlier body cluster".into(),
                );
            }
            continue;
        }
        let fields = object(&block.paragraph, "text")?;
        for value in array(required(fields, "clusters")?, "clusters")? {
            let cluster = object(value, "cluster")?;
            let (first, _) = range(required(cluster, "range")?, "cluster range")?;
            marks.insert((block.id, first));
        }
    }
    for (figure, _, _) in &input.figures {
        if !marks.contains(&(figure.target, figure.byte)) {
            return Err("an illustration must reference the start of a body cluster".into());
        }
    }
    for table in &input.tables {
        if !marks.contains(&(table.mark.target, table.mark.byte)) {
            return Err("a table must reference the start of a body cluster".into());
        }
    }
    for note in &input.notes {
        if !marks.contains(&(note.target, note.byte)) {
            return Err(if note.parallel {
                "a parallel note must reference the start of a body cluster"
            } else if note.side {
                "a sidenote must reference the start of a body cluster"
            } else {
                "a footnote must reference the start of a body cluster"
            }
            .into());
        }
    }
    Ok(())
}"#;

const EDGE_CHECK: &str = r"impl ShapedText {
    pub(crate) fn cluster_boundary(&self, at: usize) -> bool {
        let shaped_boundary = at == 0
            || at == self.source.len()
            || self
                .clusters
                .binary_search_by_key(&at, |cluster| cluster.range().start)
                .is_ok();
        shaped_boundary && !splits_appendix_pair(&self.source, at)
    }

    pub(crate) fn cluster_ordinal(&self, at: usize) -> Option<usize> {
        if at == self.source.len() {
            return Some(self.clusters.len());
        }
        match self
            .clusters
            .binary_search_by_key(&at, |cluster| cluster.range().start)
        {
            Ok(ordinal) => Some(ordinal),
            Err(_) => None,
        }
    }
}

fn splits_appendix_pair(source: &str, at: usize) -> bool {
    let Some((prefix, suffix)) = source.split_at_checked(at) else {
        return false;
    };
    let Some(before) = prefix.chars().next_back() else {
        return false;
    };
    let Some(after) = suffix.chars().next() else {
        return false;
    };
    spec::is_pair(before, after)
}";

const LAYOUT_EDGES: &str = r"def pairAcross (keys : List (Nat × Nat)) (left right : List Char) : Bool :=
  match left.getLast?,right.head? with
  | some a,some b => keys.contains (a.toNat,b.toNat)
  | _,_ => false

def pairFlags (keys : List (Nat × Nat)) (pieces : List (List Char)) : List Bool :=
  (pieces.zip pieces.tail).map (fun pair => pairAcross keys pair.1 pair.2)

def haskellLayoutEdges (keys : List (Nat × Nat)) (pieces : List (List Char)) (ends : List Nat) : List Nat :=
  0 :: ((ends.zip (pairFlags keys pieces ++ [false])).filter (fun edge => !edge.2)).map Prod.fst

def pairInterior (keys : List (Nat × Nat)) (pieces : List (List Char)) (ends : List Nat) (atByte : Nat) : Bool :=
  (ends.zip (pairFlags keys pieces ++ [false])).contains (atByte,true)

def layoutEdge (reader : SavedReader) (keys : List (Nat × Nat)) (pieces : List (List Char))
    (spans : List (Nat × Nat)) (limit atByte : Nat) : Bool :=
  let ends := spans.map Prod.snd
  let starts := spans.map Prod.fst
  let paired := pairInterior keys pieces ends atByte
  match reader with
  | .haskell => (haskellLayoutEdges keys pieces ends).contains atByte
  | .racket => ((0 :: starts ++ [limit]).filter (fun pos => !pairInterior keys pieces ends pos)).contains atByte
  | .ocaml => (atByte == 0 || atByte == limit || starts.contains atByte) && !paired
  | .rust => (atByte == 0 || atByte == limit || starts.contains atByte) && !paired
  | .spec => (0 :: ends).contains atByte && !paired";

const RUBY_ASSOCIATIONS: &str = r#"impl RubyRun {
    #[must_use]
    pub const fn new(base: Range<usize>, annotation: Range<usize>) -> Self {
        Self { base, annotation }
    }

    #[must_use]
    pub fn base(&self) -> Range<usize> {
        self.base.clone()
    }

    #[must_use]
    pub fn annotation(&self) -> Range<usize> {
        self.annotation.clone()
    }
}

impl Ruby {
    pub fn new<I>(
        kind: RubyKind,
        base: Range<usize>,
        annotation: ShapedText,
        runs: I,
    ) -> Result<Self, InputError>
    where
        I: IntoIterator<Item = RubyRun>,
    {
        if base.start >= base.end {
            return Err(InputError::new(
                InputErrorCode::EmptyConstruct,
                Some(base),
                "ruby must cover a non-empty base range",
            ));
        }
        let runs: Vec<_> = runs.into_iter().collect();
        if runs.is_empty() {
            return Err(InputError::new(
                InputErrorCode::RubyWithoutRuns,
                Some(base),
                "ruby must contain at least one base-to-annotation run",
            ));
        }
        if kind == RubyKind::Group && runs.len() != 1 {
            return Err(InputError::new(
                InputErrorCode::GroupRubyRunCount,
                Some(base),
                "group ruby has exactly one run",
            ));
        }

        let mut base_cursor = base.start;
        let mut annotation_cursor = 0;
        for run in &runs {
            if run.base.start != base_cursor
                || run.base.end > base.end
                || run.base.start >= run.base.end
            {
                return Err(InputError::new(
                    InputErrorCode::InvalidRubyBaseRun,
                    Some(run.base.clone()),
                    "ruby base runs must partition the declared base in source order",
                ));
            }
            if run.annotation.start != annotation_cursor
                || run.annotation.end > annotation.source().len()
                || run.annotation.start >= run.annotation.end
                || !annotation.cluster_boundary(run.annotation.start)
                || !annotation.cluster_boundary(run.annotation.end)
            {
                return Err(InputError::new(
                    InputErrorCode::InvalidRubyAnnotationRun,
                    Some(run.annotation.clone()),
                    "ruby annotation runs must partition the shaped annotation",
                ));
            }
            base_cursor = run.base.end;
            annotation_cursor = run.annotation.end;
        }
        if base_cursor != base.end || annotation_cursor != annotation.source().len() {
            return Err(InputError::new(
                InputErrorCode::IncompleteRubyRuns,
                Some(base),
                "ruby runs must cover both base and annotation completely",
            ));
        }
        Ok(Self {
            kind,
            base,
            annotation,
            runs,
        })
    }

    #[must_use]
    pub const fn kind(&self) -> RubyKind {
        self.kind
    }

    #[must_use]
    pub fn base(&self) -> Range<usize> {
        self.base.clone()
    }

    #[must_use]
    pub const fn annotation(&self) -> &ShapedText {
        &self.annotation
    }

    #[must_use]
    pub fn runs(&self) -> &[RubyRun] {
        &self.runs
    }
}

impl Construct {
    #[must_use]
    pub const fn ruby(ruby: Ruby) -> Self {
        Self {
            kind: ConstructKind::Ruby(ruby),
        }
    }

    #[must_use]
    pub const fn tate_chu_yoko(range: Range<usize>) -> Self {
        Self {
            kind: ConstructKind::TateChuYoko(range),
        }
    }

    #[must_use]
    pub const fn emphasis_dots(range: Range<usize>, mark: char) -> Self {
        Self {
            kind: ConstructKind::Emphasis { range, mark },
        }
    }

    #[must_use]
    pub const fn warichu(range: Range<usize>) -> Self {
        Self {
            kind: ConstructKind::Warichu(range),
        }
    }

    #[must_use]
    pub const fn furiwake(range: Range<usize>, columns: u16, line_gap: BlockExtent) -> Self {
        Self {
            kind: ConstructKind::Furiwake {
                range,
                columns,
                line_gap,
            },
        }
    }

    #[must_use]
    pub const fn jidori(range: Range<usize>, cells: u16) -> Self {
        Self {
            kind: ConstructKind::Jidori { range, cells },
        }
    }

    #[must_use]
    pub const fn reference_mark(range: Range<usize>, mark: ShapedText) -> Self {
        Self {
            kind: ConstructKind::ReferenceMark { range, mark },
        }
    }

    #[must_use]
    pub const fn script_at(
        range: Range<usize>,
        annotation: ShapedText,
        position: ScriptPosition,
    ) -> Self {
        Self {
            kind: ConstructKind::Script {
                range,
                annotation,
                position,
            },
        }
    }

    #[must_use]
    pub const fn formula(range: Range<usize>) -> Self {
        Self {
            kind: ConstructKind::Formula(range),
        }
    }

    #[must_use]
    pub fn range(&self) -> Range<usize> {
        match &self.kind {
            ConstructKind::Ruby(ruby) => ruby.base(),
            ConstructKind::TateChuYoko(range)
            | ConstructKind::Warichu(range)
            | ConstructKind::Formula(range)
            | ConstructKind::Emphasis { range, .. }
            | ConstructKind::Furiwake { range, .. }
            | ConstructKind::Jidori { range, .. }
            | ConstructKind::ReferenceMark { range, .. }
            | ConstructKind::Script { range, .. } => range.clone(),
        }
    }

    pub(crate) const fn structure(&self) -> &ConstructKind {
        &self.kind
    }
}"#;

const INPUT_MESSAGES: &str = r#"impl InputErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EmptyConstruct => "input.empty-construct",
            Self::GroupRubyRunCount => "input.group-ruby-run-count",
            Self::IncompleteRubyRuns => "input.incomplete-ruby-runs",
            Self::InvalidRubyAnnotationRun => "input.invalid-ruby-annotation-run",
            Self::InvalidRubyBaseRun => "input.invalid-ruby-base-run",
            Self::RubyWithoutRuns => "input.ruby-without-runs",
            Self::InvalidSize => "input.invalid-size",
            Self::ClusterCoversMultipleKeys => "input.cluster-covers-multiple-keys",
            Self::ClusterOutOfRange => "input.cluster-out-of-range",
            Self::InvalidUtf8Boundary => "input.invalid-utf8-boundary",
            Self::NegativeAdvance => "input.negative-advance",
            Self::OverlappingClusters => "input.overlapping-clusters",
            Self::UncoveredText => "input.uncovered-text",
            Self::BreakInsideConstruct => "input.break-inside-construct",
            Self::BreakSplitsCluster => "input.break-splits-cluster",
            Self::ConstructOutOfRange => "input.construct-out-of-range",
            Self::ConstructSplitsCluster => "input.construct-splits-cluster",
            Self::CrossingConstructs => "input.crossing-constructs",
            Self::DuplicateBreak => "input.duplicate-break",
            Self::DuplicateTabStop => "input.duplicate-tab-stop",
            Self::FuriwakeEmptySubline => "input.furiwake-empty-subline",
            Self::FuriwakeSplitCount => "input.furiwake-split-count",
            Self::InsufficientTabStops => "input.insufficient-tab-stops",
            Self::InvalidFuriwakeColumns => "input.invalid-furiwake-columns",
            Self::InvalidFuriwakeLineGap => "input.invalid-furiwake-line-gap",
            Self::InvalidIndent => "input.invalid-indent",
            Self::InvalidJidoriCells => "input.invalid-jidori-cells",
            Self::InvalidLineExtent => "input.invalid-line-extent",
            Self::InvalidTabStop => "input.invalid-tab-stop",
            Self::MonoRubyRunShape => "input.mono-ruby-run-shape",
            Self::RubyRunSplitsCluster => "input.ruby-run-splits-cluster",
            Self::TabStopOutsideLine => "input.tab-stop-outside-line",
            Self::InvalidRegionCount => "input.invalid-region-count",
            Self::InvalidRegionExtent => "input.invalid-region-extent",
            Self::InvalidRegionGap => "input.invalid-region-gap",
        }
    }
}

impl core::fmt::Display for InputErrorCode {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl InputError {
    pub(crate) const fn new(
        code: InputErrorCode,
        range: Option<Range<usize>>,
        message: &'static str,
    ) -> Self {
        Self {
            code,
            range,
            message,
        }
    }

    #[must_use]
    pub const fn code(&self) -> InputErrorCode {
        self.code
    }

    #[must_use]
    pub fn range(&self) -> Option<Range<usize>> {
        self.range.clone()
    }

    #[must_use]
    pub const fn message(&self) -> &'static str {
        self.message
    }
}"#;

const RUBY_CHECKS: &str = r#"def rubyMessage : Nat → String
  | 0 => "input.ruby-without-runs: ruby must contain at least one base-to-annotation run"
  | 1 => "input.group-ruby-run-count: group ruby has exactly one run"
  | 2 => "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order"
  | 3 => "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation"
  | 4 => "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely"
  | 5 => "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries"
  | _ => "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster"

def rubyAdvance (reader : SavedReader) (limit extent : Nat) (readingEdge : Nat → Bool)
    (cursor : Nat × Nat) (run : (Nat × Nat) × (Nat × Nat)) : Except String (Nat × Nat) :=
  match reader with
  | .rust | .ocaml =>
    if run.1.1 ≠ cursor.1 ∨ run.1.2 > limit ∨ run.1.1 ≥ run.1.2 then .error (rubyMessage 2)
    else if run.2.1 ≠ cursor.2 ∨ run.2.2 > extent ∨ run.2.1 ≥ run.2.2 ∨
        !readingEdge run.2.1 ∨ !readingEdge run.2.2 then .error (rubyMessage 3)
    else .ok (run.1.2,run.2.2)
  | .haskell | .racket | .spec =>
    if run.1.1 = cursor.1 ∧ run.1.1 < run.1.2 ∧ run.1.2 ≤ limit then
      if run.2.1 = cursor.2 ∧ run.2.1 < run.2.2 ∧ run.2.2 ≤ extent ∧
          readingEdge run.2.1 ∧ readingEdge run.2.2 then .ok (run.1.2,run.2.2)
      else .error (rubyMessage 3)
    else .error (rubyMessage 2)

def rubyWalk (limit extent : Nat) (readingEdge : Nat → Bool) :
    Nat × Nat → List ((Nat × Nat) × (Nat × Nat)) → Except String (Nat × Nat)
  | pos,[] => .ok pos
  | pos,run :: rest =>
    match rubyAdvance .spec limit extent readingEdge pos run with
    | .error reason => .error reason
    | .ok next => rubyWalk limit extent readingEdge next rest

def rubyAssociations (reader : SavedReader) (group : Bool) (first limit extent : Nat)
    (readingEdge : Nat → Bool) (runs : List ((Nat × Nat) × (Nat × Nat))) : Option String :=
  if runs.isEmpty then some (rubyMessage 0)
  else if group && runs.length != 1 then some (rubyMessage 1)
  else
    let finish := match reader with
      | .spec => rubyWalk limit extent readingEdge (first,0) runs
      | other => runs.foldlM (rubyAdvance other limit extent readingEdge) (first,0)
    match finish with
    | .error reason => some reason
    | .ok cursor => if cursor = (limit,extent) then none else some (rubyMessage 4)

def monoBase (reader : SavedReader) (spans : List (Nat × Nat)) (limit : Nat) (base : Nat × Nat) : Bool :=
  match reader with
  | .rust =>
    let edges := spans.map Prod.fst ++ [limit]
    edges.contains base.1 && edges.contains base.2 && decide (edges.idxOf base.2 - edges.idxOf base.1 = 1)
  | .ocaml | .racket => spans.any (fun span => span.1 == base.1 && span.2 == base.2)
  | .haskell | .spec => spans.contains base

def rubyBaseError (reader : SavedReader) (mono : Bool) (baseEdge : Nat → Bool)
    (spans : List (Nat × Nat)) (limit : Nat) (run : (Nat × Nat) × (Nat × Nat)) : Option String :=
  if !(baseEdge run.1.1 && baseEdge run.1.2) then some (rubyMessage 5)
  else if mono && !monoBase reader spans limit run.1 then some (rubyMessage 6)
  else none

def checkedRuby (reader : SavedReader) (keys : List (Nat × Nat)) (group mono : Bool)
    (source reading : List (List Char)) (body marks : List (Nat × Nat)) (size extent : Nat)
    (base : Nat × Nat) (runs : List ((Nat × Nat) × (Nat × Nat))) : Option String :=
  let baseEdge := layoutEdge reader keys source body size
  let markEdge := layoutEdge reader keys reading marks extent
  match rubyAssociations reader group base.1 base.2 extent markEdge runs with
  | some reason => some reason
  | none =>
    if !(baseEdge base.1 && baseEdge base.2) then some "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"
    else runs.findSome? (rubyBaseError reader mono baseEdge body size)"#;

fn paragraph(tree: &Tree, model: &Definitions) -> Result<(), Error> {
    tree.primitives(
        required(tree, "crates/jlreq-core/src/construct.rs")?,
        RUBY_ASSOCIATIONS,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/model.rs")?,
        INPUT_MESSAGES,
    )?;
    model.check(RUBY_CHECKS)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/normalize.rs")?,
        EDGE_CHECK,
    )?;
    model.check(LAYOUT_EDGES)?;
    let source = required(tree, "crates/jlreq-core/src/paragraph.rs")?;
    tree.primitives(source, CONSTRUCT_LOOKUP)?;
    tree.primitives(source, BREAK_INPUT)?;
    tree.primitives(source, TAB_INPUT)?;
    for (end, test) in [(">=", "≥"), (">", ">")] {
        if tree
            .primitives(source, &BUILDER.replace("TERMINAL", end))
            .is_ok()
        {
            return model.check(&STOPS.replace("TERMINAL", test));
        }
    }
    Err(Error::Unsupported("paragraph constraints before refusals"))
}

const STOPS: &str = r"def signCounts : Nat → List (Bool × Bool) → List Nat
  | n, [] => [n]
  | n, (sign,cut) :: xs =>
    let count := n + sign.toNat
    if cut then count :: signCounts 0 xs else signCounts count xs

def stopsLeft (capacity : Nat) : Nat → List (Bool × Bool) → Bool
  | _, [] => true
  | remaining, (sign,cut) :: xs =>
    if sign && remaining == 0 then false
    else stopsLeft capacity (if cut then capacity else remaining - sign.toNat) xs

def stopsInterior (measure : Nat) (positions : List Nat) : Bool :=
  !(positions.any fun position => decide (position TERMINAL measure))

def paragraphDecision (constructs breaks splits generated : Bool) (measure : Nat)
    (positions : List Nat) (distinct : Bool) (items : List (Bool × Bool))
    (refusal : Option Nat) : Except Nat (Option Nat) :=
  if !constructs then .error 0
  else if !breaks then .error 1
  else if !splits then .error 2
  else if !generated then .error 3
  else if !(stopsInterior measure positions) then .error 4
  else if !distinct then .error 5
  else if !stopsLeft positions.length positions.length items then .error 6
  else .ok refusal";

const TAB_INPUT: &str = r#"impl TabStop {
    pub const fn new(position: InlineExtent, alignment: TabAlignment) -> Result<Self, InputError> {
        if !position.is_positive() {
            return Err(InputError::new(
                InputErrorCode::InvalidTabStop,
                None,
                "tab stops must have positive positions",
            ));
        }
        Ok(Self {
            position,
            alignment,
        })
    }

    #[must_use]
    pub const fn position(self) -> InlineExtent {
        self.position
    }

    pub(crate) const fn position_units(self) -> i32 {
        self.position.units()
    }

    #[must_use]
    pub const fn alignment(self) -> TabAlignment {
        self.alignment
    }
}

impl ParagraphBuilder {
    #[must_use]
    pub fn tab_stops<I>(mut self, stops: I) -> Self
    where
        I: IntoIterator<Item = TabStop>,
    {
        self.tab_stops.extend(stops);
        self
    }

    #[must_use]
    pub const fn writing_mode(mut self, writing_mode: WritingMode) -> Self {
        self.writing_mode = writing_mode;
        self
    }
}"#;

const BREAK_INPUT: &str = r"impl Break {
    #[must_use]
    pub const fn allowed(offset: usize) -> Self {
        Self {
            offset,
            kind: BreakKind::Allowed,
        }
    }

    #[must_use]
    pub const fn mandatory(offset: usize) -> Self {
        Self {
            offset,
            kind: BreakKind::Mandatory,
        }
    }

    #[must_use]
    pub const fn discretionary(offset: usize) -> Self {
        Self {
            offset,
            kind: BreakKind::Discretionary,
        }
    }

    #[must_use]
    pub const fn offset(self) -> usize {
        self.offset
    }

    #[must_use]
    pub const fn is_mandatory(self) -> bool {
        matches!(self.kind, BreakKind::Mandatory)
    }

    #[must_use]
    pub const fn is_discretionary(self) -> bool {
        matches!(self.kind, BreakKind::Discretionary)
    }
}

impl Paragraph {
    #[must_use]
    pub const fn builder(text: ShapedText, line_extent: InlineExtent) -> ParagraphBuilder {
        ParagraphBuilder {
            text,
            line_extent,
            breaks: Vec::new(),
            automatic_breaks: Vec::new(),
            constructs: Vec::new(),
            tab_stops: Vec::new(),
            first_line_indent: InlineExtent::zero(),
            alignment: Alignment::Justify,
            widow: Widow::Allow,
            writing_mode: WritingMode::HorizontalTb,
        }
    }

    #[must_use]
    pub const fn text(&self) -> &ShapedText {
        &self.text
    }

    #[must_use]
    pub fn constructs(&self) -> &[Construct] {
        &self.constructs
    }

    #[must_use]
    pub fn tab_stops(&self) -> &[TabStop] {
        &self.tab_stops
    }
}

impl ParagraphBuilder {
    #[must_use]
    pub fn breaks<I>(mut self, breaks: I) -> Self
    where
        I: IntoIterator<Item = Break>,
    {
        self.breaks.extend(breaks);
        self
    }

    #[must_use]
    pub fn constructs<I>(mut self, constructs: I) -> Self
    where
        I: IntoIterator<Item = Construct>,
    {
        self.constructs.extend(constructs);
        self
    }
}";

const CONSTRUCT_LOOKUP: &str = r"
fn discard_closed<T>(stack: &mut Vec<T>, closed: impl Fn(&T) -> bool) {
    let depth = stack
        .iter()
        .rposition(|entry| !closed(entry))
        .and_then(|index| index.checked_add(1))
        .unwrap_or_default();
    stack.truncate(depth);
}

impl ConstructLookup {
    fn new(text: &ShapedText, constructs: &[Construct]) -> Self {
        if constructs.is_empty() {
            return Self {
                parents: IndexVec::empty(),
                innermost: IndexVec::empty(),
                starts: Vec::new(),
                by_start: IndexVec::empty(),
            };
        }
        let indexed = IndexVec::<ConstructIndex, _>::from_vec(constructs.iter().collect());
        let mut ranges: Vec<_> = indexed
            .iter_enumerated()
            .filter_map(|(ordinal, construct)| {
                let range = construct.range();
                Some((
                    ClusterIndex::new(text.cluster_ordinal(range.start)?),
                    ClusterIndex::new(text.cluster_ordinal(range.end)?),
                    ordinal,
                ))
            })
            .collect();
        ranges.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| right.1.cmp(&left.1))
                .then_with(|| left.2.cmp(&right.2))
        });

        let mut ends = IndexVec::from_vec(vec![ClusterIndex::new(0); constructs.len()]);
        for &(_, end, ordinal) in &ranges {
            if let Some(value) = ends.get_mut(ordinal) {
                *value = end;
            }
        }
        let mut parents = IndexVec::from_vec(vec![None; constructs.len()]);
        let mut stack = Vec::new();
        for &(start, _, ordinal) in &ranges {
            discard_closed(&mut stack, |parent| {
                ends.get(*parent).is_none_or(|end| *end <= start)
            });
            if let Some(parent) = stack.last().copied() {
                if let Some(slot) = parents.get_mut(ordinal) {
                    *slot = Some(parent);
                }
            }
            stack.push(ordinal);
        }

        let mut innermost = IndexVec::from_vec(vec![None; text.clusters().len()]);
        stack.clear();
        let mut starting = ranges.iter().peekable();
        for cluster in 0..innermost.len() {
            let cluster = ClusterIndex::new(cluster);
            discard_closed(&mut stack, |active| {
                ends.get(*active).is_none_or(|end| *end <= cluster)
            });
            while let Some(range) = starting.next_if(|range| range.0 == cluster) {
                stack.push(range.2);
            }
            if let Some(slot) = innermost.get_mut(cluster) {
                *slot = stack.last().copied();
            }
        }
        let starts = ranges.iter().map(|range| range.0).collect();
        let by_start = IndexVec::from_vec(ranges.iter().map(|range| range.2).collect());
        Self {
            parents,
            innermost,
            starts,
            by_start,
        }
    }
}
";

const BUILDER: &str = r#"use crate::construct::{Construct, ConstructKind, is_math_token};

fn cluster_span(text: &ShapedText, range: &core::ops::Range<usize>) -> Option<(usize, usize)> {
    Some((
        text.cluster_ordinal(range.start)?,
        text.cluster_ordinal(range.end)?,
    ))
}

impl ParagraphBuilder {
    pub fn build(mut self) -> Result<Paragraph, InputError> {
        if !self.line_extent.is_positive() {
            return Err(InputError::new(
                InputErrorCode::InvalidLineExtent,
                None,
                "line extent must be positive",
            ));
        }
        if self.first_line_indent.is_negative() || self.first_line_indent >= self.line_extent {
            return Err(InputError::new(
                InputErrorCode::InvalidIndent,
                None,
                "first-line indent must be non-negative and smaller than the line extent",
            ));
        }

        validate_constructs(&self.text, &self.constructs)?;
        let line_tabs = line_tab_mask(&self.text, &self.constructs, self.writing_mode);
        let blocked = blocked_break_boundaries(&self.text, &self.constructs);
        let stated_breaks = validate_breaks(&self.text, &blocked, &line_tabs, &mut self.breaks)?;
        validate_construct_breaks(&self.text, &self.constructs, &stated_breaks)?;
        self.add_automatic_breaks(&blocked)?;
        validate_tab_stops(self.line_extent, &mut self.tab_stops)?;
        validate_tabs(&self.text, &self.breaks, &line_tabs, &self.tab_stops)?;
        refuse_breaks_inside_constructs(&self.text, &blocked, &self.breaks)?;

        let construct_index = ConstructLookup::new(&self.text, &self.constructs);
        Ok(Paragraph {
            text: self.text,
            line_extent: self.line_extent,
            breaks: IndexVec::from_vec(self.breaks),
            constructs: self.constructs,
            construct_index,
            tab_stops: self.tab_stops,
            line_tabs,
            first_line_indent: self.first_line_indent,
            alignment: self.alignment,
            widow: self.widow,
            writing_mode: self.writing_mode,
            on_grid: false,
        })
    }

    fn add_automatic_breaks(&mut self, blocked: &[bool]) -> Result<(), InputError> {
        if self.automatic_breaks.is_empty() {
            return Ok(());
        }
        let declared_splits = boundaries_strictly_inside(
            self.text.clusters().len(),
            self.constructs
                .iter()
                .filter(|construct| stacks_text_off_the_line(construct, self.writing_mode))
                .filter_map(|construct| cluster_span(&self.text, &construct.range()))
                .collect(),
        );
        let mut accepted = Vec::new();
        for &offset in &self.automatic_breaks {
            validate_break_offset(&self.text, offset)?;
            let ordinal = self.text.cluster_ordinal(offset);
            if automatic_boundary_allowed(
                offset,
                BoundaryRule::at(blocked, ordinal),
                BoundaryRule::at(&declared_splits, ordinal),
            ) {
                accepted.push(offset);
            }
        }
        merge_automatic_breaks(&mut self.breaks, accepted);
        Ok(())
    }
}

fn validate_constructs(text: &ShapedText, constructs: &[Construct]) -> Result<(), InputError> {
    for construct in constructs {
        validate_construct(text, construct)?;
    }
    validate_construct_nesting(constructs)
}

fn validate_construct(text: &ShapedText, construct: &Construct) -> Result<(), InputError> {
    let range = construct.range();
    if range.start >= range.end || range.end > text.source().len() {
        return Err(InputError::new(
            InputErrorCode::ConstructOutOfRange,
            Some(range),
            "a construct is empty or outside the paragraph source",
        ));
    }
    if !text.cluster_boundary(range.start) || !text.cluster_boundary(range.end) {
        return Err(InputError::new(
            InputErrorCode::ConstructSplitsCluster,
            Some(range),
            "construct endpoints must be shaped-cluster boundaries",
        ));
    }
    if let ConstructKind::Ruby(ruby) = construct.structure() {
        for run in ruby.runs() {
            if !text.cluster_boundary(run.base().start) || !text.cluster_boundary(run.base().end) {
                return Err(InputError::new(
                    InputErrorCode::RubyRunSplitsCluster,
                    Some(run.base()),
                    "ruby base runs must end at shaped-cluster boundaries",
                ));
            }
            if ruby.kind() == crate::RubyKind::Mono
                && cluster_span(text, &run.base()).and_then(|(start, end)| end.checked_sub(start))
                    != Some(1)
            {
                return Err(InputError::new(
                    InputErrorCode::MonoRubyRunShape,
                    Some(run.base()),
                    "each mono-ruby run must cover exactly one shaped base cluster",
                ));
            }
        }
    }
    match construct.structure() {
        ConstructKind::Furiwake { columns, .. } if *columns == 0 => {
            return Err(InputError::new(
                InputErrorCode::InvalidFuriwakeColumns,
                Some(range),
                "furiwake needs at least one column",
            ));
        },
        ConstructKind::Furiwake { line_gap, .. } if line_gap.is_negative() => {
            return Err(InputError::new(
                InputErrorCode::InvalidFuriwakeLineGap,
                Some(range),
                "furiwake line gap must not be negative",
            ));
        },
        ConstructKind::Jidori { cells, .. } if *cells == 0 => {
            return Err(InputError::new(
                InputErrorCode::InvalidJidoriCells,
                Some(range),
                "jidori needs at least one cell",
            ));
        },
        ConstructKind::Ruby(_)
        | ConstructKind::TateChuYoko(_)
        | ConstructKind::Emphasis { .. }
        | ConstructKind::Warichu(_)
        | ConstructKind::Furiwake { .. }
        | ConstructKind::Jidori { .. }
        | ConstructKind::ReferenceMark { .. }
        | ConstructKind::Script { .. }
        | ConstructKind::Formula(_) => {},
    }
    Ok(())
}

fn validate_construct_nesting(constructs: &[Construct]) -> Result<(), InputError> {
    let mut ordered: Vec<_> = constructs.iter().map(Construct::range).collect();
    ordered.sort_by(|left, right| {
        left.start
            .cmp(&right.start)
            .then_with(|| right.end.cmp(&left.end))
    });
    let mut stack = Vec::new();
    for current in ordered {
        discard_closed(&mut stack, |open: &core::ops::Range<usize>| {
            open.end <= current.start
        });
        if let Some(open) = stack.last() {
            if current.end > open.end {
                return Err(InputError::new(
                    InputErrorCode::CrossingConstructs,
                    Some(open.start.min(current.start)..open.end.max(current.end)),
                    "inline construct ranges may nest or be disjoint, but may not cross",
                ));
            }
        }
        stack.push(current);
    }
    Ok(())
}

fn validate_break_offset(text: &ShapedText, offset: usize) -> Result<(), InputError> {
    if offset > text.source().len() || !text.cluster_boundary(offset) {
        return Err(InputError::new(
            InputErrorCode::BreakSplitsCluster,
            Some(offset..offset),
            "break offsets must be shaped-cluster boundaries",
        ));
    }
    Ok(())
}

fn validate_breaks(
    text: &ShapedText,
    blocked: &[bool],
    line_tabs: &[bool],
    breaks: &mut Vec<Break>,
) -> Result<Vec<Break>, InputError> {
    let end = text.source().len();
    for opportunity in &*breaks {
        validate_break_offset(text, opportunity.offset)?;
    }
    breaks.retain(|opportunity| opportunity.offset != 0);
    breaks.sort_by_key(|opportunity| opportunity.offset);
    if breaks
        .windows(2)
        .any(|pair| matches!(pair, [before, after] if before.offset == after.offset))
    {
        return Err(InputError::new(
            InputErrorCode::DuplicateBreak,
            None,
            "each byte offset may carry only one break kind",
        ));
    }
    let stated = breaks.clone();
    let mut generated_tab_breaks = Vec::new();
    for (ordinal, cluster) in text.clusters().iter().enumerate() {
        if !line_tabs.get(ordinal).copied().unwrap_or(false) {
            continue;
        }
        let offset = cluster.range().start;
        if offset != 0
            && !blocked.get(ordinal).copied().unwrap_or(false)
            && breaks
                .binary_search_by_key(&offset, |opportunity| opportunity.offset)
                .is_err()
        {
            generated_tab_breaks.push(Break::allowed(offset));
        }
    }
    breaks.extend(generated_tab_breaks);
    breaks.sort_by_key(|opportunity| opportunity.offset);
    if breaks.last().is_none_or(|last| last.offset != end) {
        breaks.push(Break::mandatory(end));
    } else if let Some(last) = breaks.last_mut() {
        last.kind = BreakKind::Mandatory;
    }
    Ok(stated)
}

fn validate_construct_breaks(
    text: &ShapedText,
    constructs: &[Construct],
    breaks: &[Break],
) -> Result<(), InputError> {
    for construct in constructs {
        let ConstructKind::Furiwake { range, columns, .. } = construct.structure() else {
            continue;
        };
        let cluster_count =
            cluster_span(text, range).and_then(|(start, end)| end.checked_sub(start));
        if cluster_count.is_none_or(|count| usize::from(*columns) > count) {
            return Err(InputError::new(
                InputErrorCode::FuriwakeEmptySubline,
                Some(range.clone()),
                "every furiwake subline must contain at least one shaped cluster",
            ));
        }
        let first_split = breaks.partition_point(|opportunity| opportunity.offset <= range.start);
        let after_last_split = breaks.partition_point(|opportunity| opportunity.offset < range.end);
        let sublines = after_last_split
            .checked_sub(first_split)
            .and_then(|splits| splits.checked_add(1));
        if sublines != Some(usize::from(*columns)) {
            return Err(InputError::new(
                InputErrorCode::FuriwakeSplitCount,
                Some(range.clone()),
                "furiwake needs exactly one declared split between adjacent sublines",
            ));
        }
    }
    Ok(())
}

fn validate_tab_stops(line_extent: InlineExtent, stops: &mut [TabStop]) -> Result<(), InputError> {
    stops.sort_by_key(|stop| stop.position);
    for stop in &*stops {
        if stop.position TERMINAL line_extent {
            return Err(InputError::new(
                InputErrorCode::TabStopOutsideLine,
                None,
                "tab stops must be inside the line extent",
            ));
        }
    }
    if stops
        .windows(2)
        .any(|pair| matches!(pair, [before,after] if before.position == after.position))
    {
        return Err(InputError::new(
            InputErrorCode::DuplicateTabStop,
            None,
            "tab stop positions must be unique",
        ));
    }
    Ok(())
}

fn validate_tabs(
    text: &ShapedText,
    breaks: &[Break],
    line_tabs: &[bool],
    stops: &[TabStop],
) -> Result<(), InputError> {
    let mut available = stops.iter();
    let mut mandatory = breaks
        .iter()
        .filter(|opportunity| opportunity.is_mandatory())
        .peekable();
    for (ordinal, cluster) in text.clusters().iter().enumerate() {
        if line_tabs.get(ordinal).copied().unwrap_or(false) && available.next().is_none() {
            return Err(InputError::new(
                InputErrorCode::InsufficientTabStops,
                Some(cluster.range()),
                "each tab character needs a declared stop on its mandatory-delimited line",
            ));
        }
        if mandatory
            .next_if(|opportunity| opportunity.offset() == cluster.range().end)
            .is_some()
        {
            available = stops.iter();
        }
    }
    Ok(())
}

fn blocked_break_boundaries(text: &ShapedText, constructs: &[Construct]) -> Vec<bool> {
    let mut indivisible = Vec::new();
    let mut formulae = Vec::new();
    for construct in constructs {
        match construct.structure() {
            ConstructKind::TateChuYoko(range)
            | ConstructKind::Jidori { range, .. }
            | ConstructKind::ReferenceMark { range, .. }
            | ConstructKind::Script { range, .. } => {
                indivisible.extend(cluster_span(text, range));
            },
            ConstructKind::Ruby(ruby) => indivisible.extend(
                ruby.runs()
                    .iter()
                    .filter_map(|run| cluster_span(text, &run.base())),
            ),
            ConstructKind::Formula(range) => formulae.extend(cluster_span(text, range)),
            ConstructKind::Emphasis { .. }
            | ConstructKind::Warichu(_)
            | ConstructKind::Furiwake { .. } => {},
        }
    }
    let boundary_count = text.clusters().len();
    let inside_indivisible = boundaries_strictly_inside(boundary_count, indivisible);
    let inside_formula = boundaries_strictly_inside(boundary_count, formulae);
    inside_indivisible
        .iter()
        .zip(&inside_formula)
        .enumerate()
        .map(|(boundary, (&held, &in_formula))| {
            held || (in_formula && !boundary_touches_math_token(text, boundary))
        })
        .collect()
}

fn boundaries_strictly_inside(boundary_count: usize, mut spans: Vec<(usize, usize)>) -> Vec<bool> {
    spans.sort_unstable();
    let mut inside = vec![false; boundary_count];
    let mut reached = 0_usize;
    for (start, end) in spans {
        let first = start.max(reached);
        for boundary in (first..end).skip(usize::from(first == start)) {
            if let Some(flag) = inside.get_mut(boundary) {
                *flag = true;
            }
        }
        reached = reached.max(end);
    }
    inside
}

fn boundary_touches_math_token(text: &ShapedText, boundary: usize) -> bool {
    boundary
        .checked_sub(1)
        .and_then(|ordinal| text.clusters().get(ordinal))
        .and_then(|cluster| single_cluster_character(text, cluster))
        .is_some_and(is_math_token)
        || text
            .clusters()
            .get(boundary)
            .and_then(|cluster| single_cluster_character(text, cluster))
            .is_some_and(is_math_token)
}

fn single_cluster_character(text: &ShapedText, cluster: &crate::Cluster) -> Option<char> {
    let mut characters = text.source().get(cluster.range())?.chars();
    let character = characters.next()?;
    characters.next().is_none().then_some(character)
}

fn refuse_breaks_inside_constructs(
    text: &ShapedText,
    blocked: &[bool],
    breaks: &[Break],
) -> Result<(), InputError> {
    let refused = breaks.iter().find(|opportunity| {
        text.cluster_ordinal(opportunity.offset)
            .and_then(|boundary| blocked.get(boundary))
            .copied()
            .unwrap_or(false)
    });
    refused.map_or(Ok(()), |opportunity| {
        Err(InputError::new(
            InputErrorCode::BreakInsideConstruct,
            Some(opportunity.offset..opportunity.offset),
            "this inline structure is indivisible at the requested break",
        ))
    })
}"#;

fn script_placement(tree: &Tree, model: &Definitions) -> Result<(), Error> {
    let protocol = required(
        tree,
        "crates/jlreq-conformance/src/sample_engine/protocol.rs",
    )?;
    let placement = required(tree, "crates/jlreq-core/src/pipeline/placement.rs")?;
    tree.primitives(placement, SCRIPT_EDGES)?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/limits.rs")?,
        COMPOSITION_LIMITS,
    )?;
    for (side, below) in [("Subscript", "true"), ("Superscript", "false")] {
        if tree
            .primitives(protocol, &SCRIPT_INPUT.replace("SIDE", side))
            .is_ok()
        {
            return model.check(&SCRIPT_POSITION.replace("BELOW", below));
        }
    }
    Err(Error::Unsupported("measured script position"))
}

const SCRIPT_POSITION: &str = r#"def scriptName (below : Bool) : String :=
  if below then "subscript" else "superscript"

def scriptPosition (document script : Bool) (field : Option JsonDatum) : Option Bool :=
  match field with
  | none => some false
  | some value =>
    if document && script then
      match (match value with | .text chars => some (String.ofList chars) | _ => none) with
      | some "subscript" => some BELOW
      | some "superscript" => some false
      | _ => none
    else none

def scriptOffset (vertical below : Bool) (body mark : Nat) : Int :=
  if below then (if vertical then -(body : Int) else body)
  else if vertical then mark else -(mark : Int)

def scriptOrigin (vertical below : Bool) (start : Int) (before body mark : Nat) : Int :=
  start + (if vertical then -(before : Int) else before) + scriptOffset vertical below body mark"#;

const SCRIPT_EDGES: &str = r"/// Where an annotation cluster of `size` stands beside the body, as an offset from the line's block origin: just before the body's block-start edge.
const fn attachment_block(paragraph: &Paragraph, size: Size) -> BlockOffset {
    match paragraph.writing_mode {
        WritingMode::HorizontalTb => BlockOffset::zero().retreated_by(size.block()),
        WritingMode::VerticalRl => BlockOffset::zero().advanced_by(size.block()),
    }
}

/// The block position mirroring [`attachment_block`] to the opposite side of the line's own text extent, used by subscript placement, as an offset from the line's block origin.
///
/// `line.block_extent` is still the body's own extent here, as the placement loop left it, because the annotations' room is added to it only after every annotation is placed.
const fn mirrored_attachment_block(paragraph: &Paragraph, line: &Line) -> BlockOffset {
    match paragraph.writing_mode {
        WritingMode::HorizontalTb => BlockOffset::zero().advanced_by(line.block_extent),
        WritingMode::VerticalRl => BlockOffset::zero().retreated_by(line.block_extent),
    }
}";

const COMPOSITION_LIMITS: &str = r#"
pub(crate) fn charged_search_transitions(
    observed: usize,
    amount: usize,
    limit: usize,
) -> Result<usize, ComposeError> {
    let next = observed.checked_add(amount).ok_or_else(|| {
        ComposeError::new(CompositionResource::SearchTransitions, limit, usize::MAX)
    })?;
    if next > limit {
        return Err(ComposeError::new(
            CompositionResource::SearchTransitions,
            limit,
            next,
        ));
    }
    Ok(next)
}

impl CompositionResource {
    const fn error_code(self) -> &'static str {
        match self {
            Self::Clusters => "compose.cluster-limit",
            Self::BreakCandidates => "compose.break-candidate-limit",
            Self::Constructs => "compose.construct-limit",
            Self::TabStops => "compose.tab-stop-limit",
            Self::SearchTransitions => "compose.transition-limit",
        }
    }
}

impl ComposeError {
    pub(crate) const fn new(resource: CompositionResource, limit: usize, observed: usize) -> Self {
        Self::ResourceLimit {
            resource,
            limit,
            observed,
        }
    }

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ResourceLimit { resource, .. } => resource.error_code(),
            Self::Invariant(_) => "compose.invariant",
        }
    }

    #[must_use]
    pub const fn resource_limit(self) -> Option<(CompositionResource, usize, usize)> {
        match self {
            Self::ResourceLimit {
                resource,
                limit,
                observed,
            } => Some((resource, limit, observed)),
            Self::Invariant(_) => None,
        }
    }
}

impl CompositionLimits {
    /// The default maximum number of shaped clusters.
    pub const DEFAULT_MAX_CLUSTERS: usize = 65_536;
    /// The default maximum number of break candidates.
    pub const DEFAULT_MAX_BREAK_CANDIDATES: usize = 65_536;
    /// The default maximum number of inline constructs.
    pub const DEFAULT_MAX_CONSTRUCTS: usize = 4_096;
    /// The default maximum number of tab stops.
    pub const DEFAULT_MAX_TAB_STOPS: usize = 4_096;
    /// The default maximum number of search transitions and special inspections.
    pub const DEFAULT_MAX_SEARCH_TRANSITIONS: usize = 8_000_000;

    /// The release defaults as a value usable in constants.
    pub const DEFAULT: Self = Self {
        clusters: Self::DEFAULT_MAX_CLUSTERS,
        break_candidates: Self::DEFAULT_MAX_BREAK_CANDIDATES,
        constructs: Self::DEFAULT_MAX_CONSTRUCTS,
        tab_stops: Self::DEFAULT_MAX_TAB_STOPS,
        search_transitions: Self::DEFAULT_MAX_SEARCH_TRANSITIONS,
    };

    #[must_use]
    pub const fn max_constructs(self) -> usize {
        self.constructs
    }

    #[must_use]
    pub const fn max_tab_stops(self) -> usize {
        self.tab_stops
    }

    #[must_use]
    pub const fn max_search_transitions(self) -> usize {
        self.search_transitions
    }

    pub fn charge_search_transitions(
        self,
        observed: usize,
        amount: usize,
    ) -> Result<usize, ComposeError> {
        charged_search_transitions(observed, amount, self.search_transitions)
    }
}
"#;

const SCRIPT_INPUT: &str = r#"/// Only a break inside a construct turns a builder error into an in-band refusal.
pub(crate) const IN_BAND_REFUSALS: [&str; 1] = ["input.break-inside-construct"];

/// What the builder's input error makes of a request: an in-band refusal when the protocol carries its code and it names a range, and an invalid request otherwise.
fn unanswered(error: &jlreq_core::InputError) -> Unanswered {
    match error.range() {
        Some(range) if IN_BAND_REFUSALS.contains(&error.code().as_str()) => Unanswered::Refused {
            code: error.code().as_str(),
            range,
        },
        Some(_) | None => Unanswered::Invalid(render_input_error(error).into()),
    }
}

/// The `refusal` response the protocol answers an in-band refusal with.
pub(crate) fn refusal_json(code: &str, range: &std::ops::Range<usize>) -> Value {
    json!({"refusal": {"code": code, "range": [range.start, range.end]}})
}

fn render_input_error(error: &jlreq_core::InputError) -> String {
    format!("{}: {}", error.code(), error.message())
}

const fn paragraph_limit(constructs: usize, tab_stops: usize) -> Option<&'static str> {
    if constructs > CompositionLimits::DEFAULT_MAX_CONSTRUCTS {
        Some("compose.construct-limit")
    } else if tab_stops > CompositionLimits::DEFAULT_MAX_TAB_STOPS {
        Some("compose.tab-stop-limit")
    } else {
        None
    }
}

fn admit_paragraph(paragraph: Paragraph) -> Result<Paragraph, Unanswered> {
    if let Some(code) = paragraph_limit(paragraph.constructs().len(), paragraph.tab_stops().len()) {
        return Err(Unanswered::Refused {
            code,
            range: 0..paragraph.text().source().len(),
        });
    }
    Ok(paragraph)
}

/// Read a request into the paragraph and style it states, or say why it is answered with no layout.
///
/// The paragraph is built last, after the style is read, so a request whose style is invalid is invalid whatever else it states, and the builder's own refusal of a break inside a construct comes after every other check it makes.
pub(crate) fn parse_request(value: &Value) -> Result<(Paragraph, Style), Unanswered> {
    let request = object(value, "request")?;
    let text = parse_shaped_text(value)?;
    let line_extent = integer(request, "line_extent")?;
    let mut builder = Paragraph::builder(text, InlineExtent::from_units(line_extent));

    if let Some(values) = request.get("breaks") {
        let mut breaks = Vec::new();
        for element in array(values, "breaks")? {
            let entry = object(element, "break")?;
            let offset = usize_integer(entry, "offset")?;
            let opportunity = match string(entry, "kind")? {
                "allowed" => Break::allowed(offset),
                "mandatory" => Break::mandatory(offset),
                "discretionary" => Break::discretionary(offset),
                other => return Err(format!("unknown break kind {other:?}").into()),
            };
            breaks.push(opportunity);
        }
        builder = builder.breaks(breaks);
    }
    if let Some(values) = request.get("constructs") {
        let mut constructs = Vec::new();
        for element in array(values, "constructs")? {
            constructs.push(parse_construct(element)?);
        }
        builder = builder.constructs(constructs);
    }
    if let Some(values) = request.get("tab_stops") {
        let mut stops = Vec::new();
        for element in array(values, "tab_stops")? {
            let stop = object(element, "tab stop")?;
            let alignment = match string(stop, "alignment")? {
                "start" => TabAlignment::Start,
                "center" => TabAlignment::Center,
                "end" => TabAlignment::End,
                "character" => {
                    let character = one_char(string(stop, "character")?, "tab character")?;
                    TabAlignment::Character(character)
                },
                other => return Err(format!("unknown tab alignment {other:?}").into()),
            };
            let position = InlineExtent::from_units(integer(stop, "position")?);
            let tab_stop =
                TabStop::new(position, alignment).map_err(|error| render_input_error(&error))?;
            stops.push(tab_stop);
        }
        builder = builder.tab_stops(stops);
    }
    if request.contains_key("first_line_indent") {
        builder = builder.first_line_indent(InlineExtent::from_units(integer(
            request,
            "first_line_indent",
        )?));
    }
    if request.contains_key("alignment") {
        builder = builder.alignment(match string(request, "alignment")? {
            "start" => Alignment::Start,
            "center" => Alignment::Center,
            "end" => Alignment::End,
            "justify" => Alignment::Justify,
            other => return Err(format!("unknown alignment {other:?}").into()),
        });
    }
    if request.contains_key("widow_minimum_clusters") {
        let count = u16_integer(request, "widow_minimum_clusters")?;
        builder = builder.widow(Widow::MinimumClusters(count));
    }
    if request.contains_key("writing_mode") {
        builder = builder.writing_mode(parse_writing_mode(string(request, "writing_mode")?)?);
    }
    let style = request
        .get("style")
        .map_or_else(|| Ok(Style::default()), parse_style)?;
    let paragraph = builder.build().map_err(|error| unanswered(&error))?;
    Ok((admit_paragraph(paragraph)?, style))
}

fn script_position(entry: &Map<String, Value>) -> Result<ScriptPosition, RequestError> {
    let field = entry
        .get("position")
        .map(|side| side.as_str().ok_or("script position must be a string"))
        .transpose()?;
    script_side(field).map_err(|InvalidScriptPosition| RequestError::from("invalid script position"))
}

struct InvalidScriptPosition;

fn script_side(side: Option<&str>) -> Result<ScriptPosition, InvalidScriptPosition> {
    match side {
        None => Ok(ScriptPosition::Superscript),
        Some(value) => match value {
            "superscript" => Ok(ScriptPosition::Superscript),
            "subscript" => Ok(ScriptPosition::SIDE),
            _ => Err(InvalidScriptPosition),
        },
    }
}

fn parse_construct(value: &Value) -> Result<Construct, RequestError> {
    let entry = object(value, "construct")?;
    let kind = string(entry, "kind")?;
    let range = || {
        parse_range(
            entry
                .get("range")
                .ok_or_else(|| "construct range is required".to_owned())?,
        )
    };
    match kind {
        "ruby" => {
            let base = range()?;
            let ruby_kind = match string(entry, "ruby_kind")? {
                "mono" => RubyKind::Mono,
                "group" => RubyKind::Group,
                "jukugo" => RubyKind::Jukugo,
                other => return Err(format!("unknown ruby kind {other:?}").into()),
            };
            let annotation = parse_shaped_text(
                entry
                    .get("annotation")
                    .ok_or_else(|| "ruby annotation is required".to_owned())?,
            )?;
            let mut runs = Vec::new();
            for element in array(
                entry
                    .get("runs")
                    .ok_or_else(|| "ruby runs are required".to_owned())?,
                "ruby runs",
            )? {
                let run = object(element, "ruby run")?;
                runs.push(RubyRun::new(
                    parse_range(
                        run.get("base")
                            .ok_or_else(|| "ruby run base is required".to_owned())?,
                    )?,
                    parse_range(
                        run.get("annotation")
                            .ok_or_else(|| "ruby run annotation is required".to_owned())?,
                    )?,
                ));
            }
            let ruby = Ruby::new(ruby_kind, base, annotation, runs)
                .map_err(|error| render_input_error(&error))?;
            Ok(Construct::ruby(ruby))
        },
        "tate-chu-yoko" => Ok(Construct::tate_chu_yoko(range()?)),
        "emphasis-dots" => Ok(Construct::emphasis_dots(
            range()?,
            one_char(string(entry, "mark")?, "emphasis mark")?,
        )),
        "warichu" => Ok(Construct::warichu(range()?)),
        "furiwake" => Ok(Construct::furiwake(
            range()?,
            u16_integer(entry, "columns")?,
            BlockExtent::from_units(integer(entry, "line_gap")?),
        )),
        "jidori" => Ok(Construct::jidori(range()?, u16_integer(entry, "cells")?)),
        "reference-mark" => Ok(Construct::reference_mark(
            range()?,
            parse_shaped_text(
                entry
                    .get("annotation")
                    .ok_or_else(|| "reference-mark annotation is required".to_owned())?,
            )?,
        )),
        "script" => Ok(Construct::script_at(
            range()?,
            parse_shaped_text(
                entry
                    .get("annotation")
                    .ok_or_else(|| "script annotation is required".to_owned())?,
            )?,
            script_position(entry)?,
        )),
        "formula" => Ok(Construct::formula(range()?)),
        other => Err(format!("unknown construct kind {other:?}").into()),
    }
}

pub(crate) fn string<'a>(
    object: &'a Map<String, Value>,
    name: &str,
) -> Result<&'a str, RequestError> {
    Ok(object
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{name} must be a string"))?)
}"#;

const RUBY_RANGES: &str = r#"def spanBoundary (reader : SavedReader) (chars : List Char) (atByte : Nat) : Bool :=
  let source := String.ofList chars
  match reader with
  | .haskell => (haskellEdges chars).contains atByte
  | .ocaml => ocamlBoundary source atByte
  | .racket => racketBoundary source atByte
  | .rust | .spec => rustBoundary source atByte

def rubyInterval (reader : SavedReader) (chars : List Char) (lo hi start stop : Nat) : Bool :=
  nativeBounds reader (String.ofList chars).utf8ByteSize start stop &&
    decide (lo START start ∧ start < stop ∧ stop ≤ hi) &&
    spanBoundary reader chars start && spanBoundary reader chars stop

def rubySlice (reader : SavedReader) (chars : List Char) (lo hi : Nat) : SavedCheck
  | .array [.number a,.number b] =>
      decide (0 ≤ a ∧ 0 ≤ b) && rubyInterval reader chars lo hi a.toNat b.toNat
  | _ => false

def rubyRunFields (reader : SavedReader) (source annotation : List Char) (lo hi : Nat) (item : JsonDatum) : Bool :=
  closedInput ["base","annotation"] item &&
    rubySlice reader source lo hi (noteField "base" item) &&
    rubySlice reader annotation 0 (String.ofList annotation).utf8ByteSize (noteField "annotation" item)

def rubyRunArray (reader : SavedReader) (source annotation : List Char) (lo hi : Nat) : SavedCheck
  | .array items => items.all (rubyRunFields reader source annotation lo hi)
  | _ => false"#;

const ANNOTATION_FIELDS: &str = r#"def annotationFields (reader : SavedReader) (annotation : JsonDatum) : Bool :=
  closedInput ["source","size","frame","clusters"] annotation &&
    (ruleString (noteField "source" annotation)).isSome &&
    savedSize reader (noteField "size" annotation) &&
    savedFrame reader (noteField "frame" annotation) &&
    inputClusters reader (inputChars annotation) (noteField "clusters" annotation)

def annotationClusters (annotation : JsonDatum) : JsonDatum :=
  noteField "clusters" annotation

def emptyAnnotation : JsonDatum :=
  .object [("source".toList,.text []),("size".toList,.object [("inline".toList,.number 4),
      ("block".toList,.number 4)]),("frame".toList,.text "full-em".toList),("clusters".toList,.array [])]"#;

const CONSTRUCT_FIELDS: &str = r#"def constructCount (reader : SavedReader) : SavedCheck
  | .number n => checkedMinimum reader n
  | _ => false

def inputScalar (reader : SavedReader) : SavedCheck :=
  match reader with
  | .ocaml => ocamlMark
  | _ => savedScalar

def constructSide (reader : SavedReader) (document script : Bool) (position : Option JsonDatum) : Option Bool :=
  let permitted := document && script
  match reader with
  | .rust | .spec => scriptPosition document script position
  | .racket =>
    if !permitted && position.isSome then none
    else
      let field := (position.map ruleString).getD (some "superscript")
      if field == some "superscript" || field == some "subscript" then some (field == some "subscript") else none
  | .ocaml | .haskell =>
    match position with
    | none => some false
    | some value =>
      if permitted then
        match ruleString value with
        | some "superscript" => some false
        | some "subscript" => some true
        | _ => none
      else none

def rubyFields (reader : SavedReader) (source : List Char) (value : JsonDatum) : Bool :=
  let base := noteInterval value
  let annotation := noteField "annotation" value
  closedInput ["kind","range","ruby_kind","annotation","runs"] value &&
    savedChoice ["mono","group","jukugo"] (noteField "ruby_kind" value) &&
    annotationFields reader annotation &&
    rubyRunArray reader source (inputChars annotation) base.1 base.2 (noteField "runs" value)

def constructPayload (reader : SavedReader) (document : Bool) (source : List Char) (value : JsonDatum) :
    Option String → Bool
  | some "ruby" => rubyFields reader source value
  | some "tate-chu-yoko" | some "warichu" | some "formula" => closedInput ["kind","range"] value
  | some "emphasis-dots" =>
    closedInput ["kind","range","mark"] value && inputScalar reader (noteField "mark" value)
  | some "jidori" =>
    closedInput ["kind","range","cells"] value && constructCount reader (noteField "cells" value)
  | some "furiwake" =>
    closedInput ["kind","range","columns","line_gap"] value &&
    constructCount reader (noteField "columns" value) && savedMeasure reader .extent (noteField "line_gap" value)
  | some "reference-mark" =>
    closedInput ["kind","range","annotation"] value && annotationFields reader (noteField "annotation" value)
  | some "script" =>
    closedInput ["kind","range","annotation","position"] value &&
    (constructSide reader document true (noteMember "position" value)).isSome &&
    annotationFields reader (noteField "annotation" value)
  | _ => false

def constructFields (reader : SavedReader) (document : Bool) (source : List Char) (value : JsonDatum) : Bool :=
  rubySlice reader source 0 (String.ofList source).utf8ByteSize (noteField "range" value) &&
    constructPayload reader document source value (ruleString (noteField "kind" value))

def constructArray (reader : SavedReader) (document : Bool) (source : List Char) : SavedCheck
  | .array items => items.all (constructFields reader document source)
  | _ => false"#;

const OPTION_FIELDS: &str = r#"def breakOffset (reader : SavedReader) (chars : List Char) : SavedCheck
  | .number n =>
    let size := (String.ofList chars).utf8ByteSize
    let atByte := n.toNat
    nativeBounds reader size 0 atByte && decide (0 < n ∧ atByte < size) && spanBoundary reader chars atByte
  | _ => false

def breakFields (reader : SavedReader) (chars : List Char) (entry : JsonDatum) : Bool :=
  closedInput ["offset","kind"] entry &&
    savedChoice ["allowed","mandatory","discretionary"] (noteField "kind" entry) &&
    breakOffset reader chars (noteField "offset" entry)

def stopCharacter (reader : SavedReader) (alignment : Option String) (mark : Option JsonDatum) : Bool :=
  match reader with
  | .rust | .ocaml =>
    match alignment,mark with
    | some "character",some value => inputScalar reader value
    | some "character",none => false
    | _,some _ => false
    | _,none => true
  | .haskell | .racket | .spec =>
    if alignment == some "character" then mark.any (inputScalar reader) else mark.isNone

def stopFields (reader : SavedReader) (item : JsonDatum) : Bool :=
  closedInput ["position","alignment","character"] item &&
    savedMeasure reader .dimension (noteField "position" item) &&
    savedChoice ["start","center","end","character"] (noteField "alignment" item) &&
    stopCharacter reader (ruleString (noteField "alignment" item)) (noteMember "character" item)

def indentField (reader : SavedReader) (width : Nat) : SavedCheck
  | .number n =>
    match reader with
    | .racket => savedMeasure reader .coordinate (.number n) && decide (0 ≤ n ∧ n ≤ (width : Int) - 1)
    | _ => savedMeasure reader .extent (.number n) && decide (n < (width : Int))
  | _ => false

def styleField (accepts : SavedCheck) : SavedCheck
  | value@(.text _) | value@(.object _) => accepts value
  | _ => false

def optionMessage (value : JsonDatum) : Nat → String
  | 0 => "invalid breaks"
  | 1 => "invalid constructs"
  | 2 => "invalid tab_stops"
  | 3 => "invalid first_line_indent"
  | 4 => "invalid alignment"
  | 5 => "invalid widow_minimum_clusters"
  | 6 => if (ruleString (noteField "writing_mode" value)).isSome then "invalid writing_mode"
         else "writing_mode must be a string"
  | _ => "invalid style"

def optionChecks (reader : SavedReader) (document : Bool) (style : SavedCheck) (value : JsonDatum) : List Bool :=
  let chars := inputChars value
  [inputOverride (savedItems (breakFields reader chars)) value "breaks",
   inputOverride (constructArray reader document chars) value "constructs",
   inputOverride (savedItems (stopFields reader)) value "tab_stops",
   inputOverride (indentField reader (noteNumber "line_extent" value)) value "first_line_indent",
   inputOverride (savedChoice ["start","center","end","justify"]) value "alignment",
   inputOverride (constructCount reader) value "widow_minimum_clusters",
   inputOverride (savedChoice ["horizontal-tb","vertical-rl"]) value "writing_mode",
   inputOverride (styleField style) value "style"]

def optionDomain (value : JsonDatum) : Prop :=
  (String.ofList (inputChars value)).utf8ByteSize ≤ 4194304 ∧ wireDomain (noteField "constructs" value) = true

def optionResult (reader : SavedReader) (style : SavedCheck) (document : Bool) (value : JsonDatum) :
    Except String JsonDatum :=
  match earliest (optionChecks reader document style value) with
  | none => .ok value
  | some index => .error (optionMessage value index)

def paragraphFields (reader : SavedReader) (style : SavedCheck) (document : Bool) : TextCheck :=
  measuredCheck reader (optionResult reader style document)

def optionAnswer (reader : SavedReader) (style : SavedCheck) (next : BlockContent) : FrameContent :=
  blockAnswer reader (paragraphFields reader style true)
    (paragraphChecker (paragraphFields reader style false) next)

def optionRun (reader : SavedReader) (style : SavedCheck) (next : BlockContent) : List (List UInt8) → Transcript :=
  frameRun reader (optionAnswer reader style next)

def optionProbe (style : SavedCheck) : FrameContent :=
  optionAnswer .spec style (fun _ name _ => .inr name)"#;

const KINSOKU_OVERRIDES: &str = r#"def kinsokuDomain (numeral relaxation : Option String) : Prop :=
  (numeral = none ∨ numeral = some "breakable" ∨ numeral = some "unbreakable") ∧
  (relaxation = none ∨ relaxation = some "reclassify" ∨ relaxation = some "matrix")

def compatibleKinsoku (level numeral relaxation : Option String) : Bool :=
  level != some "very-strict" || (numeral == some "unbreakable" && relaxation == some "matrix")

def styleConflict (level numeral relaxation : Option String) : Bool :=
  (level == some "very-strict" && numeral.getD "breakable" == "breakable") ||
  (level == some "very-strict" && relaxation.getD "reclassify" == "reclassify")"#;

pub(super) const QUESTIONS: &str = "spec/derived/questions.tsv";

const QUESTION_COLUMNS: &str = concat!(
    "question\tconstant\taddress\tpermission\tlocale\tpermits\trule\tanswer_rules\tstatements\tpreferred\t",
    "jlreq\tjis_reading\tbook\tmagazine\tnewspaper\texcludes\tevidence",
);

const EXCLUSIONS: &str = concat!(
    "very-strict|kinsoku.grouped_numeral_before_western|breakable|50;",
    "very-strict|kinsoku.relaxation_mechanism|reclassify|50",
);

fn style_literal(value: &syn::Expr) -> Result<String, Error> {
    if let syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Str(text),
        ..
    }) = value
    {
        Ok(text.value())
    } else {
        Err(Error::Unsupported("style literal"))
    }
}

fn style_array(value: &syn::Expr) -> Result<&syn::ExprArray, Error> {
    let syn::Expr::Reference(reference) = value else {
        return Err(Error::Unsupported("style array"));
    };
    let syn::Expr::Array(array) = reference.expr.as_ref() else {
        return Err(Error::Unsupported("style array"));
    };
    Ok(array)
}

fn style_pair(value: &syn::Expr) -> Result<(String, Vec<String>), Error> {
    let syn::Expr::Tuple(pair) = value else {
        return Err(Error::Unsupported("style choice pair"));
    };
    let mut items = pair.elems.iter();
    let (Some(name), Some(values), None) = (items.next(), items.next(), items.next()) else {
        return Err(Error::Unsupported("style choice arity"));
    };
    let choices = style_array(values)?
        .elems
        .iter()
        .map(style_literal)
        .collect::<Result<_, _>>()?;
    Ok((style_literal(name)?, choices))
}

/// Match the actual validator table by key because the reader does a lookup for each override.
fn style_choices(
    production: &str,
) -> Result<std::collections::BTreeMap<String, Vec<String>>, Error> {
    let file = syntax::parse_file(production).map_err(|error| Error::Syntax(error.to_string()))?;
    let table = file
        .items
        .iter()
        .find_map(|item| {
            let syn::Item::Const(item) = item else {
                return None;
            };
            (item.ident == "STYLE_CHOICES").then_some(item.expr.as_ref())
        })
        .ok_or(Error::Unsupported("style choice table"))?;
    let rows = &style_array(table)?.elems;
    let choices: std::collections::BTreeMap<_, _> =
        rows.iter().map(style_pair).collect::<Result<_, _>>()?;
    if rows.len() != 23 || choices.len() != rows.len() {
        return Err(Error::Unsupported("missing or duplicated style question"));
    }
    Ok(choices)
}

/// Generate the field type and enum variant names from the checked column vocabulary.
fn style_type(name: &str) -> Result<String, Error> {
    let mut result = String::new();
    for part in name.split(['-', '_']) {
        let mut letters = part.chars();
        let first = letters
            .next()
            .ok_or(Error::Unsupported("empty style name"))?;
        if !part.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(Error::Unsupported("style identifier"));
        }
        result.push(first.to_ascii_uppercase());
        result.extend(letters.map(|letter| letter.to_ascii_lowercase()));
    }
    Ok(result)
}

struct StyleQuestion<'a> {
    key: &'a str,
    field: String,
    kind: String,
    choices: Vec<(&'a str, String)>,
    profiles: [&'a str; 5],
}

impl StyleQuestion<'_> {
    fn assignment(&self, answer: &str) -> Result<String, Error> {
        let (_, variant) = self
            .choices
            .iter()
            .find(|(name, _)| *name == answer)
            .ok_or(Error::Unsupported("profile variant"))?;
        Ok(format!("{}: {}::{variant},", self.field, self.kind))
    }

    fn setter(&self) -> String {
        let Self { field, kind, .. } = self;
        format!(
            "#[must_use] pub const fn {field}(mut self, value: {kind}) -> Self {{
            self.style.{field} = value;
            self
        }}"
        )
    }

    fn getter(&self) -> String {
        let Self { field, kind, .. } = self;
        format!("#[must_use] pub const fn {field}(self) -> {kind} {{ self.{field} }}")
    }

    fn writer(&self) -> Result<String, Error> {
        let mut arms = String::new();
        for (name, variant) in &self.choices {
            write!(arms, "Self::{variant} => {name:?},")
                .map_err(|error| Error::Syntax(error.to_string()))?;
        }
        Ok(format!(
            "impl {} {{ const fn answer(self) -> &'static str {{ match self {{ {arms} }} }} }}",
            self.kind
        ))
    }

    fn branch(&self) -> Result<String, Error> {
        let Self {
            key,
            field,
            kind,
            choices,
            ..
        } = self;
        let mut entries = String::new();
        for (name, variant) in choices {
            write!(entries, "({name:?}, {kind}::{variant}),")
                .map_err(|error| Error::Syntax(error.to_string()))?;
        }
        let call = format!("builder.{field}(choice(name, setting, &[{entries}],)?)");
        let body = if matches!(
            *key,
            "adjustment.japanese_latin_expansion_ceiling"
                | "classification.grouped_numeral_qualification"
        ) {
            format!("{{ {call} }}")
        } else {
            call
        };
        Ok(format!("{key:?} => {body},"))
    }
}

/// The dispatchers are independent matches, each with a final rejection arm.
fn section_reader(section: &str, questions: &[StyleQuestion<'_>]) -> Result<String, Error> {
    let mut ordered = questions.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|q| q.key == "spacing.sentence_medial_dividing_mark");
    let arms: String = ordered
        .into_iter()
        .filter(|q| {
            q.key
                .split_once('.')
                .is_some_and(|(prefix, _)| prefix == section)
        })
        .map(StyleQuestion::branch)
        .collect::<Result<_, _>>()?;
    Ok(format!(
        r#"fn {section}_setting(
        builder: StyleBuilder, name: &str, setting: &str,
    ) -> Result<StyleBuilder, RequestError> {{
        Ok(match name {{
            {arms}
            other => return Err(format!("unknown style setting {{other:?}}").into()),
        }})
    }}"#
    ))
}

/// Permit a trailing comma only at the end of a parameter list or a projected pair.
fn normalize_style_method(method: &mut syn::ImplItemFn) {
    method.attrs.retain(|attr| !attr.path().is_ident("doc"));
    method.sig.inputs.pop_punct();
    if method.sig.ident != "answers" {
        return;
    }
    let [syn::Stmt::Expr(syn::Expr::Array(values), None)] = method.block.stmts.as_mut_slice()
    else {
        return;
    };
    for value in &mut values.elems {
        let syn::Expr::Tuple(tuple) = value else {
            continue;
        };
        if tuple.elems.len() == 2 {
            tuple.elems.pop_punct();
        }
    }
}

/// Several choice types have separate inherent implementations for classification and serialization.
/// Require a unique block declaring the selected methods, preserving its complete receiver and trait.
fn style_implementation(file: &mut syn::File, expected: &syn::ItemImpl) -> Result<(), Error> {
    let mut found = false;
    for item in &mut file.items {
        let syn::Item::Impl(block) = item else {
            continue;
        };
        if block.self_ty != expected.self_ty || block.trait_ != expected.trait_ {
            continue;
        }
        block.items.retain(|actual| {
            expected.items.iter().any(|wanted| match (actual, wanted) {
                (syn::ImplItem::Fn(a), syn::ImplItem::Fn(b)) => a.sig.ident == b.sig.ident,
                (syn::ImplItem::Const(a), syn::ImplItem::Const(b)) => a.ident == b.ident,
                _ => false,
            })
        });
        if block.items.is_empty() {
            continue;
        }
        for method in &mut block.items {
            if let syn::ImplItem::Fn(method) = method {
                normalize_style_method(method);
            }
        }
        if found || block != expected {
            return Err(Error::Unsupported("style assignment or projection"));
        }
        found = true;
    }
    if !found {
        return Err(Error::Unsupported("missing style implementation"));
    }
    Ok(())
}

fn style_methods(source: &str, grammar: &str) -> Result<(), Error> {
    let parse = |text| syntax::parse_file(text).map_err(|error| Error::Syntax(error.to_string()));
    let mut file = parse(source)?;
    if !file.attrs.iter().all(|attr| attr.path().is_ident("doc")) {
        return Err(Error::Unsupported("style module attributes"));
    }
    for expected in parse(grammar)?.items {
        let syn::Item::Impl(block) = expected else {
            return Err(Error::Unsupported("style method grammar"));
        };
        style_implementation(&mut file, &block)?;
    }
    Ok(())
}

/// The declaration puts the inseparable-kind field before the Latin expansion ceiling.
/// The public projection retains the original order of the questions.
fn typed_styles(tree: &Tree, questions: &mut [StyleQuestion<'_>]) -> Result<(), Error> {
    let mut projection = String::new();
    for question in questions.iter() {
        write!(
            projection,
            "({:?}, self.{}.answer()),",
            question.key, question.field
        )
        .map_err(|error| Error::Syntax(error.to_string()))?;
    }
    let field_order = questions
        .iter()
        .map(|q| q.field.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    if field_order.len() != questions.len() {
        return Err(Error::Unsupported("duplicate style field"));
    }
    let position = |key| {
        questions
            .iter()
            .position(|q| q.key == key)
            .ok_or(Error::Unsupported("missing style field"))
    };
    let latin = position("adjustment.japanese_latin_expansion_ceiling")?;
    let inseparable = position("spacing.inseparable_kind")?;
    questions.swap(latin, inseparable);
    let protocol = required(
        tree,
        "crates/jlreq-conformance/src/sample_engine/protocol.rs",
    )?;
    let mut expected = STYLE_DISPATCH.to_owned();
    for section in ["kinsoku", "spacing", "ruby", "adjustment", "classification"] {
        expected.push_str(&section_reader(section, questions)?);
    }
    tree.primitives(protocol, &expected)?;
    let mut grammar = STYLE_BUILDERS.replace("PROJECTION", &projection);
    for (index, label) in [
        "DEFAULT_FIELDS",
        "JIS_READING_FIELDS",
        "BOOK_FIELDS",
        "MAGAZINE_FIELDS",
        "NEWSPAPER_FIELDS",
    ]
    .into_iter()
    .enumerate()
    {
        let mut assignments = String::new();
        for question in questions.iter() {
            let [default, ..] = question.profiles;
            let value = question
                .profiles
                .get(index)
                .ok_or(Error::Unsupported("profile column"))?;
            if index == 0 || *value != default {
                assignments.push_str(&question.assignment(value)?);
            }
        }
        grammar = grammar.replace(label, &assignments);
    }
    let getters: String = questions.iter().map(StyleQuestion::getter).collect();
    let setters: String = questions.iter().map(StyleQuestion::setter).collect();
    let variants: String = questions
        .iter()
        .map(StyleQuestion::writer)
        .collect::<Result<_, _>>()?;
    let mut core = grammar
        .replace("GETTERS", &getters)
        .replace("SETTERS", &setters);
    core.push_str(&variants);
    style_methods(required(tree, "crates/jlreq-core/src/style.rs")?, &core)
}

const STYLE_DISPATCH: &str = r#"use jlreq_core::{
    Alignment, BlockExtent, Break, Cluster, ClusterRole, CompositionLimits, Construct,
    CoordinateTransform, Frame, InlineExtent, Paragraph, Ruby, RubyKind, RubyRun, ScriptPosition,
    ShapedText, Size, Style, TabAlignment, TabStop, Widow, WritingMode,
    style::{
        AdjustmentPreference, AmbiguousContext, ExpansionOrder, GroupRubyDistribution,
        GroupedNumeralBeforeWestern, GroupedNumeralQualification, HangingPunctuation,
        InseparableKind, IterationMarkAtLineHead, JapaneseLatinExpansionCeiling, JukugoRubyLayout,
        KinsokuLevel, LineEndFullStopComma, LineEndPunctuation, LineHeadOpeningBracket,
        ReductionTable, RelaxationMechanism, Remainder, RubyAlignment, RubyOverhangIndent,
        RubyOverhangKana, SentenceMedialDividingMark, StyleBuilder, UnlistedCodePoint,
    },
};
use serde_json::{Map, Value, json};

pub(crate) fn parse_style(value: &Value) -> Result<Style, RequestError> {
    if let Some(profile) = value.as_str() {
        return profile_style(profile);
    }
    let settings = object(value, "style")?;
    let mut builder = if settings.contains_key("profile") {
        profile_style(string(settings, "profile")?)?.to_builder()
    } else {
        Style::builder()
    };

    for (name, setting_value) in settings {
        if name == "profile" {
            continue;
        }
        let setting = setting_value
            .as_str()
            .ok_or_else(|| format!("style setting {name:?} must be a string"))?;
        builder = apply_style_setting(builder, name, setting)?;
    }
    Ok(builder.build().map_err(render_style_error)?)
}

fn apply_style_setting(
    builder: StyleBuilder,
    name: &str,
    setting: &str,
) -> Result<StyleBuilder, RequestError> {
    match name.split_once('.').map(|(section, _)| section) {
        Some("kinsoku") => kinsoku_setting(builder, name, setting),
        Some("adjustment") => adjustment_setting(builder, name, setting),
        Some("spacing") => spacing_setting(builder, name, setting),
        Some("ruby") => ruby_setting(builder, name, setting),
        Some("classification") => classification_setting(builder, name, setting),
        Some(_) | None => Err(format!("unknown style setting {name:?}").into()),
    }
}

pub(crate) fn profile_style(profile: &str) -> Result<Style, RequestError> {
    match profile {
        "jlreq-2020" => Ok(Style::jlreq_2020()),
        "book-2020" => Ok(Style::book_2020()),
        "magazine-2020" => Ok(Style::magazine_2020()),
        "newspaper-2020" => Ok(Style::newspaper_2020()),
        "jis-reading-2020" => Ok(Style::jis_reading_2020()),
        other => Err(format!("unknown style profile {other:?}").into()),
    }
}

fn choice<T: Copy>(name: &str, value: &str, choices: &[(&str, T)]) -> Result<T, RequestError> {
    Ok(choices
        .iter()
        .find_map(|(candidate, choice)| (*candidate == value).then_some(*choice))
        .ok_or_else(|| format!("unknown value {value:?} for style setting {name:?}"))?)
}"#;

const STYLE_BUILDERS: &str = r#"impl Style {
    const JLREQ_2020: Self = Self { DEFAULT_FIELDS };

    #[must_use]
    pub const fn jlreq_2020() -> Self {
        Self::JLREQ_2020
    }

    #[must_use]
    pub const fn book_2020() -> Self {
        Self {
            BOOK_FIELDS
            ..Self::JLREQ_2020
        }
    }

    #[must_use]
    pub const fn magazine_2020() -> Self {
        Self {
            MAGAZINE_FIELDS
            ..Self::JLREQ_2020
        }
    }

    #[must_use]
    pub const fn newspaper_2020() -> Self {
        Self {
            NEWSPAPER_FIELDS
            ..Self::JLREQ_2020
        }
    }

    #[must_use]
    pub const fn jis_reading_2020() -> Self {
        Self {
            JIS_READING_FIELDS
            ..Self::JLREQ_2020
        }
    }

    #[must_use]
    pub const fn answers(&self) -> [(&'static str, &'static str); Self::QUESTIONS] {
        [PROJECTION]
    }

    #[must_use]
    pub const fn builder() -> StyleBuilder {
        StyleBuilder {
            style: Self::JLREQ_2020,
        }
    }

    #[must_use]
    pub const fn to_builder(self) -> StyleBuilder {
        StyleBuilder { style: self }
    }

    GETTERS
}

impl Default for Style {
    fn default() -> Self {
        Self::jlreq_2020()
    }
}

impl StyleBuilder {
    SETTERS

    pub fn build(self) -> Result<Style, StyleError> {
        if self.style.kinsoku_level == KinsokuLevel::VeryStrict
            && self.style.grouped_numeral_before_western == GroupedNumeralBeforeWestern::Breakable
        {
            return Err(StyleError {
                code: "style.very-strict-grouped-numeral",
                message: "very-strict kinsoku excludes a breakable grouped-numeral boundary",
            });
        }
        if self.style.kinsoku_level == KinsokuLevel::VeryStrict
            && self.style.relaxation_mechanism == RelaxationMechanism::Reclassify
        {
            return Err(StyleError {
                code: "style.very-strict-relaxation",
                message: "very-strict kinsoku excludes the reclassification relaxation",
            });
        }
        Ok(self.style)
    }
}"#;

/// Derive the Lean list from the named columns and require all five defaults to be legal answers.
fn profile_rows(tree: &Tree, paragraph: &Definitions, production: &str) -> Result<(), Error> {
    let mut choices = style_choices(production)?;
    let mut records = required(tree, QUESTIONS)?
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    if records.next() != Some(QUESTION_COLUMNS) {
        return Err(Error::Unsupported("profile columns"));
    }
    let mut questions = Vec::new();
    let mut rows = Vec::new();
    for record in records {
        let columns: Vec<_> = record.split('\t').collect();
        let [
            key,
            constant,
            _,
            _,
            _,
            values,
            _,
            _,
            _,
            _,
            standard,
            jis,
            book,
            magazine,
            newspaper,
            excluded,
            _,
        ] = columns.as_slice()
        else {
            return Err(Error::Unsupported("style question columns"));
        };
        let allowed: Vec<_> = values.split(' ').collect();
        let profiles = [standard, jis, book, magazine, newspaper];
        let expected = if *key == "kinsoku.level" {
            EXCLUSIONS
        } else {
            ""
        };
        let answers = choices
            .remove(*key)
            .ok_or(Error::Unsupported("unknown or repeated style key"))?;
        if answers != allowed
            || *excluded != expected
            || !profiles.iter().all(|answer| allowed.contains(answer))
        {
            return Err(Error::Mismatch((*key).to_owned()));
        }
        rows.push(format!("({key:?}, {allowed:?}, {profiles:?})"));
        let variants = allowed
            .into_iter()
            .map(|name| Ok((name, style_type(name)?)))
            .collect::<Result<_, Error>>()?;
        questions.push(StyleQuestion {
            key,
            field: constant.to_ascii_lowercase(),
            kind: style_type(constant)?,
            choices: variants,
            profiles: profiles.map(|value| *value),
        });
    }
    if !choices.is_empty() {
        return Err(Error::Unsupported("unread style question"));
    }
    typed_styles(tree, &mut questions)?;
    paragraph.check(&format!(
        "def styleRows : List (String × List String × List String) :=\n  [{}]",
        rows.join(",\n   ")
    ))
}

const STYLE_INPUT: &str = r#"def styleProfiles : List String :=
  ["jlreq-2020","jis-reading-2020","book-2020","magazine-2020","newspaper-2020"]

def styleChoices (key : String) : List String :=
  if key == "profile" then styleProfiles
  else ((styleRows.lookup key).map Prod.fst).getD []

def styleEntry (entry : List Char × JsonDatum) : Bool :=
  savedChoice (styleChoices (String.ofList entry.1)) entry.2

def styleAnswer (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  (memberValue key fields).bind ruleString

def kinsokuInputs (fields : List (List Char × JsonDatum)) : Prop :=
  kinsokuDomain (styleAnswer fields "kinsoku.grouped_numeral_before_western")
                (styleAnswer fields "kinsoku.relaxation_mechanism")

def profileAnswer (profile key : String) : Option String :=
  (styleRows.lookup key).bind fun row => row.2[styleProfiles.idxOf profile]?

def exclusionDefaults (profile : String) : Prop :=
  profileAnswer profile "kinsoku.level" ≠ some "very-strict" ∧
  profileAnswer profile "kinsoku.grouped_numeral_before_western" = some "breakable" ∧
  profileAnswer profile "kinsoku.relaxation_mechanism" = some "reclassify"

def foldAnswer (key : String) (initial : Option String) (fields : List (List Char × JsonDatum)) : Option String :=
  fields.foldl (fun prior entry =>
    if entry.1 = key.toList then ruleString entry.2 else prior) initial

def applyAnswer (override initial : Option String) : Option String :=
  match override with
  | some value => some value
  | none => initial

def selectedProfile (fields : List (List Char × JsonDatum)) : String :=
  (styleAnswer fields "profile").getD "jlreq-2020"

def resolvedConflict (answer : String → Option String) : Bool :=
  (answer "kinsoku.level" == some "very-strict" &&
    answer "kinsoku.grouped_numeral_before_western" == some "breakable") ||
  (answer "kinsoku.level" == some "very-strict" &&
    answer "kinsoku.relaxation_mechanism" == some "reclassify")

def resolvedAnswer (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  foldAnswer key (profileAnswer (selectedProfile fields) key) fields

def overrideConflict (fields : List (List Char × JsonDatum)) : Bool :=
  styleConflict (styleAnswer fields "kinsoku.level") (styleAnswer fields "kinsoku.grouped_numeral_before_western")
    (styleAnswer fields "kinsoku.relaxation_mechanism")

def styleName (reader : SavedReader) (name : String) : Bool :=
  styleProfiles.contains name &&
    match reader with
    | .ocaml | .racket => !resolvedConflict (profileAnswer name)
    | .rust | .haskell | .spec => true

def styleObject (reader : SavedReader) (fields : List (List Char × JsonDatum)) : Bool :=
  if (fields.map Prod.fst).Nodup ∧ fields.all styleEntry = true then
    match reader with
    | .rust | .haskell =>
      compatibleKinsoku (styleAnswer fields "kinsoku.level")
        (styleAnswer fields "kinsoku.grouped_numeral_before_western")
        (styleAnswer fields "kinsoku.relaxation_mechanism")
    | .ocaml | .racket => !resolvedConflict (resolvedAnswer fields)
    | .spec => !overrideConflict fields
  else false

def readStyle (reader : SavedReader) : SavedCheck
  | .text chars => styleName reader (String.ofList chars)
  | .object fields => styleObject reader fields
  | _ => false

def styleRun (reader : SavedReader) (next : BlockContent) : List (List UInt8) → Transcript :=
  optionRun reader (readStyle reader) next"#;

const STYLE_VALUES: &str = r#"def styleKeys : List String := styleRows.map Prod.fst

def completeRow (row : String × List String × List String) : Bool :=
  row.2.2.length == styleProfiles.length && row.2.2.all row.2.1.contains

def completeStyles : Prop :=
  styleKeys.length = 23 ∧ styleKeys.Nodup ∧ "profile" ∉ styleKeys ∧
    styleProfiles.Nodup ∧ styleRows.all completeRow = true

def effectiveChoice (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  applyAnswer (styleAnswer fields key) (profileAnswer (selectedProfile fields) key)

def writeSlot (answers : List String) (entry : List Char × JsonDatum) : List String :=
  let key := String.ofList entry.1
  if key == "profile" then answers
  else answers.set (styleKeys.idxOf key) ((ruleString entry.2).getD "")

def indexedAnswers (fields : List (List Char × JsonDatum)) : List String :=
  fields.foldl writeSlot (styleKeys.map fun key => (profileAnswer (selectedProfile fields) key).getD "")

def nativeChoice (reader : SavedReader) (fields : List (List Char × JsonDatum)) (key : String) : Option String :=
  match reader with
  | .spec => effectiveChoice fields key
  | .rust | .racket => resolvedAnswer fields key
  | .haskell => some ((styleAnswer fields key).getD ((profileAnswer (selectedProfile fields) key).getD ""))
  | .ocaml => (indexedAnswers fields)[styleKeys.idxOf key]?

def styleValues (reader : SavedReader) (fields : List (List Char × JsonDatum)) : List (String × String) :=
  styleKeys.map fun key => (key,(nativeChoice reader fields key).getD "")

def suppliedStyle (reader : SavedReader) : Option JsonDatum → Option (List (String × String))
  | none => some (styleValues reader [])
  | some (.text chars) =>
    if styleName reader (String.ofList chars) then some (styleValues reader [("profile".toList,.text chars)]) else none
  | some (.object fields) => if styleObject reader fields then some (styleValues reader fields) else none
  | _ => none

def paragraphStyle (reader : SavedReader) (value : JsonDatum) : Option (List (String × String)) :=
  suppliedStyle reader (noteMember "style" value)

def styleAdmitted (reader : SavedReader) (value : JsonDatum) : Bool :=
  inputOverride (styleField (readStyle reader)) value "style"

def blockStyles (reader : SavedReader) (request : BlockRequest) : List (Option (List (String × String))) :=
  let select := paragraphStyle reader
  match request with
  | .paragraph value => [select value]
  | .document _ _ blocks => blocks.map fun block => select block.text

def assignedRun (reader : SavedReader) (next : StyledContent) : List (List UInt8) → Transcript :=
  styleRun reader fun line id request => next (blockStyles reader request) line id request"#;

const SHAPED_ARGUMENTS: &str = r#"fn parse_shaped_text(value: &Value) -> Result<ShapedText, RequestError> {
    let shaped = object(value, "shaped text")?;
    let source = string(shaped, "source")?;
    let size = parse_size(
        shaped
            .get("size")
            .ok_or_else(|| "size is required".to_owned())?,
    )?;
    let frame = parse_frame(string(shaped, "frame")?)?;
    let mut clusters = Vec::new();
    for element in array(
        shaped
            .get("clusters")
            .ok_or_else(|| "clusters are required".to_owned())?,
        "clusters",
    )? {
        let entry = object(element, "cluster")?;
        let range = parse_range(
            entry
                .get("range")
                .ok_or_else(|| "cluster range is required".to_owned())?,
        )?;
        let mut cluster = Cluster::new(range, InlineExtent::from_units(integer(entry, "advance")?));
        if let Some(cluster_size) = entry.get("size") {
            cluster = cluster.with_size(parse_size(cluster_size)?);
        }
        if entry.contains_key("frame") {
            cluster = cluster.with_frame(parse_frame(string(entry, "frame")?)?);
        }
        if entry.contains_key("role") {
            cluster = cluster.with_role(match string(entry, "role")? {
                "text" => ClusterRole::Text,
                "decimal-point" => ClusterRole::DecimalPoint,
                "digit-group-separator" => ClusterRole::DigitGroupSeparator,
                "sentence-medial" => ClusterRole::SentenceMedial,
                "sentence-terminator" => ClusterRole::SentenceTerminator,
                "grouped-numeral" => ClusterRole::GroupedNumeral,
                "unit-symbol" => ClusterRole::UnitSymbol,
                "quantity-symbol" => ClusterRole::QuantitySymbol,
                "formula" => ClusterRole::Formula,
                "warichu-bracket" => ClusterRole::WarichuBracket,
                other => return Err(format!("unknown cluster role {other:?}").into()),
            });
        }
        clusters.push(cluster);
    }
    Ok(ShapedText::new(source, size, frame, clusters)
        .map_err(|error| render_input_error(&error))?)
}

fn parse_size(value: &Value) -> Result<Size, RequestError> {
    let size = object(value, "size")?;
    Ok(Size::new(
        InlineExtent::from_units(integer(size, "inline")?),
        BlockExtent::from_units(integer(size, "block")?),
    )
    .map_err(|error| render_input_error(&error))?)
}

fn render_input_error(error: &jlreq_core::InputError) -> String {
    format!("{}: {}", error.code(), error.message())
}

fn parse_frame(frame: &str) -> Result<Frame, RequestError> {
    match frame {
        "full-em" => Ok(Frame::FullEm),
        "proportional" => Ok(Frame::Proportional),
        "half-em" => Ok(Frame::HalfEm),
        other => Err(format!("unknown frame {other:?}").into()),
    }
}

fn parse_writing_mode(mode: &str) -> Result<WritingMode, RequestError> {
    match mode {
        "horizontal-tb" => Ok(WritingMode::HorizontalTb),
        "vertical-rl" => Ok(WritingMode::VerticalRl),
        other => Err(format!("unknown writing mode {other:?}").into()),
    }
}

fn parse_range(value: &Value) -> Result<std::ops::Range<usize>, RequestError> {
    let values = array(value, "range")?;
    let [start, end] = values else {
        return Err("a range must contain exactly two offsets".into());
    };
    let start = start
        .as_u64()
        .ok_or_else(|| "range start must be a non-negative integer".to_owned())?;
    let end = end
        .as_u64()
        .ok_or_else(|| "range end must be a non-negative integer".to_owned())?;
    Ok(
        usize::try_from(start).map_err(|error| format!("range start is too large: {error}"))?
            ..usize::try_from(end).map_err(|error| format!("range end is too large: {error}"))?,
    )
}

pub(crate) fn object<'a>(
    value: &'a Value,
    name: &str,
) -> Result<&'a Map<String, Value>, RequestError> {
    Ok(value
        .as_object()
        .ok_or_else(|| format!("{name} must be an object"))?)
}

fn array<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], RequestError> {
    Ok(value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("{name} must be an array"))?)
}

pub(crate) fn string<'a>(
    object: &'a Map<String, Value>,
    name: &str,
) -> Result<&'a str, RequestError> {
    Ok(object
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{name} must be a string"))?)
}

fn integer(object: &Map<String, Value>, name: &str) -> Result<i32, RequestError> {
    let value = object
        .get(name)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("{name} must be an integer"))?;
    to_i32(value, name)
}

fn usize_integer(object: &Map<String, Value>, name: &str) -> Result<usize, RequestError> {
    let value = object
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{name} must be a non-negative integer"))?;
    Ok(usize::try_from(value).map_err(|error| format!("{name} is too large: {error}"))?)
}

fn u16_integer(object: &Map<String, Value>, name: &str) -> Result<u16, RequestError> {
    let value = object
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{name} must be a non-negative integer"))?;
    Ok(u16::try_from(value).map_err(|error| format!("{name} is too large: {error}"))?)
}

fn to_i32(value: i64, name: &str) -> Result<i32, RequestError> {
    Ok(i32::try_from(value).map_err(|error| format!("{name} is outside i32: {error}"))?)
}

fn one_char(value: &str, name: &str) -> Result<char, RequestError> {
    let mut characters = value.chars();
    let character = characters
        .next()
        .ok_or_else(|| format!("{name} is empty"))?;
    if characters.next().is_some() {
        return Err(format!("{name} must contain one Unicode scalar").into());
    }
    Ok(character)
}"#;

const SHAPED_COVERAGE: &str = r#"impl ShapedText {
    pub fn new<S, I>(source: S, size: Size, frame: Frame, clusters: I) -> Result<Self, InputError>
    where
        S: Into<String>,
        I: IntoIterator<Item = Cluster>,
    {
        let source = source.into();
        let clusters: Vec<_> = clusters.into_iter().collect();
        validate_clusters(&source, frame, &clusters)?;
        Ok(Self {
            source,
            size,
            frame,
            clusters,
        })
    }
}

fn validate_clusters(
    source: &str,
    default_frame: Frame,
    clusters: &[Cluster],
) -> Result<(), InputError> {
    validate_cluster_presence(source, clusters)?;

    let source_end = ByteOffset::new(source.len());
    let mut cursor = ByteOffset::new(0);
    for cluster in clusters {
        let range = cluster.range();
        let start = ByteOffset::new(range.start);
        let end = ByteOffset::new(range.end);
        if end.distance_from(start) == 0 || end > source_end {
            return Err(InputError::new(
                InputErrorCode::ClusterOutOfRange,
                Some(range),
                "a cluster range is empty or outside the source",
            ));
        }
        let Some(piece) = source.get(range.clone()) else {
            return Err(InputError::new(
                InputErrorCode::InvalidUtf8Boundary,
                Some(range),
                "a cluster endpoint is not a UTF-8 code-point boundary",
            ));
        };
        match start.cmp(&cursor) {
            core::cmp::Ordering::Less => {
                return Err(InputError::new(
                    InputErrorCode::OverlappingClusters,
                    Some(range),
                    "clusters must cover the source exactly once in source order",
                ));
            },
            core::cmp::Ordering::Greater => {
                return Err(InputError::new(
                    InputErrorCode::UncoveredText,
                    Some(range),
                    "clusters must cover the source exactly once in source order",
                ));
            },
            core::cmp::Ordering::Equal => {},
        }
        if cluster.advance_units() < 0_i32 {
            return Err(InputError::new(
                InputErrorCode::NegativeAdvance,
                Some(range),
                "a shaped advance cannot be negative",
            ));
        }
        if cluster.frame_override().unwrap_or(default_frame) != Frame::Proportional
            && covers_multiple_keys(piece)
        {
            return Err(InputError::new(
                InputErrorCode::ClusterCoversMultipleKeys,
                Some(range),
                "a non-proportional shaped cluster may cover only one Appendix A key",
            ));
        }
        cursor = end;
    }
    if cursor != source_end {
        return Err(InputError::new(
            InputErrorCode::UncoveredText,
            Some(cursor.get()..source_end.get()),
            "clusters must cover the source exactly once",
        ));
    }
    Ok(())
}

fn validate_cluster_presence(source: &str, clusters: &[Cluster]) -> Result<(), InputError> {
    if source.is_empty() && !clusters.is_empty() {
        return Err(InputError::new(
            InputErrorCode::ClusterOutOfRange,
            clusters.first().map(Cluster::range),
            "an empty source cannot contain shaped clusters",
        ));
    }
    if !source.is_empty() && clusters.is_empty() {
        return Err(InputError::new(
            InputErrorCode::UncoveredText,
            Some(0..source.len()),
            "non-empty source text must be covered by shaped clusters",
        ));
    }
    Ok(())
}

fn covers_multiple_keys(piece: &str) -> bool {
    let mut characters = piece.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    let Some(second) = characters.next() else {
        return false;
    };
    characters.next().is_some() || !spec::is_pair(first, second)
}"#;

const CLUSTER_OVERRIDES: &str = r"impl ShapedText {
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    #[must_use]
    pub const fn frame(&self) -> Frame {
        self.frame
    }

    #[must_use]
    pub fn clusters(&self) -> &[Cluster] {
        &self.clusters
    }
}

impl Cluster {
    #[must_use]
    pub const fn new(range: Range<usize>, advance: InlineExtent) -> Self {
        Self {
            range,
            advance,
            size: None,
            frame: None,
            role: None,
        }
    }

    #[must_use]
    pub const fn with_size(mut self, size: Size) -> Self {
        self.size = Some(size);
        self
    }

    #[must_use]
    pub const fn with_frame(mut self, frame: Frame) -> Self {
        self.frame = Some(frame);
        self
    }

    #[must_use]
    pub const fn with_role(mut self, role: ClusterRole) -> Self {
        self.role = Some(role);
        self
    }

    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    #[must_use]
    pub const fn advance(&self) -> InlineExtent {
        self.advance
    }

    pub(crate) const fn advance_units(&self) -> i32 {
        self.advance.units()
    }

    #[must_use]
    pub const fn size_override(&self) -> Option<Size> {
        self.size
    }

    #[must_use]
    pub const fn frame_override(&self) -> Option<Frame> {
        self.frame
    }

    #[must_use]
    pub const fn role(&self) -> Option<ClusterRole> {
        self.role
    }
}";

const CLUSTER_KEYS: &str = r#"def clusterPiece (chars : List Char) (span : Nat × Nat) : List Char :=
  (decode ((String.ofList chars).toByteArray.extract span.1 span.2)).getD []

def keyPieces (chars : List Char) (spans : List (Nat × Nat)) : List (List Char) :=
  spans.map (clusterPiece chars)

def effectiveFrame (reader : SavedReader) (paragraph cluster : JsonDatum) : Option String :=
  let fallback := ruleString (noteField "frame" paragraph)
  let own := noteMember "frame" cluster
  match reader with
  | .rust => (own >>= ruleString).orElse fun _ => fallback
  | .haskell => ruleString (own.getD (noteField "frame" paragraph))
  | .ocaml | .racket | .spec =>
    match own with
    | some frame => ruleString frame
    | none => fallback

def frameOverride (item : JsonDatum) : Bool :=
  inputOverride (savedFrame .spec) item "frame"

def listedPair (keys : List (Nat × Nat)) : List Char → Bool
  | [a,b] => keys.contains (a.toNat,b.toNat)
  | _ => false

def keyPermitted (reader : SavedReader) (keys : List (Nat × Nat)) (flexible : Bool)
    (piece : List Char) : Bool :=
  match reader with
  | .rust =>
    match piece with
    | first :: second :: rest => !(!flexible && (!rest.isEmpty || !keys.contains (first.toNat,second.toNat)))
    | _ => true
  | .haskell => flexible || piece.length == 1 || piece.length == 2 && listedPair keys piece
  | .ocaml =>
    match piece with
    | [] | [_] => true
    | [first,second] => (!flexible && keys.contains (first.toNat,second.toNat)) || flexible
    | _ => flexible
  | .racket =>
    let codes := piece.map Char.toNat
    !(!flexible && codes.length > 1 && !(codes.length == 2 && listedPair keys piece))
  | .spec => flexible || piece.length == 1 || listedPair keys piece

def inputItems (value : JsonDatum) (name : String) : List JsonDatum :=
  match noteField name value with
  | .array items => items
  | _ => []

def measuredSlices (value : JsonDatum) : Bool :=
  inputClusters .spec (inputChars value) (noteField "clusters" value)

def measuredItems (value : JsonDatum) : List JsonDatum :=
  inputItems value "clusters"

def inputSpans (value : JsonDatum) : List (Nat × Nat) :=
  (measuredItems value).map noteInterval

def measuredKey (reader : SavedReader) (keys : List (Nat × Nat)) (value item : JsonDatum) : Bool :=
  keyPermitted reader keys (effectiveFrame reader value item == some "proportional")
    (clusterPiece (inputChars value) (noteInterval item))

def keyIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  if (measuredItems value).all (measuredKey reader keys value) then none
  else some "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key"

def textEdge (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Nat → Bool :=
  let chars := inputChars value
  let spans := inputSpans value
  layoutEdge reader keys (keyPieces chars spans) spans (String.ofList chars).utf8ByteSize"#;

const CONSTRUCT_ISSUES: &str = r#"def runIntervals (construct : JsonDatum) : List ((Nat × Nat) × (Nat × Nat)) :=
  (inputItems construct "runs").map fun run =>
    ((notePair (noteField "base" run)).getD (0,0),(notePair (noteField "annotation" run)).getD (0,0))

def readingIssue (reader : SavedReader) (keys : List (Nat × Nat)) (item : JsonDatum) : Option String :=
  let base := noteInterval item
  let annotation := noteField "annotation" item
  let grouped := ruleString (noteField "ruby_kind" item) == some "group"
  let extent := (String.ofList (inputChars annotation)).utf8ByteSize
  rubyAssociations reader grouped base.1 base.2 extent (textEdge reader keys annotation) (runIntervals item)

def annotationIssue (reader : SavedReader) (keys : List (Nat × Nat)) (item : JsonDatum) : Option String :=
  let measured := keyIssue reader keys (noteField "annotation" item)
  match ruleString (noteField "kind" item) with
  | some "ruby" => measured.orElse fun _ => readingIssue reader keys item
  | some "script" | some "reference-mark" => measured
  | _ => none

def baseIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value item : JsonDatum) : Option String :=
  let edges := textEdge reader keys value
  let span := noteInterval item
  let mono := ruleString (noteField "ruby_kind" item) == some "mono"
  let size := (String.ofList (inputChars value)).utf8ByteSize
  if !(edges span.1 && edges span.2) then
    some "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"
  else if ruleString (noteField "kind" item) == some "ruby" then
    (runIntervals item).findSome? (rubyBaseError reader mono edges (inputSpans value) size)
  else none

def constructItems (value : JsonDatum) : List JsonDatum :=
  inputItems value "constructs"

def constructDomain (document : Bool) (value : JsonDatum) : Bool :=
  measuredSlices value && (constructItems value).all (constructFields .spec document (inputChars value))

def constructIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  let items := constructItems value
  (keyIssue reader keys value).orElse fun _ =>
    (items.findSome? (annotationIssue reader keys)).orElse fun _ =>
      items.findSome? (baseIssue reader keys value)

def assignedDomain : BlockRequest → Prop
  | .paragraph value => ∃ source, wireDomain source = true ∧
    paragraphFields .spec (readStyle .spec) false source = .ok value
  | .document request frame blocks => wireDomain request = true ∧ readFrame .spec request = .ok frame ∧
    readBlocks .spec (paragraphFields .spec (readStyle .spec) true) frame frame.blocks = .ok blocks

def standaloneChecks (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match constructIssue reader keys value with
      | some reason => .inl reason
      | none => next settings line id request

def constructRun (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  assignedRun reader (standaloneChecks reader keys next)"#;

const FURIWAKE_CHECKS: &str = r#"def spanOrder (a b : Nat × Nat) : Bool :=
  decide (a.1 ≤ b.1 ∧ (a.1 = b.1 → b.2 ≤ a.2))

def crossed (a b : Nat × Nat) : Bool :=
  decide (a.1 < b.1 ∧ b.1 < a.2 ∧ a.2 < b.2)

def compatibleSpans (a b : Nat × Nat) : Bool :=
  !(crossed a b || crossed b a)

def spanStack : List Nat → List (Nat × Nat) → Bool
  | _, [] => true
  | stack, item :: rest =>
    let active := stack.dropWhile (fun stop => decide (stop ≤ item.1))
    if active.head?.any (fun stop => decide (item.2 > stop)) then false
    else spanStack (item.2 :: active) rest

def nestingAccepted (reader : SavedReader) (items : List (Nat × Nat)) : Bool :=
  match reader with
  | .rust => spanStack [] (items.mergeSort spanOrder)
  | .racket => items.all (fun a => items.all (fun b => !crossed a b))
  | _ => decide (items.Pairwise (fun a b => compatibleSpans a b = true))

def differentNeighbors : List Nat → Bool
  | a :: b :: rest => a != b && differentNeighbors (b :: rest)
  | _ => true

def offsetCardinality : List Nat → Nat
  | [] => 0
  | n :: rest => offsetCardinality rest + (if n ∈ rest then 0 else 1)

def sortedOffsets (points : List Nat) : List Nat :=
  points.mergeSort (fun a b => decide (a ≤ b))

def distinctOffsets (reader : SavedReader) (points : List Nat) : Bool :=
  match reader with
  | .spec => decide points.Nodup
  | .rust | .ocaml => differentNeighbors (sortedOffsets points)
  | .haskell => points.length == offsetCardinality points
  | .racket => insertPages .racket [] points

def statedOffsets (value : JsonDatum) : List Nat :=
  (inputItems value "breaks").map (noteNumber "offset")

def offsetIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  let points := statedOffsets value
  let kept := points.filter (fun n => n != 0)
  let tested := match reader with
    | .haskell => kept
    | _ => points
  if !(tested.all (textEdge reader keys value)) then
    some "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"
  else if !(distinctOffsets reader kept) then
    some "input.duplicate-break: each byte offset may carry only one break kind"
  else none

def offsetDomain (value : JsonDatum) : Bool :=
  (inputItems value "breaks").all (breakFields .spec (inputChars value))

def splitInside (first last offset : Nat) : Bool :=
  decide (first < offset ∧ offset < last)

def declaredSplits (reader : SavedReader) (points : List Nat) (first last : Nat) : Nat :=
  let inside := splitInside first last
  match reader with
  | .rust =>
    let ordered := sortedOffsets points
    let lo := (ordered.takeWhile (fun n => decide (n ≤ first))).length
    let hi := (ordered.takeWhile (fun n => decide (n < last))).length
    hi - lo
  | .ocaml => ((sortedOffsets points).filter inside).length
  | .racket => points.foldl (fun n offset => n + (if inside offset then 1 else 0)) 0
  | .haskell => (points.filter inside).length
  | .spec => points.countP inside

def measuredOrdinal (spans : List (Nat × Nat)) (limit point : Nat) : Nat :=
  if point = limit then spans.length else (spans.map Prod.fst).idxOf point

def fullyInside (first last : Nat) (span : Nat × Nat) : Bool :=
  decide (first ≤ span.1 ∧ span.2 ≤ last)

def sublineCapacity (reader : SavedReader) (spans : List (Nat × Nat)) (limit first last : Nat) : Nat :=
  let inside := fullyInside first last
  match reader with
  | .rust => measuredOrdinal spans limit last - measuredOrdinal spans limit first
  | .haskell => 1 + ((spans.map Prod.snd).filter (splitInside first last)).length
  | .ocaml => spans.foldl (fun n item => if inside item then n + 1 else n) 0
  | .racket => spans.foldl (fun n item => n + (if inside item then 1 else 0)) 0
  | .spec => spans.countP inside

def splitMatches (reader : SavedReader) (columns splits : Nat) : Bool :=
  match reader with
  | .rust => decide (splits < 18446744073709551615) && splits + 1 == columns
  | .spec => splits + 1 == columns
  | _ => splits == columns - 1

def furiwakeIssue (reader : SavedReader) (value item : JsonDatum) : Option String :=
  if ruleString (noteField "kind" item) = some "furiwake" then
    let interval := noteInterval item
    let columns := noteNumber "columns" item
    let limit := (String.ofList (inputChars value)).utf8ByteSize
    let capacity := sublineCapacity reader (inputSpans value) limit interval.1 interval.2
    let splits := declaredSplits reader (statedOffsets value) interval.1 interval.2
    if columns > capacity then
      some "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster"
    else if !(splitMatches reader columns splits) then
      some "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"
    else none
  else none

def breakIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  let items := constructItems value
  (constructIssue reader keys value).orElse fun _ =>
    if !(nestingAccepted reader (items.map noteInterval)) then
      some "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross"
    else (offsetIssue reader keys value).orElse fun _ => items.findSome? (furiwakeIssue reader value)

def checkedBreaks (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match breakIssue reader keys value with
      | some reason => .inl reason
      | none => next settings line id request

def breakRun (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  assignedRun reader (checkedBreaks reader keys next)"#;

const TAB_SHAPES: &str = r#"def stopIssue (reader : SavedReader) (measure : Nat) (positions : List Nat) : Option String :=
  let ordered := sortedOffsets positions
  let inside := match reader with
    | .rust => stopsInterior measure ordered
    | .ocaml | .racket => ordered.all fun n => decide (n < measure)
    | _ => positions.all fun n => decide (n < measure)
  let unique := match reader with
    | .spec => decide positions.Nodup
    | _ => differentNeighbors ordered
  if !inside then some "input.tab-stop-outside-line: tab stops must be inside the line extent"
  else if !unique then some "input.duplicate-tab-stop: tab stop positions must be unique"
  else none

def stackedLane (reader : SavedReader) (vertical : Bool) (kind : Option String) : Bool :=
  match reader with
  | .rust | .ocaml | .haskell =>
    match kind with
    | some "tate-chu-yoko" => vertical
    | some "warichu" | some "furiwake" => true
    | _ => false
  | _ => (kind == some "warichu" || kind == some "furiwake") || (kind == some "tate-chu-yoko" && vertical)

def tabLaneEnd (lanes : List (Nat × Nat)) (ordinal : Nat) : Nat :=
  LineComposition.laneReach 0 (lanes.map fun lane => if lane.1 = ordinal then lane.2 else 0)

def inLanePrefix (lanes : List (Nat × Nat)) (ordinal : Nat) : Bool :=
  let ends := (List.range (ordinal + 1)).map (tabLaneEnd lanes)
  decide (ordinal < LineComposition.laneReach 0 ends)

def laneMask (reader : SavedReader) (spans : List (Nat × Nat)) (limit : Nat)
    (lanes : List (Nat × Nat)) (span : Nat × Nat) : Bool :=
  match reader with
  | .rust =>
    let rank := measuredOrdinal spans limit
    inLanePrefix (lanes.map fun lane => (rank lane.1,rank lane.2)) (rank span.1)
  | .haskell => lanes.any (fun lane => decide (lane.1 ≤ span.1 ∧ span.1 < lane.2))
  | _ => lanes.any (fun lane => fullyInside lane.1 lane.2 span)

def tabCharacter (reader : SavedReader) (piece : List Char) : Bool :=
  match reader with
  | .racket => piece.length == 1 && piece.head? == some '\t'
  | _ => piece == ['\t']

def tabLanes (reader : SavedReader) (value : JsonDatum) : List (Nat × Nat) :=
  let vertical := ruleString (noteField "writing_mode" value) == some "vertical-rl"
  ((constructItems value).filter fun item =>
    stackedLane reader vertical (ruleString (noteField "kind" item))).map noteInterval

def inputTab (reader : SavedReader) (value : JsonDatum) (span : Nat × Nat) : Bool :=
  let source := inputChars value
  let stacked := laneMask reader (inputSpans value) (String.ofList source).utf8ByteSize (tabLanes reader value) span
  tabCharacter reader (clusterPiece source span) && !stacked

def mandatoryPoints (value : JsonDatum) : List Nat :=
  ((inputItems value "breaks").filter fun item =>
    ruleString (noteField "kind" item) == some "mandatory").map (noteNumber "offset")

def cutsFit (points : List Nat) (spans : List (Nat × Nat)) : Prop :=
  points.Pairwise (· < ·) ∧ points ⊆ spans.map Prod.snd

def nextCut (endByte : Nat) (points : List Nat) : Bool × List Nat :=
  match points with
  | [] => (false,[])
  | p :: rest => if p == endByte then (true,rest) else (false,points)

def tabEvents (sign : Nat × Nat → Bool) (points : List Nat) (spans : List (Nat × Nat)) : List (Bool × Bool) :=
  spans.map fun span => (sign span,points.contains span.2)

def iteratedTabs (sign : Nat × Nat → Bool) : List Nat → List (Nat × Nat) → List (Bool × Bool)
  | _, [] => []
  | points, span :: tail =>
    let hit := nextCut span.2 points
    (sign span,hit.1) :: iteratedTabs sign hit.2 tail

def startCounts (sign : Nat × Nat → Bool) (points : List Nat) (capacity : Nat) :
    Nat → List (Nat × Nat) → Bool
  | n, [] => decide (n ≤ capacity)
  | n, span :: rest =>
    let cut := points.contains span.1
    (!cut || decide (n ≤ capacity)) &&
      startCounts sign points capacity ((if cut then 0 else n) + (sign span).toNat) rest

def reachedSupply (sign : Nat × Nat → Bool) (capacity : Nat) :
    Nat → List Nat → List (Nat × Nat) → Bool
  | _, _, [] => true
  | used, points, span :: rest =>
    let left := points.dropWhile fun p => decide (p ≤ span.1)
    let count := if points.head?.any (fun p => decide (p ≤ span.1)) then 0 else used
    if sign span then
      if count + 1 > capacity then false else reachedSupply sign capacity (count + 1) left rest
    else reachedSupply sign capacity count left rest

def signStarts (sign : Nat × Nat → Bool) (spans : List (Nat × Nat)) : List Nat :=
  (spans.filter sign).map Prod.fst

def signsWithin (starts : List Nat) (interval : Nat × Nat) : Nat :=
  (starts.filter (fun x => decide (interval.1 ≤ x ∧ x < interval.2))).length

def intervalCounts (cursor limit : Nat) (points starts : List Nat) : List Nat :=
  ((cursor :: points).zip (points ++ [limit])).map (signsWithin starts)

def tabSupply (reader : SavedReader) (sign : Nat × Nat → Bool) (capacity limit : Nat)
    (declared : List Nat) (spans : List (Nat × Nat)) : Bool :=
  let cuts := sortedOffsets declared
  let completed := cuts ++ [limit]
  let fits := fun n => decide (n ≤ capacity)
  match reader with
  | .spec => (signCounts 0 (tabEvents sign cuts spans)).all fits
  | .rust => stopsLeft capacity capacity (iteratedTabs sign completed spans)
  | .haskell => (intervalCounts 0 limit cuts (signStarts sign spans)).all fits
  | .ocaml => reachedSupply sign capacity 0 completed spans
  | .racket => startCounts sign declared capacity 0 spans

def tabIssue (reader : SavedReader) (value : JsonDatum) : Option String :=
  let positions := (inputItems value "tab_stops").map (noteNumber "position")
  let limit := (String.ofList (inputChars value)).utf8ByteSize
  (stopIssue reader (noteNumber "line_extent" value) positions).orElse fun _ =>
    if tabSupply reader (inputTab reader value) positions.length limit (mandatoryPoints value) (inputSpans value) then
      none
    else some "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line"

def builderIssue (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  (breakIssue reader keys value).orElse fun _ => tabIssue reader value

def checkedBuilder (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match builderIssue reader keys value with
      | some reason => .inl reason
      | none => next settings line id request

def builderRun (reader : SavedReader) (keys : List (Nat × Nat)) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  assignedRun reader (checkedBuilder reader keys next)"#;

const REFUSAL_SHAPES: &str = r#"def ascendingSpans (a b : Nat × Nat) : Bool :=
  decide (a.1 < b.1 ∨ (a.1 = b.1 ∧ a.2 ≤ b.2))

def writtenBoundary (count point reached : Nat) (span : Nat × Nat) : Bool :=
  let first := max span.1 reached
  let skip := if first == span.1 then 1 else 0
  decide (point < count) && ((List.range' first (span.2 - first)).drop skip).contains point

def markInterior (count point reached : Nat) : List (Nat × Nat) → Bool
  | [] => false
  | span :: rest => writtenBoundary count point reached span ||
      markInterior count point (max reached span.2) rest

def internalPoint (point : Nat) (span : Nat × Nat) : Bool :=
  decide (span.1 < point ∧ point < span.2)

def boundaryMask (count point : Nat) (spans : List (Nat × Nat)) : Bool :=
  markInterior count point 0 (spans.mergeSort ascendingSpans)

def byteMask (spans : List (Nat × Nat)) (limit point : Nat) (ranges : List (Nat × Nat)) : Bool :=
  let index := measuredOrdinal spans limit
  boundaryMask spans.length (index point) (ranges.map fun r => (index r.1,index r.2))

def besideToken (spans : List (Nat × Nat)) (limit point : Nat) (token : Nat × Nat → Bool) : Bool :=
  let ordinal := measuredOrdinal spans limit point
  (ordinal != 0 && (spans[ordinal - 1]?).any token) || (spans[ordinal]?).any token

def rubyHeld (reader : SavedReader) (group : Bool) (span : Nat × Nat)
    (runs : List ((Nat × Nat) × (Nat × Nat))) (point : Nat) : Bool :=
  let contained := runs.any fun run => internalPoint point run.1
  match reader with
  | .haskell => internalPoint point span && (group || !(runs.any fun run => run.1.2 == point))
  | .racket => internalPoint point span && contained
  | _ => contained

def heldRanges (formula : Bool) (item : JsonDatum) : List (Nat × Nat) :=
  let kind := ruleString (noteField "kind" item)
  if formula then
    if kind == some "formula" then [noteInterval item] else []
  else if kind == some "ruby" then (runIntervals item).map Prod.fst
  else if [some "tate-chu-yoko",some "jidori",some "reference-mark",some "script"].contains kind then
    [noteInterval item]
  else []

def rowHeld (reader : SavedReader) (token : Bool) (point : Nat) (item : JsonDatum) : Bool :=
  let kind := ruleString (noteField "kind" item)
  let whole := internalPoint point (noteInterval item)
  if kind == some "ruby" then
    rubyHeld reader (ruleString (noteField "ruby_kind" item) == some "group")
      (noteInterval item) (runIntervals item) point
  else if kind == some "formula" then whole && !token
  else if kind == some "tate-chu-yoko" || kind == some "script" ||
      kind == some "reference-mark" || kind == some "jidori" then whole
  else false

def pointHeld (reader : SavedReader) (value : JsonDatum) (token : Nat × Nat → Bool) (point : Nat) : Bool :=
  let spans := inputSpans value
  let items := constructItems value
  let limit := (String.ofList (inputChars value)).utf8ByteSize
  match reader with
  | .rust =>
    let mask := fun formula => byteMask spans limit point (items.flatMap (heldRanges formula))
    mask false || (mask true && !besideToken spans limit point token)
  | _ =>
    let adjacent := spans.any (fun span => (span.2 == point || span.1 == point) && token span)
    items.any (rowHeld reader adjacent point)

def minimumBreak : List Nat → Option Nat
  | [] => none
  | first :: rest => some (rest.foldl min first)

def foldBlocked (blocked : Nat → Bool) (points : List Nat) : Option Nat :=
  points.foldl (fun least point =>
    if blocked point then some (least.elim point (fun soFar => min soFar point)) else least) none

def tabOpportunities (blocked : Nat → Bool) (stated tabs : List Nat) : List Nat :=
  tabs.filter (fun n => n != 0 && !blocked n && !stated.contains n)

def repeatedBlocks (items : List JsonDatum) (holds : Nat → JsonDatum → Bool) (points : List Nat) :=
  points.flatMap fun n =>
    if n > 0 then (items.filter (holds n)).map (fun _ => n) else []

def firstBlocked (reader : SavedReader) (limit : Nat) (points tabs : List Nat)
    (blocked : Nat → Bool) (items : List JsonDatum) (holds : Nat → JsonDatum → Bool) : Option Nat :=
  let stated := sortedOffsets (points.filter fun n => n != 0)
  match reader with
  | .rust =>
    let sorted := sortedOffsets (stated ++ tabOpportunities blocked stated tabs)
    let completed := if sorted.getLast? == some limit then sorted else sorted ++ [limit]
    completed.find? blocked
  | .haskell => (sortedOffsets (repeatedBlocks items holds points)).head?
  | .ocaml =>
    let completed := if stated.contains limit then stated else stated ++ [limit]
    minimumBreak (completed.filter blocked)
  | .racket => foldBlocked blocked points
  | .spec => (points.filter blocked).min?

def generatedTabs (reader : SavedReader) (value : JsonDatum) : List Nat :=
  ((inputSpans value).filter (inputTab reader value)).map Prod.fst

def refusedOffset (reader : SavedReader) (math : List Char → Bool) (value : JsonDatum) : Option Nat :=
  let source := inputChars value
  let limit := (String.ofList source).utf8ByteSize
  let token := fun span => math (clusterPiece source span)
  let near := fun n => (inputSpans value).any (fun span => (span.2 == n || span.1 == n) && token span)
  firstBlocked reader limit (statedOffsets value) (generatedTabs reader value) (pointHeld reader value token)
    (constructItems value) (fun n => rowHeld reader (near n) n)

def selectRefusal (reader : SavedReader) (math : List Char → Bool) (reply : String → Nat → String)
    (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match refusedOffset reader math value with
      | none => next settings line id request
      | some point => .inr (reply id point)

def refusalRun (reader : SavedReader) (keys : List (Nat × Nat)) (math : List Char → Bool)
    (reply : String → Nat → String) (next : StyledContent) : List (List UInt8) → Transcript :=
  builderRun reader keys (selectRefusal reader math reply next)"#;

const MATH_PREDICATES: &str = r"pub(crate) fn is_math_symbol(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::MATH_SYMBOL)
}

pub(crate) fn is_math_operator(character: char) -> bool {
    crate::spec::single_has_class(character, crate::spec::MATH_OPERATOR)
}

pub(crate) fn is_math_token(character: char) -> bool {
    is_math_symbol(character) || is_math_operator(character)
}";

const MATH_LOOKUP: &str = r"use crate::generated::appendix_a::{LISTINGS, Listing, MAX_KEY_LEN, REMARKS, Remark};
use crate::generated::folding::FOLDS;

pub(crate) const MATH_SYMBOL: u8 = 17;
pub(crate) const MATH_OPERATOR: u8 = 18;
pub(crate) const IDEOGRAPH: u8 = 19;

pub(crate) fn single_has_class(character: char, class: u8) -> bool {
    if class == IDEOGRAPH && is_ideograph(character) {
        return true;
    }
    let literal = [u32::from(character), 0];
    let literal_listings = listings(literal);
    if !literal_listings.is_empty() {
        return literal_listings
            .iter()
            .any(|listing| listing.class == class);
    }
    let Some(folded) = fold(character) else {
        return false;
    };
    listings([u32::from(folded), 0])
        .iter()
        .any(|listing| listing.class == class)
}

fn listings(key: [u32; MAX_KEY_LEN]) -> &'static [Listing] {
    let [first, second] = key;
    let start = LISTINGS.partition_point(|listing| {
        let [major, minor] = listing.key;
        major < first || (major == first && minor < second)
    });
    let rest = LISTINGS.get(start..).unwrap_or_default();
    let count = rest.partition_point(|listing| {
        let [major, minor] = listing.key;
        major == first && minor == second
    });
    rest.get(..count).unwrap_or_default()
}

fn fold(character: char) -> Option<char> {
    let found = match FOLDS.binary_search_by_key(&u32::from(character), |fold| fold.source) {
        Ok(found) => found,
        Err(_) => return None,
    };
    let fold = FOLDS.get(found)?;
    char::from_u32(fold.target)
}";

/// Reuse the generator's key parser, sort order and uniqueness checks for the lookup proof.
fn listing_table(
    tree: &Tree,
    unit: &crate::generate::Unit,
) -> Result<crate::generate::Table, Error> {
    let table = crate::generate::read_table(unit.input.to_owned(), required(tree, unit.input)?)
        .map_err(|problem| Error::Syntax(problem.to_string()))?;
    let emitted = (unit.emit)(&table).map_err(|problem| Error::Syntax(problem.to_string()))?;
    if !required(tree, unit.output)?
        .trim_end()
        .ends_with(emitted.items.trim_end())
    {
        return Err(Error::Mismatch(unit.output.to_owned()));
    }
    Ok(table)
}

/// Haskell looks up the entire cluster and sorts the math classes.
/// Racket takes the first math class in source order.
fn math_tokens(tree: &Tree) -> Result<(), Error> {
    tree.primitives(
        required(tree, "crates/jlreq-core/src/construct.rs")?,
        MATH_PREDICATES,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/spec.rs")?,
        MATH_LOOKUP,
    )?;
    let appendix = listing_table(tree, &crate::classes::APPENDIX_A_TABLE)?;
    let mut classes = std::collections::BTreeMap::new();
    for row in &appendix.records {
        let [class, key, ..] = row.fields.as_slice() else {
            continue;
        };
        if !matches!(class.as_str(), "cl-17" | "cl-18") {
            continue;
        }
        if key.split_ascii_whitespace().count() != 1 {
            return Err(Error::Unsupported("multi-scalar math listing"));
        }
        let scalar = u32::from_str_radix(key, 16)
            .map_err(|error| Error::Syntax(format!("invalid math scalar {key}: {error}")))?;
        if classes
            .insert(scalar, class)
            .is_some_and(|prior| prior != class)
        {
            return Err(Error::Unsupported("overlapping math classes"));
        }
    }
    listing_table(tree, &crate::classes::FOLDING_TABLE)?;
    Ok(())
}

const MATH_TOKEN_SHAPES: &str = r"def formulaClass (number : Nat) : Bool := number == 17 || number == 18

def singleMathRows (rows : ClassRows) : Bool :=
  rows.all fun row => !formulaClass row.2 || row.1.length == 1

def classNumbers (rows : ClassRows) (key : List Char) : List Nat :=
  (rows.filter fun row => row.1 == key).map Prod.snd

def scalarListed (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (c : Char) (number : Nat) : Bool :=
  if number == 19 && ideograph c then true
  else
    let literal := classNumbers rows [c]
    if !literal.isEmpty then literal.any (fun n => n == number)
    else match width c with
    | none => false
    | some other => (classNumbers rows [other]).any (fun n => n == number)

def mathKey (rows : ClassRows) (width : Char → Option Char) (c : Char) : List Char :=
  if (classNumbers rows [c]).isEmpty then [(width c).getD c] else [c]

def widthEntry (width : Char → Option Char) (key : List Char) : Option (List Char) :=
  match key with
  | [c] => (width c).map (fun other => [other])
  | _ => none

def listedKey (rows : ClassRows) (width : Char → Option Char) (key : List Char) : List Char :=
  if !(classNumbers rows key).isEmpty then key else (widthEntry width key).getD key

def selectedMathClass (rows : ClassRows) (width : Char → Option Char) (key : List Char) : Option Nat :=
  (sortedOffsets ((classNumbers rows (listedKey rows width key)).filter formulaClass)).head?

def racketListings (rows : ClassRows) (ideograph : Char → Bool) (key : List Char) : List Nat :=
  let numbers := classNumbers rows key
  match key with
  | [c] => if ideograph c && !numbers.contains 19 then numbers ++ [19] else numbers
  | _ => numbers

def racketMathKey (rows : ClassRows) (width : Char → Option Char) (key : List Char) : List Char :=
  if !(classNumbers rows key).isEmpty then key else key.map fun c => (width c).getD c

def mathToken (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (text : List Char) : Bool :=
  match reader with
  | .rust | .ocaml =>
    match text with
    | [c] => scalarListed rows width ideograph c 17 || scalarListed rows width ideograph c 18
    | _ => false
  | .haskell => (selectedMathClass rows width text).isSome
  | .racket =>
    let key := racketMathKey rows width text
    text.length == 1 && ((racketListings rows ideograph key).find? formulaClass).isSome
  | .spec =>
    match text with
    | [c] => (classNumbers rows (mathKey rows width c)).any formulaClass
    | _ => false

def appendixPairs (rows : ClassRows) : List (Nat × Nat) :=
  rows.filterMap fun row => match row.1 with
    | [a,b] => some (a.toNat,b.toNat)
    | _ => none

def classifiedRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (reply : String → Nat → String) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  refusalRun reader (appendixPairs rows) (mathToken reader rows width ideograph) reply next";

const CALLER_SHAPES: &str = r#"def pageTabIssue (value : JsonDatum) : Option String :=
  if !(inputItems value "tab_stops").isEmpty || (String.ofList (inputChars value)).toByteArray.data.toList.contains 9 then
    tabIssue .racket value
  else none

def pagePreflight (reader : SavedReader) (keys : List (Nat × Nat)) (value : JsonDatum) : Option String :=
  (breakIssue reader keys value).orElse fun _ =>
    match reader with
    | .racket => pageTabIssue value
    | _ => tabIssue reader value

def generatedCandidates (merge : List Nat → List Nat → Option (List Nat))
    (stated generated : List Nat) : Option (List Nat) :=
  if generated.isEmpty then some stated else merge stated generated

def measuredMath (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (piece : List Char) : Bool :=
  match ocamlSingle piece with
  | some c => scalarListed rows width ideograph c 17 || scalarListed rows width ideograph c 18
  | none => false

def atomNear (source : List Char) (token : List Char → Bool) (point : Nat) (span : Nat × Nat) : Bool :=
  (span.1 == point || span.2 == point) && token (clusterPiece source span)

def adjacentAtom (source : List Char) (spans : List (Nat × Nat)) (token : List Char → Bool)
    (point : Nat) : Bool :=
  (spans.zipIdx).any fun pair => atomNear source token point pair.1

def atomSplit (token : Bool) (point : Nat) (item : JsonDatum) (kind : Option String) : Bool :=
  if kind == some "emphasis-dots" || kind == some "warichu" then true
  else if kind == some "furiwake" then false
  else if kind == some "ruby" then
    if ruleString (noteField "ruby_kind" item) == some "group" then false
    else (runIntervals item).any fun run => run.1.2 == point
  else if kind == some "formula" then token
  else false

def atomRefuses (token : Bool) (point : Nat) (item : JsonDatum) : Bool :=
  let kind := ruleString (noteField "kind" item)
  let span := noteInterval item
  (decide (span.1 < point) && decide (point < span.2)) &&
    (if kind == some "furiwake" then false else !atomSplit token point item kind)

def callerOffset (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (value : JsonDatum) : Option Nat :=
  let math := mathToken reader rows width ideograph
  match reader with
  | .haskell =>
    let blocks := fun point => atomRefuses (adjacentAtom (inputChars value) (inputSpans value) math point) point
    (sortedOffsets (repeatedBlocks (constructItems value) blocks (statedOffsets value))).head?
  | .ocaml => refusedOffset .ocaml (measuredMath rows width ideograph) value
  | _ => refusedOffset reader math value

def callerSelection (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (reply : String → Nat → String) (next : StyledContent) : StyledContent :=
  fun settings line id request =>
    match request with
    | .document .. => next settings line id request
    | .paragraph value =>
      match callerOffset reader rows width ideograph value with
      | none => next settings line id request
      | some point => .inr (reply id point)

def callerRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (reply : String → Nat → String) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  builderRun reader (appendixPairs rows) (callerSelection reader rows width ideograph reply next)"#;

const REPLY_FIELDS: &str = r#"def refusedCode : String := "input.break-inside-construct"

def rustRefused (code : String) (range : Option (Nat × Nat)) : Option (String × (Nat × Nat)) :=
  match range with
  | some pair => if [refusedCode].contains code then some (code,pair) else none
  | none => none

def rangeReply (bounds : Nat × Nat) : JsonDatum :=
  .array [.number bounds.1,.number bounds.2]

def refusalBody (code : String) (range : JsonDatum) : JsonDatum :=
  .object [("refusal".toList,.object [("code".toList,.text code.toList),("range".toList,range)])]

def pointReply (reader : SavedReader) (point : Nat) : JsonDatum :=
  match reader with
  | .rust =>
    match rustRefused refusedCode (some (point,point)) with
    | some (code,range) => refusalBody code (rangeReply range)
    | none => .null
  | .haskell => refusalBody refusedCode (rangeReply (point,point))
  | .ocaml => refusalBody refusedCode (rangeReply (point,point))
  | .racket => refusalBody refusedCode (.array [.number point,.number point])
  | .spec => .object [("refusal".toList,.object [("code".toList,.text refusedCode.toList),
    ("range".toList,.array [.number point,.number point])])]

def replyFields (version id : String) (body : JsonDatum) : JsonDatum :=
  .object [("protocol".toList,.text version.toList),("spec".toList,.text specRevision.toList),
    ("id".toList,.text id.toList),("response".toList,body)]

def replyEnvelope (reader : SavedReader) (version id : String) (body : JsonDatum) : JsonDatum :=
  match reader with
  | .haskell =>
    if version == documentProtocol then replyFields version id body else replyFields paragraphProtocol id body
  | .racket =>
    if version == documentProtocol then replyFields documentProtocol id body else replyFields paragraphProtocol id body
  | .rust | .ocaml => replyFields version id body
  | .spec => .object [("protocol".toList,.text version.toList),("spec".toList,.text specRevision.toList),
      ("id".toList,.text id.toList),("response".toList,body)]

def readReply (result : JsonDatum) : Option (String × String × String × JsonDatum) := do
  let version ← ruleString (noteField "protocol" result)
  let revision ← ruleString (noteField "spec" result)
  let id ← ruleString (noteField "id" result)
  let body ← noteMember "response" result
  pure (version,revision,id,body)

def replyTree (reader : SavedReader) (id : String) (point : Nat) : JsonDatum :=
  replyEnvelope reader paragraphProtocol id (pointReply reader point)

def replyRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (write : JsonDatum → String) (next : StyledContent) :
    List (List UInt8) → Transcript :=
  callerRun reader rows width ideograph (fun id point => write (replyTree reader id point)) next"#;

const WRITER_SHAPES: &str = r#"def outputBytes (text : List Char) : List UInt8 :=
  text.flatMap String.utf8EncodeChar

def fromEscape (bytes : List UInt8) : List Char :=
  bytes.map (fun b => Char.ofNat b.toNat)

def controlDigits (n : Nat) : List UInt8 :=
  if n < 16 then [hex n] else [hex (n / 16),hex (n % 16)]

def rustHexDigit (n : UInt8) : UInt8 :=
  n + (if n < 10 then 48 else 97 - 10)

def checkedHexDigit (n : UInt8) : Option UInt8 :=
  let offset : UInt8 := if n < 10 then 48 else 97 - 10
  if n.toNat + offset.toNat < 256 then some (rustHexDigit n) else none

def writerControl (reader : SavedReader) (code : Fin 32) : List UInt8 :=
  match code.val with
  | 8 => [92,98]
  | 9 => [92,116]
  | 10 => [92,110]
  | 12 => [92,102]
  | 13 => [92,114]
  | n =>
    let digits := controlDigits n
    match reader with
    | .spec => escapeControl code
    | .haskell => [92,117] ++ List.replicate (4 - digits.length) 48 ++ digits
    | .racket => (if n < 16 then [92,117,48,48,48] else [92,117,48,48]) ++ digits
    | .rust =>
      let high := checkedHexDigit (code.val.toUInt8 / 16)
      let low := checkedHexDigit (code.val.toUInt8 % 16)
      [92,117,48,48,high.get (checked_digits code).1,low.get (checked_digits code).2]
    | .ocaml => [92,117,48,48,hex (n / 16),hex (n % 16)]

def writerScalar (reader : SavedReader) (c : Char) : List Char :=
  if h : c.toNat < 32 then fromEscape (writerControl reader ⟨c.toNat,h⟩)
  else if c.toNat = 34 then [Char.ofNat 92,c]
  else if c.toNat = 92 then [Char.ofNat 92,c]
  else [c]

def writerByte (reader : SavedReader) (b : UInt8) : List UInt8 :=
  if h : b.toNat < 32 then writerControl reader ⟨b.toNat,h⟩
  else if b.toNat = 34 then [92,b]
  else if b.toNat = 92 then [92,b]
  else [b]

def quotedText (reader : SavedReader) (text : List Char) : List Char :=
  Char.ofNat 34 :: (text.flatMap (writerScalar reader) ++ [Char.ofNat 34])

def quotedBytes (reader : SavedReader) (text : List Char) : List UInt8 :=
  match reader with
  | .rust | .ocaml => 34 :: ((outputBytes text).flatMap (writerByte reader) ++ [34])
  | _ => outputBytes (quotedText reader text)

def beforeMember (reader : SavedReader) (a b : List Char × List Char) : Bool :=
  match reader with
  | .haskell | .racket => decide (a.1 ≤ b.1)
  | .rust | .ocaml | .spec => decide (outputBytes a.1 ≤ outputBytes b.1)

def sortedMembers (reader : SavedReader) (fields : List (List Char × List Char)) :=
  fields.mergeSort (beforeMember reader)

def memberBytes (field : List Char × List Char) : List UInt8 × List UInt8 :=
  (outputBytes field.1,outputBytes field.2)

def indexedItems (index : Nat) : List (List Char) → List Char
  | [] => []
  | item :: rest =>
    (if index = 0 then [] else [',']) ++ item ++ indexedItems (index+1) rest

def joinedItems (reader : SavedReader) (items : List (List Char)) : List Char :=
  match reader with
  | .spec | .haskell => List.intercalate [','] items
  | .rust | .ocaml | .racket => indexedItems 0 items

def stringToken (reader : SavedReader) (text : List Char) : List Char :=
  (decode (quotedBytes reader text).toByteArray).getD []

def renderedMember (reader : SavedReader) (field : List Char × List Char) : List Char :=
  stringToken reader field.1 ++ ':' :: field.2

def renderedObject (reader : SavedReader) (fields : List (List Char × List Char)) : List Char :=
  '{' :: (joinedItems reader ((sortedMembers reader fields).map (renderedMember reader)) ++ ['}'])

def compactChars (reader : SavedReader) : JsonDatum → List Char
  | .null => "null".toList
  | .truth true => "true".toList
  | .truth false => "false".toList
  | .text text => stringToken reader text
  | .number n => (toString n).toList
  | .otherNumber => []
  | .array items => '[' :: (joinedItems reader (items.map (compactChars reader)) ++ [']'])
  | .object fields => renderedObject reader (fields.map fun p => (p.1,compactChars reader p.2))

def printableNumbers : JsonDatum → Bool
  | .number n => decide (-9223372036854775808 ≤ n ∧ n < 9223372036854775808)
  | .otherNumber => false
  | .array items => (items.map printableNumbers).all id
  | .object fields => (fields.map fun field => printableNumbers field.2).all id
  | _ => true

def printableReply (tree : JsonDatum) : Bool :=
  uniqueKeys tree && printableNumbers tree

def compactJson (reader : SavedReader) (tree : JsonDatum) : String :=
  String.ofList (compactChars reader tree)

def nativeRecord (reader : SavedReader) (value : JsonDatum) : Option (List UInt8) :=
  if printableReply value then some ((compactJson reader value).toUTF8.data.toList ++ [10]) else none

def compactRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : StyledContent) : List (List UInt8) → Transcript :=
  replyRun reader rows width ideograph (compactJson reader) next"#;

const NOTE_EXTENTS: &str = r"#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Extent<A: Axis> {
    units: i32,
    axis: PhantomData<A>,
}

impl<A: Axis> Extent<A> {
    #[must_use]
    pub const fn from_units(units: i32) -> Self {
        Self {
            units,
            axis: PhantomData,
        }
    }

    #[must_use]
    pub const fn units(self) -> i32 {
        self.units
    }

    #[must_use]
    pub const fn is_positive(self) -> bool {
        self.units > 0
    }

    pub(crate) fn whole_cells(self, cell: Self) -> Option<(Self, Self)> {
        if !cell.is_positive() || cell > self {
            return None;
        }
        let spare = Self::from_units(self.units.checked_rem(cell.units)?);
        Some((self.checked_sub(spare)?, spare))
    }

    #[must_use]
    pub const fn checked_sub(self, other: Self) -> Option<Self> {
        match self.units.checked_sub(other.units) {
            Some(units) => Some(Self::from_units(units)),
            None => None,
        }
    }
}";

const NOTE_GRID: &str = r"impl PageGrid {
    #[must_use]
    pub fn footnote_measure(self, cell: InlineExtent) -> Option<(InlineExtent, InlineExtent)> {
        self.line_extent.whole_cells(cell)
    }

    #[must_use]
    pub const fn parallel_area(self) -> Option<ParallelNoteArea> {
        self.parallel
    }

    #[must_use]
    pub const fn line_extent(self) -> InlineExtent {
        self.line_extent
    }
}";

const NOTE_AREA: &str = r"impl ParallelNoteArea {
    #[must_use]
    pub const fn cell(self) -> i32 {
        self.cell
    }

    #[must_use]
    pub const fn line_extent(self) -> InlineExtent {
        self.line_extent
    }
}";

const NOTE_INPUTS: &str = r#"def marginMeasure (reader : SavedReader) (width cell : Nat) : Nat :=
  match reader with
  | .rust => if cell == 0 || cell > width then 1 else width - width % cell
  | .haskell | .ocaml | .racket => max 1 (width - width % cell)
  | .spec => if cell > width then 1 else width - width % cell

def documentBand (request : JsonDatum) : Option NoteBand :=
  (pageParallelArea (noteField "page" request)).map fun area =>
    ⟨noteNumber "em" area,bandCells area⟩

def noteDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),
    ("page".toList,.object [("em".toList,.number 8),("characters_per_line".toList,.number 4),
      ("lines_per_column".toList,.number 1),("columns".toList,.number 1),
      ("line_gap".toList,.number 0),("column_gap".toList,.number 0),("parallel_area".toList,adjacentBand)]),
    ("blocks".toList,.array [])]

def noteFrame : DocumentFrame :=
  ⟨true,.page (8,47,32) ⟨1,by decide⟩,32,[]⟩

def noteDimensions (value : JsonDatum) : JsonDatum :=
  noteField "size" (noteField "text" value)

def noteInputFields (reader : SavedReader) (value : JsonDatum) : Bool :=
  let closed := closedInput ["id","kind","text","anchor"] value
  let key := hasRuleText (noteField "id" value)
  let anchor := savedMark reader (noteField "anchor" value)
  let cell := savedMeasure reader .dimension (noteField "inline" (noteDimensions value))
  match reader with
  | .ocaml => closed && cell && key && anchor
  | .racket => closed && anchor && key && cell
  | _ => closed && key && anchor && cell

def markedNote : JsonDatum :=
  .object [("id".toList,.text ['n']),("kind".toList,.text "sidenote".toList),
    ("anchor".toList,.object [("block_id".toList,.text ['p']),("offset".toList,.number 0)]),
    ("text".toList,.object [("source".toList,.text ['注']),("frame".toList,.text "full-em".toList),
      ("size".toList,.object [("inline".toList,.number 6),("block".toList,.number 6)]),
      ("clusters".toList,.array [.object [("range".toList,.array [.number 0,.number 3]),
        ("advance".toList,.number 6)]])])]

def noteError (kind : String) : String :=
  if kind == "parallel" then "invalid parallel note"
  else if kind == "sidenote" then "invalid sidenote"
  else "invalid footnote"

def notePage (frame : DocumentFrame) : Option Bool :=
  match frame.grid with
  | .page .. => some frame.vertical
  | _ => none

def noteGeometry (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) (value : JsonDatum) :
    Except String ((Bool ⊕ Nat) × Nat × Nat) :=
  let kind := (ruleString (noteField "kind" value)).getD ""
  let cell := noteNumber "inline" (noteDimensions value)
  match measuredKind reader (notePage frame) (documentBand request) kind cell with
  | .inl reason => .error reason
  | .inr mode =>
    if noteInputFields reader value then
      match mode with
      | .inl _ => .ok (mode,marginMeasure reader frame.measure cell,frame.measure % cell)
      | .inr width => .ok (mode,width,0)
    else .error (noteError kind)

def completeClusters (value : JsonDatum) : Bool :=
  inputClusters .spec (inputChars value) (noteField "clusters" value)

def vacantNote (reader : SavedReader) (value : JsonDatum) : Bool :=
  match reader with
  | .haskell | .racket =>
    match noteField "clusters" value with
    | .array items => items.isEmpty
    | _ => false
  | .ocaml => decide ((String.ofList (inputChars value)).utf8ByteSize = 0)
  | _ => (inputChars value).isEmpty

def blankNote : JsonDatum := .object [("source".toList,.text []),("clusters".toList,.array [])]

def noteExampleText : JsonDatum :=
  inheritedText {noteFrame with measure := 30}
    (match noteField "text" markedNote with | .object fields => fields | _ => [])

def noteParagraph (value : JsonDatum) : JsonDatum :=
  .object [("kind".toList,.text "paragraph".toList),("id".toList,noteField "id" value),
    ("text".toList,noteField "text" value)]

def noteBody (reader : SavedReader) (frame : DocumentFrame) (value : JsonDatum)
    (mode : Bool ⊕ Nat) (measure inset : Nat) : Except String PreparedNote := do
  let block ← prepareBlock reader {frame with measure} (noteParagraph value)
  let text ← paragraphFields reader (readStyle reader) true block.text
  if vacantNote reader text then
    return ← .error (noteError ((ruleString (noteField "kind" value)).getD ""))
  let mark := noteField "anchor" value
  return ⟨{block with text},noteName mark,noteNumber "offset" mark,mode,inset,paragraphStyle reader text⟩

def readNote (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) (value : JsonDatum) :
    Except String PreparedNote := do
  let (mode,measure,inset) ← noteGeometry reader request frame value
  noteBody reader frame value mode measure inset

def documentItems (name : String) (request : JsonDatum) : Except String (List JsonDatum) :=
  match noteMember name request with
  | none => .ok []
  | some (.array values) => .ok values
  | _ => .error ("invalid " ++ name)

def withNotes (value : JsonDatum) : JsonDatum :=
  match noteDocument with
  | .object fields => .object (("notes".toList,value) :: fields)
  | _ => .null

def noteRequest : JsonDatum := withNotes (.array [markedNote])

def readAttachments {α : Type} (read : JsonDatum → Except String α) :
    List JsonDatum → Except String (List α)
  | [] => .ok []
  | value :: values => do
    let parsed ← read value
    let rest ← readAttachments read values
    return parsed :: rest

def measuredNotes (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) :
    Except String (List PreparedNote) := do
  let items ← documentItems "notes" request
  readAttachments (readNote reader request frame) items

def noteAnswer (reader : SavedReader) (next : NoteContent) : StyledContent :=
  fun styles line id input =>
    match input with
    | .paragraph _ => next [] styles line id input
    | .document request frame _ =>
      match measuredNotes reader request frame with
      | .error reason => .inl (lineReason line reason)
      | .ok notes => next notes styles line id input

def noteRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : NoteContent) : List (List UInt8) → Transcript :=
  compactRun reader rows width ideograph (noteAnswer reader next)

def markedMessage : List UInt8 :=
  ("{\"id\":\"n\",\"protocol\":\"jlreq.conformance.document/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"vertical-rl\",\"page\":{\"em\":8,\"characters_per_line\":4,\"lines_per_column\":12,\"columns\":1,\"line_gap\":3,\"column_gap\":0}," ++
   "\"blocks\":[{\"kind\":\"paragraph\",\"id\":\"p\",\"text\":{\"source\":\"日\",\"size\":{\"inline\":8,\"block\":8},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":8}]}}]," ++
   "\"notes\":[{\"id\":\"n\",\"kind\":\"sidenote\",\"anchor\":{\"block_id\":\"p\",\"offset\":0},\"text\":{\"source\":\"注\",\"size\":{\"inline\":6,\"block\":6},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":6}],\"breaks\":[]}}]}}\n").toUTF8.data.toList

def noteDomain (notes : List PreparedNote) (request : BlockRequest) : Prop :=
  assignedDomain request ∧ match request with
  | .paragraph _ => notes = []
  | .document body frame _ => measuredNotes .spec body frame = .ok notes"#;

fn note_inputs(tree: &Tree) -> Result<(), Error> {
    tree.primitives(
        required(tree, "crates/jlreq-core/src/axis.rs")?,
        NOTE_EXTENTS,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/grid.rs")?,
        NOTE_GRID,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/grid/parallel/area.rs")?,
        NOTE_AREA,
    )?;
    Definitions::read(tree, NOTES, "Wire")?.check(NOTE_INPUTS)
}

const ILLUSTRATION_INPUT: &str = r#"#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Illustration {
    size: Size,
    inside: i32,
    outside: i32,
}

impl Illustration {
    #[must_use]
    pub const fn new(size: Size) -> Self {
        Self {
            size,
            inside: 2,
            outside: 1,
        }
    }

    pub const fn with_weight(mut self, inside: i32, outside: i32) -> Result<Self, InputError> {
        if inside <= 0_i32 || outside <= 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "illustration weights must be positive",
            ));
        }
        self.inside = inside;
        self.outside = outside;
        Ok(self)
    }
}"#;

const WRAPPED_INPUT: &str = r#"#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WrappedIllustration {
    item: Illustration,
    side: IllustrationSide,
    clearance: Option<(InlineExtent, i32)>,
}

impl WrappedIllustration {
    #[must_use]
    pub const fn new(item: Illustration, side: IllustrationSide) -> Self {
        Self {
            item,
            side,
            clearance: None,
        }
    }

    pub const fn with_clearance(
        mut self,
        gap: InlineExtent,
        least: i32,
    ) -> Result<Self, InputError> {
        if gap.is_negative() || least <= 0_i32 {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "wrapping needs a nonnegative gap and a positive cell count",
            ));
        }
        self.clearance = Some((gap, least));
        Ok(self)
    }
}"#;

const DIVIDABLE_INPUT: &str = r"#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DividableTable<'a> {
    pub(in crate::region) inline: InlineExtent,
    pub(in crate::region) caption: &'a [BlockExtent],
    pub(in crate::region) header: &'a [BlockExtent],
    pub(in crate::region) rows: &'a [BlockExtent],
    pub(in crate::region) gap: Option<BlockExtent>,
    pub(in crate::region) repeat: bool,
    pub(in crate::region) both: bool,
}

impl<'a> DividableTable<'a> {
    #[must_use]
    pub const fn new(inline: InlineExtent, rows: &'a [BlockExtent]) -> Self {
        Self {
            inline,
            caption: &[],
            header: &[],
            rows,
            gap: None,
            repeat: false,
            both: false,
        }
    }

    #[must_use]
    pub const fn with_caption(mut self, lines: &'a [BlockExtent]) -> Self {
        self.caption = lines;
        self
    }

    #[must_use]
    pub const fn with_header(mut self, rows: &'a [BlockExtent]) -> Self {
        self.header = rows;
        self
    }

    #[must_use]
    pub const fn with_gap(mut self, gap: BlockExtent) -> Self {
        self.gap = Some(gap);
        self
    }

    #[must_use]
    pub const fn repeat_every_header(mut self) -> Self {
        self.repeat = true;
        self
    }

    #[must_use]
    pub const fn show_both_rules(mut self) -> Self {
        self.both = true;
        self
    }
}";

const WRAPPING_UNIT: &str = r"impl PageGrid {
    #[must_use]
    pub const fn em(self) -> i32 {
        self.em
    }
}";

const DOCUMENT_VALUES: &str = r"#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    InlineStart,
    InlineEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wrap {
    pub(crate) side: Side,
    pub(crate) gap: Option<i32>,
    pub(crate) minimum_cells: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Size {
    pub(crate) inline: i32,
    pub(crate) block: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Illustration {
    pub(crate) size: Size,
    pub(crate) weight: Option<[i32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutInFoot {
    Full,
    Compact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CutIn {
    pub(crate) spacing: Option<(i32, i32)>,
    pub(crate) foot: Option<CutInFoot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineHeading {
    pub(crate) gap: Option<i32>,
    pub(crate) cut_in: Option<CutIn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BreakBefore {
    Auto,
    Column,
    Page,
    Recto,
    Verso,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EvenPageEnd {
    Keep,
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlockHeading {
    pub(crate) lines: i32,
    pub(crate) start: Option<BreakBefore>,
    pub(crate) even_end: Option<EvenPageEnd>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpanningHeading {
    pub(crate) title: BlockHeading,
    pub(crate) columns: i32,
    pub(crate) first_column: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LabelPosition {
    TopOuter,
    TopCenter,
    BottomOuter,
    BottomCenter,
    ForeEdge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LabelStyle {
    pub(crate) header: LabelPosition,
    pub(crate) footer: LabelPosition,
    pub(crate) gap: Option<i32>,
    pub(crate) outer_inset: Option<OuterInset>,
    pub(crate) narrow: bool,
    pub(crate) allow_adjacent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunningHeads<'a> {
    pub(crate) odd: Option<(&'a str, Size)>,
    pub(crate) even: Option<(&'a str, Size)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GridCounts {
    pub(crate) characters_per_line: i32,
    pub(crate) lines_per_column: i32,
    pub(crate) columns: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BodyGrid {
    pub(crate) em: i32,
    pub(crate) counts: GridCounts,
    pub(crate) line_gap: i32,
    pub(crate) column_gap: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WritingMode {
    HorizontalTb,
    VerticalRl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageMetrics {
    pub(crate) body: BodyGrid,
    pub(crate) line_extent: i32,
    pub(crate) size: Size,
}

fn grid_extent(unit: i32, count: i32, gap: i32) -> Option<i32> {
    let spaces = count.checked_sub(1)?;
    let gaps = gap.checked_mul(spaces)?;
    unit.checked_mul(count)?.checked_add(gaps)
}

pub(crate) fn page_metrics(body: BodyGrid) -> Option<PageMetrics> {
    let counts = body.counts;
    let line_extent = body.em.checked_mul(counts.characters_per_line)?;
    let inline = grid_extent(line_extent, counts.columns, body.column_gap)?;
    let block = grid_extent(body.em, counts.lines_per_column, body.line_gap)?;
    Some(PageMetrics {
        body,
        line_extent,
        size: Size { inline, block },
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParallelNoteEdge {
    Head,
    Foot,
    Right,
    ForeEdge,
}

impl ParallelNoteEdge {
    pub(crate) const fn writing_mode(self) -> WritingMode {
        match self {
            Self::Head | Self::Foot => WritingMode::VerticalRl,
            Self::Right | Self::ForeEdge => WritingMode::HorizontalTb,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParallelArea {
    pub(crate) edge: ParallelNoteEdge,
    pub(crate) cell: i32,
    pub(crate) characters: i32,
    pub(crate) line_extent: i32,
    pub(crate) line_gap: i32,
    pub(crate) note_gap: i32,
    pub(crate) clearance: Option<i32>,
    pub(crate) spread: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OuterInset {
    OneEm,
    Flush,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RepeatHeader {
    Every,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitRule {
    Both,
    Continuation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Indent {
    One,
    Two,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Endnote {
    pub(crate) first_line: Option<i32>,
    pub(crate) indent: Option<Indent>,
    pub(crate) line_gap: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AnchorInput<'a> {
    pub(crate) id: &'a str,
    pub(crate) target: &'a str,
    pub(crate) byte: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TableInput<'a> {
    pub(crate) mark: AnchorInput<'a>,
    pub(crate) inline: i32,
    pub(crate) rows: Vec<i32>,
    pub(crate) caption: Vec<i32>,
    pub(crate) header: Vec<i32>,
    pub(crate) gap: Option<i32>,
    pub(crate) repeat_header: Option<RepeatHeader>,
    pub(crate) split_rule: Option<SplitRule>,
}";

const TABLE_ADAPTER: &str = r"use super::{BlockExtent, InlineExtent, TableInput};

pub(super) struct PageTable<'a> {
    pub(super) mark: &'a crate::protocol::AnchorInput<'a>,
    inline: InlineExtent,
    rows: Vec<BlockExtent>,
    caption: Vec<BlockExtent>,
    header: Vec<BlockExtent>,
    gap: Option<BlockExtent>,
    every: bool,
    both: bool,
}

impl<'a> From<&'a TableInput<'_>> for PageTable<'a> {
    fn from(input: &'a TableInput<'_>) -> Self {
        let depths = |items: &[i32]| items.iter().copied().map(BlockExtent::from_units).collect();
        Self {
            mark: &input.mark,
            inline: InlineExtent::from_units(input.inline),
            rows: depths(&input.rows),
            caption: depths(&input.caption),
            header: depths(&input.header),
            gap: input.gap.map(BlockExtent::from_units),
            every: input.repeat_header == Some(crate::protocol::RepeatHeader::Every),
            both: input.split_rule == Some(crate::protocol::SplitRule::Both),
        }
    }
}

impl<'a> From<&'a PageTable<'_>> for jlreq_core::DividableTable<'a> {
    fn from(input: &'a PageTable<'_>) -> Self {
        let mut table = jlreq_core::DividableTable::new(input.inline, &input.rows)
            .with_header(&input.header)
            .with_caption(&input.caption);
        if let Some(gap) = input.gap {
            table = table.with_gap(gap);
        }
        if input.every {
            table = table.repeat_every_header();
        }
        if input.both {
            table = table.show_both_rules();
        }
        table
    }
}";

const ATTACHED_FIELDS: &str = r#"def attachmentMark (reader : SavedReader) (value : JsonDatum) : Option AttachmentMark := do
  let id ← ruleString (noteField "id" value)
  guard (!id.isEmpty)
  let mark := noteField "anchor" value
  guard (savedMark reader mark)
  return ⟨id,noteName mark,noteNumber "offset" mark⟩

def anchoredPicture : JsonDatum :=
  .object [("id".toList,.text ['i']),("anchor".toList,.object
    [("block_id".toList,.text ['p']),("offset".toList,.number 3)]),
    ("size".toList,.object [("inline".toList,.number 9),("block".toList,.number 12)])]

def weightPair (reader : SavedReader) (a b : JsonDatum) : Bool :=
  match reader with
  | .ocaml =>
    savedMeasure .ocaml .extent a && savedMeasure .ocaml .extent b &&
    match a,b with
    | .number x,.number y => !decide (min x y ≤ 0)
    | _,_ => false
  | _ => savedMeasure reader .dimension a && savedMeasure reader .dimension b

def pictureWeights (reader : SavedReader) : Option JsonDatum → Option (Nat × Nat)
  | none => some (2,1)
  | some (.array [a,b]) => do
    guard (weightPair reader a b)
    return (← readOrdinal (some a),← readOrdinal (some b))
  | _ => none

def wrapClearance (reader : SavedReader) (em : Nat) (gap : Option Nat) : Nat :=
  match reader with
  | .rust => gap.getD em
  | _ => match gap with | some width => width | none => em

def wrapSettings (reader : SavedReader) (em : Nat) (value : JsonDatum) : Option WrapSettings := do
  guard (closedInput ["side","gap","minimum_cells"] value)
  let side ← ruleString (noteField "side" value)
  guard (["inline-start","inline-end"].contains side)
  let gap ← optionalUnit reader .extent value "gap"
  let least ← optionalUnit reader .dimension value "minimum_cells"
  let distance := wrapClearance reader em gap
  return ⟨side,distance,least.getD 9⟩

def zeroClearance : JsonDatum :=
  .object [("side".toList,.text "inline-end".toList),("gap".toList,.number 0)]

def pictureWrap (reader : SavedReader) (em : Nat) (value : JsonDatum) : Option (Option WrapSettings) :=
  match noteMember "wrap" value with
  | none => some none
  | some settings => (wrapSettings reader em settings).map some

def readPicture (reader : SavedReader) (em : Nat) (value : JsonDatum) : Option PreparedPicture := do
  guard (closedInput ["id","anchor","size","weight","wrap"] value)
  let mark ← attachmentMark reader value
  let size := noteField "size" value
  guard (savedSize reader size)
  let weights ← pictureWeights reader (noteMember "weight" value)
  let wrap ← pictureWrap reader em value
  return ⟨mark,noteNumber "inline" size,noteNumber "block" size,weights,wrap⟩

def rowDepth (reader : SavedReader) (value : JsonDatum) : Option Nat := do
  guard (savedMeasure reader .dimension value)
  readOrdinal (some value)

def tableGroup (reader : SavedReader) : Option JsonDatum → Option (List Nat)
  | none => some []
  | some (.array values) => values.mapM (rowDepth reader)
  | _ => none

def dataRows (reader : SavedReader) (value : Option JsonDatum) : Option (List Nat) := do
  if (reader matches .haskell) && value.isNone then return ← none
  let rows ← tableGroup reader value
  guard (!rows.isEmpty)
  return rows

def groupDepth (reader : SavedReader) (rows : List Nat) : Nat :=
  match reader with
  | .ocaml => rows.foldl Nat.add 0
  | .rust => rows.foldr Nat.add 0
  | _ => rows.sum

def tableChoice (reader : SavedReader) (value : JsonDatum) (key normal extra : String) : Option Bool :=
  match noteMember key value with
  | none => some false
  | some field => do
    let selected ← ruleString field
    match reader with
    | .ocaml | .haskell =>
      if selected == normal then return false
      if selected == extra then return true
      none
    | _ =>
      guard (selected == normal || selected == extra)
      return selected == extra

def anchoredTable : JsonDatum :=
  .object [("id".toList,.text ['t']),("anchor".toList,.object
    [("block_id".toList,.text ['p']),("offset".toList,.number 0)]),
    ("inline".toList,.number 8),("rows".toList,.array [.number 9,.number 7]),
    ("caption".toList,.array [.number 5,.number 1]),("header".toList,.array [.number 2,.number 3]),
    ("gap".toList,.number 0),("repeat_header".toList,.text "every".toList),("split_rule".toList,.text "both".toList)]

def tableParts (reader : SavedReader) (value : JsonDatum) : Option (Nat × Nat × List Nat) :=
  let rows := dataRows reader (noteMember "rows" value)
  let caption := tableGroup reader (noteMember "caption" value)
  let header := tableGroup reader (noteMember "header" value)
  let total := groupDepth reader
  match reader with
  | .rust | .racket => do
    let body ← rows
    let title ← caption
    let heads ← header
    return (total title,total heads,body)
  | _ => do
    let title ← caption
    let heads ← header
    let body ← rows
    return (total title,total heads,body)

def readTable (reader : SavedReader) (value : JsonDatum) : Option PreparedTable := do
  guard (closedInput ["id","anchor","inline","rows","caption","header","gap","repeat_header","split_rule"] value)
  let mark ← attachmentMark reader value
  let width ← rowDepth reader (noteField "inline" value)
  let (caption,header,rows) ← tableParts reader value
  let gap ← optionalUnit reader .extent value "gap"
  let every ← tableChoice reader value "repeat_header" "page" "every"
  let both ← tableChoice reader value "split_rule" "continuation" "both"
  return ⟨mark,width,caption,header,rows,gap,every,both⟩

def pagedList {α : Type} (reader : SavedReader) (page : Bool) (missing invalid : String)
    (read : JsonDatum → Option α) (items : List JsonDatum) : Except String (List α) :=
  let parse := fun value => match read value with
    | none => Except.error invalid
    | some result => Except.ok result
  match reader with
  | .haskell =>
    if items.isEmpty || page then readAttachments parse items else .error missing
  | _ => readAttachments (fun value => if page then parse value else .error missing) items

def documentPictures (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) :
    Except String (List PreparedPicture) := do
  let items ← documentItems "illustrations" request
  let em := gridBodyCell (noteField "page" request)
  pagedList reader (notePage frame).isSome "an illustration requires a page" "invalid illustration"
    (readPicture reader em) items

def documentTables (reader : SavedReader) (request : JsonDatum) (frame : DocumentFrame) :
    Except String (List PreparedTable) := do
  let items ← documentItems "tables" request
  pagedList reader (notePage frame).isSome "a table requires a page" "invalid table" (readTable reader) items

def readAttachmentsAfterNotes (reader : SavedReader) (notes : List PreparedNote) (request : JsonDatum)
    (frame : DocumentFrame) : Except String Attachments := do
  let pictures ← documentPictures reader request frame
  let tables ← documentTables reader request frame
  return ⟨notes,pictures,tables⟩

def attachedRequest : JsonDatum :=
  .object [("illustrations".toList,.array [anchoredPicture]),("tables".toList,.array [anchoredTable])]

def attachmentAnswer (reader : SavedReader) (next : AttachmentContent) : NoteContent :=
  fun notes styles line id input =>
    match input with
    | .paragraph _ => next ⟨notes,[],[]⟩ styles line id input
    | .document request frame _ =>
      match readAttachmentsAfterNotes reader notes request frame with
      | .error reason => .inl (lineReason line reason)
      | .ok assets => next assets styles line id input

def attachmentRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : AttachmentContent) : List (List UInt8) → Transcript :=
  noteRun reader rows width ideograph (attachmentAnswer reader next)

def attachmentMessage : List UInt8 :=
  ("{\"id\":\"d\",\"protocol\":\"jlreq.conformance.document/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"horizontal-tb\",\"page\":{\"em\":8,\"characters_per_line\":4,\"lines_per_column\":12,\"columns\":1,\"line_gap\":3,\"column_gap\":0}," ++
   "\"blocks\":[{\"kind\":\"paragraph\",\"id\":\"p\"," ++
   "\"text\":{\"source\":\"日\",\"size\":{\"inline\":8,\"block\":8},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":8}]}}],\"notes\":[]," ++
   "\"illustrations\":[{\"id\":\"i\",\"size\":{\"inline\":9,\"block\":12}," ++
   "\"anchor\":{\"block_id\":\"p\",\"offset\":0},\"wrap\":{\"side\":\"inline-end\"}}]," ++
   "\"tables\":[{\"id\":\"t\",\"inline\":8,\"rows\":[9,7]," ++
   "\"anchor\":{\"block_id\":\"p\",\"offset\":0},\"header\":[2,3],\"caption\":[5,1],\"gap\":0,\"repeat_header\":\"every\",\"split_rule\":\"both\"}]}}\n").toUTF8.data.toList

def attachmentDomain (assets : Attachments) (request : BlockRequest) : Prop :=
  noteDomain assets.notes request ∧ match request with
  | .paragraph _ => assets.pictures = [] ∧ assets.tables = []
  | .document body frame _ => readAttachmentsAfterNotes .spec assets.notes body frame = .ok assets"#;

fn attachment_inputs(tree: &Tree) -> Result<(), Error> {
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/grid/illustration.rs")?,
        ILLUSTRATION_INPUT,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/page_plan/wrapping.rs")?,
        WRAPPED_INPUT,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/grid/cursor/table.rs")?,
        DIVIDABLE_INPUT,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/region/grid.rs")?,
        WRAPPING_UNIT,
    )?;
    tree.primitives(required(tree, PROTOCOL)?, DOCUMENT_VALUES)?;
    let pages = "crates/jlreq-conformance/src/footnotes.rs";
    tree.module_link(pages, "tables")?;
    tree.primitives(required(tree, pages)?, "use tables::PageTable;")?;
    tree.primitives(
        required(tree, "crates/jlreq-conformance/src/footnotes/tables.rs")?,
        TABLE_ADAPTER,
    )?;
    Definitions::read(tree, ATTACHMENTS, "Wire")?.check(ATTACHED_FIELDS)
}

const REFERENCE_RECORDS: &str = r"use std::collections::BTreeSet;
use crate::protocol::Indent;
pub(crate) use crate::protocol::{AnchorInput, TableInput};

#[derive(Clone, Copy)]
pub(crate) struct PageGrid {
    pub(crate) metrics: crate::protocol::PageMetrics,
    pub(crate) band: Option<crate::protocol::ParallelArea>,
}

pub(crate) type PageSettings = (PageGrid, crate::protocol::WritingMode, (u16, u16));

pub(crate) struct DocumentInput<'a, Grid = PageSettings> {
    pub(crate) labels: Option<LabelInput<'a>>,
    pub(crate) grid: Option<Grid>,
    pub(crate) blocks: Vec<DocumentBlock<'a>>,
    pub(crate) notes: Vec<NoteInput<'a>>,
    pub(crate) figures: Vec<FigureInput<'a>>,
    pub(crate) tables: Vec<TableInput<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heading {
    Block(crate::protocol::BlockHeading),
    Spanning(crate::protocol::SpanningHeading),
    Inline(crate::protocol::InlineHeading),
}

pub(crate) struct DocumentBlock<'a> {
    pub(crate) id: &'a str,
    pub(crate) paragraph: Value,
    pub(crate) heading: Option<Heading>,
    pub(crate) endnote: Option<EndnoteInput<'a>>,
}

type EndnoteInput<'a> = ((&'a str, usize), crate::protocol::Endnote);

pub(crate) struct NoteInput<'a> {
    pub(crate) side: bool,
    pub(crate) parallel: bool,
    pub(crate) id: &'a str,
    pub(crate) target: &'a str,
    pub(crate) byte: usize,
    pub(crate) paragraph: Value,
}

pub(crate) type FigureInput<'a> = (
    AnchorInput<'a>,
    crate::protocol::Illustration,
    Option<crate::protocol::Wrap>,
);";

const REFERENCE_FIELDS: &str = r#"def registeredIds (blocks : List PreparedBlock) (assets : Attachments) : List String :=
  blocks.map (·.id) ++ (assets.notes.map (·.block.id) ++
    (assets.pictures.map (·.mark.id) ++ assets.tables.map (·.mark.id)))

def insertKeys (seen : List String) : List String → Bool
  | [] => true
  | key :: rest => !seen.contains key && insertKeys (key :: seen) rest

def distinctKeys : List String → Nat
  | [] => 0
  | key :: rest => if key ∈ rest then distinctKeys rest else distinctKeys rest + 1

def documentDistinct (reader : SavedReader) (keys : List String) : Bool :=
  match reader with
  | .rust | .racket => insertKeys [] keys
  | .haskell => decide (keys.length = distinctKeys keys)
  | .ocaml => !decide (distinctKeys keys ≠ keys.length)
  | .spec => decide keys.Nodup

def requiresHeadingPage (role : RequestedRole) : Bool :=
  match role with
  | .heading .. | .shared .. => true
  | _ => false

def pageRolePresent (reader : SavedReader) (test : PreparedBlock → Bool) (blocks : List PreparedBlock) : Bool :=
  match reader with
  | .haskell => !(blocks.all fun block => !(test block))
  | _ => blocks.any test

def markedParagraph : PreparedBlock :=
  ⟨"p",.body,.object [("clusters".toList,.array [
    .object [("range".toList,.array [.number 0,.number 3])],
    .object [("range".toList,.array [.number 3,.number 6])]])]⟩

def markedEnding : PreparedBlock := ⟨"e",.endnote "p" 3 none 2 none,markedParagraph.text⟩

def roleIssue (reader : SavedReader) (line : Nat) (frame : DocumentFrame) (blocks : List PreparedBlock) :
    Option String :=
  if (notePage frame).isSome then none
  else if pageRolePresent reader (fun b => requiresHeadingPage b.role) blocks then
    some (lineReason line "a block heading needs a page grid")
  else if pageRolePresent reader PreparedBlock.endnote blocks then
    some (lineReason line "an endnote needs a page grid")
  else none

def markedTitle : PreparedBlock := ⟨"h",.shared false none none false,markedParagraph.text⟩

def referenceEntry (block : PreparedBlock) : ReferenceEntry :=
  let spans := match noteField "clusters" block.text with
    | .array cells => cells.map noteInterval
    | _ => []
  let target := match block.role with
    | .endnote key offset .. => some (key,offset)
    | _ => none
  ((block.id,requiresHeadingPage block.role,spans),target)

def referenceMember (reader : SavedReader) (marks : List (String × Nat)) (key : String × Nat) : Bool :=
  match reader with
  | .rust | .racket => marks.contains key
  | .ocaml => ((marks.filter (fun mark => mark.1 == key.1)).map Prod.snd).contains key.2
  | .haskell => marks.any fun mark => mark == key
  | .spec => decide (key ∈ marks)

def extendIndex (reader : SavedReader) (seen : List (String × Nat)) (entry : ReferenceEntry) :
    List (String × Nat) :=
  let prior := match reader with
    | .ocaml =>
      if entry.1.2.1 || entry.2.isSome then seen
      else seen.filter (fun point => point.1 != entry.1.1)
    | _ => seen
  prior ++ markBlock entry

def scanMarks (reader : SavedReader) (seen : List (String × Nat)) :
    List ReferenceEntry → Option (List (String × Nat))
  | [] => some seen
  | item :: rest =>
    if item.2.all (referenceMember reader seen) then scanMarks reader (extendIndex reader seen item) rest
    else none

def noteOrientation (frame : DocumentFrame) (note : PreparedNote) : Prop :=
  ∀ side, note.mode = .inl side → frame.vertical = side

def preparedSide : PreparedNote :=
  ⟨⟨"n",.body,noteExampleText⟩,"p",0,.inl true,2,paragraphStyle .spec noteExampleText⟩

def missingTarget (reader : SavedReader) (frame : DocumentFrame) (note : PreparedNote) : String :=
  match note.mode with
  | .inr _ => "a parallel note must reference the start of a body cluster"
  | .inl flag =>
    let side := match reader with
      | .rust => flag
      | _ => frame.vertical
    if side then "a sidenote must reference the start of a body cluster"
    else "a footnote must reference the start of a body cluster"

def allTargets (reader : SavedReader) (marks targets : List (String × Nat)) : Bool :=
  match reader with
  | .haskell => targets.all (referenceMember reader marks)
  | .spec => targets.all fun mark => decide (mark ∈ marks)
  | _ => !(targets.any fun mark => !(referenceMember reader marks mark))

def noteLookup (reader : SavedReader) (frame : DocumentFrame) (marks : List (String × Nat)) :
    List PreparedNote → Option String
  | [] => none
  | note :: notes =>
    if referenceMember reader marks (note.target,note.byte) then noteLookup reader frame marks notes
    else some (missingTarget reader frame note)

def markPair (mark : AttachmentMark) : String × Nat := (mark.target,mark.byte)

def objectLookup (reader : SavedReader) (frame : DocumentFrame) (marks : List (String × Nat))
    (assets : Attachments) : Option String :=
  if !allTargets reader marks (assets.pictures.map fun p => markPair p.mark) then some figureTarget
  else if !allTargets reader marks (assets.tables.map fun t => markPair t.mark) then some tableTarget
  else noteLookup reader frame marks assets.notes

def referencedContent : Attachments :=
  ⟨[preparedSide],[⟨⟨"i","p",0⟩,9,12,(2,1),none⟩],[⟨⟨"t","p",0⟩,8,6,5,[9,7],some 0,true,true⟩]⟩

def skipIndex (reader : SavedReader) (blocks : List PreparedBlock) (assets : Attachments) : Bool :=
  let empty := assets.notes.isEmpty && assets.pictures.isEmpty && assets.tables.isEmpty
  let ends := blocks.any PreparedBlock.endnote
  match reader with
  | .haskell | .spec => false
  | .rust => empty && blocks.all (fun b => !b.endnote)
  | .ocaml => !(ends || !empty)
  | .racket => !(ends || !assets.notes.isEmpty || !assets.pictures.isEmpty || !assets.tables.isEmpty)

def earlierReason : String := "an endnote must reference the start of an earlier body cluster"

def references (reader : SavedReader) (line : Nat) (frame : DocumentFrame)
    (blocks : List PreparedBlock) (assets : Attachments) : Option String := do
  if let some reason := roleIssue reader line frame blocks then return reason
  if !documentDistinct reader (registeredIds blocks assets) then return duplicateName
  if skipIndex reader blocks assets then return ← none
  match scanMarks reader [] (blocks.map referenceEntry) with
  | none => some earlierReason
  | some marks => objectLookup reader frame marks assets

def bodyIndex (blocks : List PreparedBlock) : List (String × Nat) :=
  (blocks.map referenceEntry).flatMap markBlock

def resolvedReferences (line : Nat) (frame : DocumentFrame) (blocks : List PreparedBlock)
    (assets : Attachments) : Prop :=
  roleIssue .spec line frame blocks = none ∧
  (registeredIds blocks assets).Nodup ∧
  endnoteTargets [] (blocks.map referenceEntry) = true ∧
  (assets.pictures.map fun p => markPair p.mark) ⊆ bodyIndex blocks ∧
  (assets.tables.map fun t => markPair t.mark) ⊆ bodyIndex blocks ∧
  (assets.notes.map fun n => (n.target,n.byte)) ⊆ bodyIndex blocks

def referenceAnswer (reader : SavedReader) (next : AttachmentContent) : AttachmentContent :=
  fun assets styles line id input =>
    match input with
    | .paragraph _ => next assets styles line id input
    | .document _ frame blocks =>
      match references reader line frame blocks assets with
      | some reason => .inl reason
      | none => next assets styles line id input

def referenceRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : AttachmentContent) : List (List UInt8) → Transcript :=
  attachmentRun reader rows width ideograph (referenceAnswer reader next)

def referenceDomain (assets : Attachments) (line : Nat) (request : BlockRequest) : Prop :=
  attachmentDomain assets request ∧ match request with
  | .paragraph _ => True
  | .document _ frame blocks => resolvedReferences line frame blocks assets"#;

fn document_references(tree: &Tree, production: &str) -> Result<(), Error> {
    tree.primitives(production, REFERENCE_RECORDS)?;
    Definitions::read(tree, REFERENCES, "Wire")?.check(REFERENCE_FIELDS)
}

pub(super) const CHECKED_DOCUMENT: &str = r"type PagePlacement = (jlreq_core::PageGrid, jlreq_core::WritingMode, (u16, u16));
type LayoutDocument<'a> = validation::DocumentInput<'a, PagePlacement>;

fn measured_area(band: protocol::ParallelArea) -> Result<jlreq_core::ParallelNoteArea, RunError> {
    use protocol::ParallelNoteEdge;
    let selected = match band.edge {
        ParallelNoteEdge::Head => jlreq_core::ParallelNoteEdge::Head,
        ParallelNoteEdge::Foot => jlreq_core::ParallelNoteEdge::Foot,
        ParallelNoteEdge::Right => jlreq_core::ParallelNoteEdge::Right,
        ParallelNoteEdge::ForeEdge => jlreq_core::ParallelNoteEdge::ForeEdge,
    };
    let mut area = jlreq_core::ParallelNoteArea::new(selected, band.cell, band.characters)?
        .with_line_gap(jlreq_core::BlockExtent::from_units(band.line_gap))?
        .with_note_gap(jlreq_core::BlockExtent::from_units(band.note_gap))?;
    if let Some(gap) = band.clearance {
        area = area.with_clearance(jlreq_core::InlineExtent::from_units(gap))?;
    }
    if band.spread {
        area = area.by_spread()?;
    }
    Ok(area)
}

fn measured_page(
    (page, direction, limits): validation::PageSettings,
) -> Result<PagePlacement, RunError> {
    let mode = match direction {
        protocol::WritingMode::HorizontalTb => jlreq_core::WritingMode::HorizontalTb,
        protocol::WritingMode::VerticalRl => jlreq_core::WritingMode::VerticalRl,
    };
    let body = page.metrics.body;
    let counts = jlreq_core::GridCounts {
        characters_per_line: body.counts.characters_per_line,
        lines_per_column: body.counts.lines_per_column,
        columns: body.counts.columns,
    };
    let grid = jlreq_core::PageGrid::new(body.em, counts)?;
    let mut grid = grid.with_gaps(
        jlreq_core::BlockExtent::from_units(body.line_gap),
        jlreq_core::InlineExtent::from_units(body.column_gap),
    )?;
    if let Some(band) = page.band {
        let area = measured_area(band)?;
        grid = grid.with_parallel_area(area)?;
    }
    Ok((grid, mode, limits))
}

fn checked_document(request: &Value) -> Result<LayoutDocument<'_>, RunError> {
    let input = read_document(request)?;
    check_paragraphs(&input)?;
    Ok(validation::DocumentInput {
        grid: input.grid.map(measured_page).transpose()?,
        labels: input.labels,
        blocks: input.blocks,
        notes: input.notes,
        figures: input.figures,
        tables: input.tables,
    })
}";

const DOCUMENT_DISPATCH: &str = r#"fn measured_size(size: protocol::Size) -> Result<jlreq_core::Size, RunError> {
    Ok(jlreq_core::Size::new(
        jlreq_core::InlineExtent::from_units(size.inline),
        jlreq_core::BlockExtent::from_units(size.block),
    )?)
}

const fn measured_position(edge: protocol::LabelPosition) -> jlreq_core::LabelPosition {
    use protocol::LabelPosition;
    match edge {
        LabelPosition::TopOuter => jlreq_core::LabelPosition::TopOuter,
        LabelPosition::TopCenter => jlreq_core::LabelPosition::TopCenter,
        LabelPosition::BottomOuter => jlreq_core::LabelPosition::BottomOuter,
        LabelPosition::BottomCenter => jlreq_core::LabelPosition::BottomCenter,
        LabelPosition::ForeEdge => jlreq_core::LabelPosition::ForeEdge,
    }
}

fn prepare_labels<'a>(
    (heads, folio, style, exceptions): validation::LabelInput<'a>,
    result: &Value,
) -> Result<PreparedLabels<'a>, RunError> {
    let header = measured_position(style.header);
    let footer = measured_position(style.footer);
    let number = folio.map(measured_size).transpose()?;
    let read_head = |(text, size)| measured_size(size).map(|size| (text, size));
    let odd = heads.odd.map(read_head).transpose()?;
    let even = heads.even.map(read_head).transpose()?;
    let layouts = [odd, even].map(|head| {
        let mut layout = jlreq_core::PageLabels::new(head.map(|(_, size)| size), number)
            .with_positions(header, footer);
        if let Some(value) = style.gap {
            layout = layout.with_gap(jlreq_core::BlockExtent::from_units(value));
        }
        if let Some(inset) = style.outer_inset {
            layout = layout.with_inset(inset == protocol::OuterInset::OneEm);
        }
        if style.narrow {
            layout = layout.with_narrow_pair();
        }
        if style.allow_adjacent {
            layout = layout.allow_adjacent_numbers();
        }
        layout
    });
    Ok(PreparedLabels {
        odd_head: odd,
        even_head: even,
        folio: number,
        layouts,
        edges: [header, footer],
        exceptions,
        objects: page_objects(result)?,
    })
}

fn document_response(request: &Value) -> Result<Value, RunError> {
    let mut input = checked_document(request)?;
    let labels = input.grid.zip(input.labels.take());
    let mut result = place_document(input)?;
    if let Some(((grid, mode, _), copy)) = labels.filter(|_| result.get("spreads").is_some()) {
        let plan = prepare_labels(copy, &result)?;
        let spreads = result
            .get_mut("spreads")
            .and_then(Value::as_array_mut)
            .ok_or("invalid spreads")?;
        for spread in spreads {
            let pages = spread
                .get_mut("pages")
                .and_then(Value::as_array_mut)
                .ok_or("missing spread pages")?;
            for leaf in pages {
                if let Some((first, code)) = label_leaf(leaf, (grid, mode), &plan)? {
                    let id = result
                        .get("lines")
                        .and_then(|rows| rows.get(first))
                        .and_then(|row| row.get("block_id"))
                        .ok_or("missing first block")?;
                    return Ok(json!({"refusal":{"block_id":id,"code":code,"range":[0,0]}}));
                }
            }
        }
    }
    Ok(result)
}

fn place_document(input: LayoutDocument<'_>) -> Result<Value, RunError> {
    let grid = input.grid.map(|(page, mode, _)| {
        let (width, height) = page.dimensions(mode);
        json!({"width": width, "height": height, "line_extent": page.line_extent().units()})
    });

    if let Some(geometry) = grid.as_ref().filter(|_| !input.blocks.is_empty()) {
        return footnotes::paginate(&input, geometry);
    }

    text_response(input, grid.as_ref())
}"#;

const PREFLIGHT_FIELDS: &str = r#"def pageFields (value : JsonDatum) : Bool :=
  constructDomain true value && offsetDomain value

def pageBuild (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (value : JsonDatum) : Except String (Option Nat) :=
  match pagePreflight reader (appendixPairs rows) value with
  | some reason => .error reason
  | none => .ok (callerOffset reader rows width ideograph value)

def pageFormula : JsonDatum :=
  let span (n : Int) := JsonDatum.object [("range".toList,.array [.number n,.number (n+1)]),
    ("advance".toList,.number 8)]
  .object [("source".toList,.text ['a','+']),("clusters".toList,.array [span 0,span 1]),
    ("constructs".toList,.array [.object [("kind".toList,.text "formula".toList),
      ("range".toList,.array [.number 0,.number 2])]]),
    ("breaks".toList,.array [.object
      [("offset".toList,.number 1),("kind".toList,.text "mandatory".toList)]])]

def scanBuilders (build : JsonDatum → Except String (Option Nat)) :
    List JsonDatum → Except String (List (Option Nat))
  | [] => .ok []
  | value :: tail => do
    let point ← build value
    let rest ← scanBuilders build tail
    return point :: rest

def validationIssue (reader : SavedReader) (check : JsonDatum → Option String)
    (body notes : List JsonDatum) : Option String :=
  match reader with
  | .haskell | .racket => (body.findSome? check).orElse fun _ => notes.findSome? check
  | _ => (body ++ notes).findSome? check

def documentBuild (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (body notes : List JsonDatum) : Except String (List (Option Nat)) :=
  let build := pageBuild reader rows width ideograph
  match reader with
  | .spec => scanBuilders build (body ++ notes)
  | .ocaml => do
    let paragraphs ← scanBuilders build body
    let attached ← scanBuilders build notes
    return paragraphs ++ attached
  | _ =>
    match validationIssue reader (pagePreflight reader (appendixPairs rows)) body notes with
    | some reason => .error reason
    | none => .ok ((body ++ notes).map (callerOffset reader rows width ideograph))

def unstoppedTab : JsonDatum :=
  .object [("source".toList,.text ['\t']),("clusters".toList,.array [
    .object [("range".toList,.array [.number 0,.number 1]),("advance".toList,.number 8)]])]

def routeLayout (reader : SavedReader) (grid : RequestedGrid) (blocks : List PreparedBlock) : LayoutRoute :=
  match grid with
  | .page geometry columns =>
    let active := match reader with
      | .racket => match blocks with | _ :: _ => true | [] => false
      | .rust | .haskell | .ocaml => !blocks.isEmpty
      | .spec => decide (0 < blocks.length)
    if active then .paginated geometry columns else .continuous (some geometry)
  | _ => .continuous none

def selectLayout (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (assets : Attachments) :
    BlockRequest → Except String (LayoutRoute × List (Option Nat))
  | .paragraph _ => .ok (.paragraph,[])
  | .document _ frame blocks => do
    let points ← documentBuild reader rows width ideograph (blocks.map (·.text)) (assets.notes.map (·.block.text))
    return (routeLayout reader frame.grid blocks,points)

def emptyPage : BlockRequest := .document noteDocument noteFrame []

def emptyAssets : Attachments := ⟨[],[],[]⟩

def standaloneReady (rows : ClassRows) (width : Char → Option Char) : BlockRequest → Prop
  | .paragraph value => builderIssue .spec (appendixPairs rows) value = none ∧
      callerOffset .spec rows width (fun _ => false) value = none
  | .document .. => True

def preflightAnswer (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : LayoutContent) : AttachmentContent :=
  fun assets styles line id input =>
    match selectLayout reader rows width ideograph assets input with
    | .error message => .inl message
    | .ok (route,points) => next route points assets styles line id input

def preflightRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (next : LayoutContent) : List (List UInt8) → Transcript :=
  referenceRun reader rows width ideograph (preflightAnswer reader rows width ideograph next)

def layoutDomain (rows : ClassRows) (width : Char → Option Char) (route : LayoutRoute)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (input : BlockRequest) : Prop :=
  referenceDomain assets line input ∧ standaloneReady rows width input ∧
  selectLayout .spec rows width (fun _ => false) assets input = .ok (route,points)"#;

fn document_dispatch(tree: &Tree) -> Result<(), Error> {
    tree.primitives(required(tree, ROOT)?, CHECKED_DOCUMENT)?;
    tree.primitives(required(tree, ROOT)?, DOCUMENT_DISPATCH)?;
    Definitions::read(tree, PREFLIGHT, "Wire")?.check(PREFLIGHT_FIELDS)
}

const CONTINUOUS_DOCUMENT: &str = r#"fn spreads_json(positions: &[PagePosition]) -> Result<Vec<Value>, RunError> {
    let mut spreads = Vec::new();
    let mut cursor = 0_usize;
    let mut leaves = Vec::new();
    let mut next = 1_usize;
    for rows in positions.chunk_by(|a, b| a.page() == b.page()) {
        let position = rows.first().ok_or("empty page")?;
        for number in next..position.page() {
            let same_side = number % 2 == position.page() % 2;
            let side = if same_side == position.is_left() {
                "left"
            } else {
                "right"
            };
            let blank = json!({"number":number,"side":side,"columns":[]});
            leaves.push((number.div_euclid(2), blank));
        }
        leaves.push((position.spread(), page_json(rows, &mut cursor)?));
        next = position.page().checked_add(1).ok_or("too many pages")?;
    }
    for spread in leaves.chunk_by(|a, b| a.0 == b.0) {
        let (index, _) = spread.first().ok_or("empty spread")?;
        let pages = spread.iter().map(|(_, page)| page).collect::<Vec<_>>();
        spreads.push(json!({"index":index, "pages":pages}));
    }
    Ok(spreads)
}

fn text_response(input: LayoutDocument<'_>, grid: Option<&Value>) -> Result<Value, RunError> {
    let mut rows = Vec::new();
    let mut diagnostics = Vec::new();

    for block in input.blocks {
        let id = block.id;
        let layout = match compose_block(&block.paragraph) {
            Ok(layout) => layout,
            Err(Unanswered::Refused { code, range }) => {
                return Ok(
                    json!({"refusal":{"block_id":id, "code":code, "range":[range.start,range.end]}}),
                );
            },
            Err(Unanswered::Invalid(error)) => return Err(error.into()),
        };

        let answer = layout_json(&layout);
        let lines = answer
            .get("lines")
            .and_then(Value::as_array)
            .ok_or("missing lines")?;
        rows.extend(
            lines
                .iter()
                .map(|line| json!({"block_id": id, "line": line})),
        );
        let notes = answer
            .get("diagnostics")
            .and_then(Value::as_array)
            .ok_or("missing diagnostics")?;
        diagnostics.extend(
            notes
                .iter()
                .map(|note| json!({"block_id": id, "diagnostic": note})),
        );
    }
    let spreads = spreads_json(&[])?;
    Ok(json!({"grid": grid, "lines": rows, "spreads": spreads, "diagnostics": diagnostics}))
}"#;

const CONTINUOUS_FIELDS: &str = r#"def blockIdField : String := "block_id"

def tagItem (id key : String) (value : JsonDatum) : JsonDatum :=
  .object [(blockIdField.toList,.text id.toList),(key.toList,value)]

def storeItems (reader : SavedReader) (id key : String) (prior items : List JsonDatum) : List JsonDatum :=
  let tag := tagItem id key
  match reader with
  | .rust | .spec => prior ++ items.map tag
  | .haskell => (items.map tag).reverse ++ prior
  | .ocaml | .racket => items.foldl (fun acc item => tag item :: acc) prior

def restoreItems (reader : SavedReader) (items : List JsonDatum) : List JsonDatum :=
  match reader with
  | .rust | .spec => items
  | .haskell | .ocaml | .racket => items.reverse

def storeRows (reader : SavedReader) (id : String) (prior output : ParagraphRows) : ParagraphRows :=
  (storeItems reader id "line" prior.1 output.1,storeItems reader id "diagnostic" prior.2 output.2)

def restoreRows (reader : SavedReader) (state : ParagraphRows) : ParagraphRows :=
  (restoreItems reader state.1,restoreItems reader state.2)

inductive ParagraphIssue where
  | fatal (message : String)
  | exhausted

def transitionCode : String := "compose.transition-limit"

def transitionEnd (input : JsonDatum) : Nat :=
  (String.ofList (inputChars input)).utf8ByteSize

inductive BlockStop where
  | blocked (point : Nat)
  | exhausted (size : Nat)

abbrev ContinuousResult := (String × BlockStop) ⊕ ParagraphRows

abbrev RowComposer := JsonDatum → Except ParagraphIssue ParagraphRows

def collectRows (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows) :
    List ContinuousJob → Except String ContinuousResult
  | [] => .ok (.inr (restoreRows reader prior))
  | (block,some point) :: _ => .ok (.inl (block.id,.blocked point))
  | (block,none) :: rest =>
    match compose block.text with
    | .error (.fatal message) => .error message
    | .error .exhausted => .ok (.inl (block.id,.exhausted (transitionEnd block.text)))
    | .ok output => collectRows reader compose (storeRows reader block.id prior output) rest

def exampleRows : RowComposer := fun value => .ok ([value,.number 2],[.number 3])

def composedPrefix (compose : RowComposer) (jobs : List ContinuousJob) : Bool :=
  jobs.all fun (block,point) => point.isNone && (compose block.text).isOk

def assembledGroups (outputs : List (String × ParagraphRows)) : ParagraphRows :=
  (outputs.flatMap fun output => output.2.1.map (tagItem output.1 "line"),
   outputs.flatMap fun output => output.2.2.map (tagItem output.1 "diagnostic"))

def pairedGroups : List (PreparedBlock × ParagraphRows) :=
  [ (markedParagraph,([markedParagraph.text,.number 2],[.number 3])),
    (markedEnding,([markedEnding.text,.number 2],[.number 3])) ]

def continuousExample : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("line_extent".toList,.number 30),
    ("blocks".toList,.array [noteParagraph markedNote])]

def continuousFrame : DocumentFrame := ⟨true,.continuous,30,[noteParagraph markedNote]⟩

def replyGrid : Option GridSize → JsonDatum
  | none => .null
  | some (width,height,extent) => .object [("width".toList,.number width),
    ("height".toList,.number height),("line_extent".toList,.number extent)]

def continuousFields (reader : SavedReader) (geometry : Option GridSize) (rows : ParagraphRows) :
    List (List Char × JsonDatum) :=
  let grid := ("grid".toList,replyGrid geometry)
  let lines := ("lines".toList,JsonDatum.array rows.1)
  let spreads := ("spreads".toList,JsonDatum.array [])
  let reports := ("diagnostics".toList,JsonDatum.array rows.2)
  match reader with
  | .ocaml | .racket => [grid,reports,lines,spreads]
  | _ => [grid,lines,spreads,reports]

def blockRefusal (reader : SavedReader) (id : String) (point : Nat) : JsonDatum :=
  let bounds := match reader with
    | .rust | .haskell => rangeReply (point,point)
    | .ocaml | .racket | .spec => JsonDatum.array [.number point,.number point]
  .object [("refusal".toList,.object [(blockIdField.toList,.text id.toList),
    ("code".toList,.text refusedCode.toList),("range".toList,bounds)])]

def continuousBody (reader : SavedReader) (geometry : Option GridSize) : ContinuousResult → JsonDatum
  | .inl (id,.blocked point) => blockRefusal reader id point
  | .inl (id,.exhausted size) =>
    .object [("refusal".toList,.object [(blockIdField.toList,.text id.toList),
      ("code".toList,.text transitionCode.toList),("range".toList,rangeReply (0,size))])]
  | .inr rows => .object (continuousFields reader geometry rows)

def documentRecord (reader : SavedReader) (id : String) (response : JsonDatum) : String :=
  compactJson reader (replyEnvelope reader documentProtocol id response)

def continuousDomain (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum) : Prop :=
  (∃ frame item block, frame.grid = RequestedGrid.continuous ∧
    readBlock .spec (paragraphFields .spec (readStyle .spec) true) frame item = .ok block ∧
    block.text = value) ∧ pageBuild .spec rows width (fun _ => false) value = .ok none

def continuousOutput (reader : SavedReader) (compose : RowComposer) (id : String) (geometry : Option GridSize)
    (jobs : List ContinuousJob) : String ⊕ String :=
  match collectRows reader compose ([],[]) jobs with
  | .error reason => .inl reason
  | .ok result => .inr (documentRecord reader id (continuousBody reader geometry result))

def remainingLayout (rows : ClassRows) (width : Char → Option Char) (route : LayoutRoute)
    (points : List (Option Nat)) (assets : Attachments) (line : Nat) (input : BlockRequest) : Prop :=
  layoutDomain rows width route points assets line input ∧
    match route with
    | .continuous _ => False
    | _ => True

def continuousAnswer (reader : SavedReader) (compose : RowComposer) (next : LayoutContent) : LayoutContent :=
  fun route points assets styles line id input =>
    match route,input with
    | .continuous geometry,.document _ _ blocks => continuousOutput reader compose id geometry (blocks.zip points)
    | _,_ => next route points assets styles line id input

def continuousRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (compose : RowComposer) (next : LayoutContent) : List (List UInt8) → Transcript :=
  preflightRun reader rows width ideograph (continuousAnswer reader compose next)

def continuousMessage : List UInt8 :=
  ("{\"id\":\"文\",\"protocol\":\"jlreq.conformance.document/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"vertical-rl\",\"line_extent\":30," ++
   "\"blocks\":[{\"kind\":\"paragraph\",\"id\":\"n\",\"text\":{\"source\":\"注\",\"frame\":\"full-em\",\"size\":{\"inline\":6,\"block\":6},\"clusters\":[{\"range\":[0,3],\"advance\":6}]}}]}}\n").toUTF8.data.toList"#;

fn continuous_layout(tree: &Tree) -> Result<(), Error> {
    tree.primitives(required(tree, ROOT)?, CONTINUOUS_DOCUMENT)?;
    Definitions::read(tree, CONTINUOUS, "Wire")?.check(CONTINUOUS_FIELDS)
}

const PARAGRAPH_OUTPUT: &str = r#"pub(crate) fn layout_json(layout: &jlreq_core::Layout) -> Value {
    json!({
        "lines": layout.lines().iter().map(|line| json!({
            "range": [line.range().start, line.range().end],
            "inline_origin": line.inline_origin().units(),
            "block_origin": line.block_origin().units(),
            "inline_extent": line.inline_extent().units(),
            "block_extent": line.block_extent().units(),
            "clusters": line.clusters().iter().map(|placement| json!({
                "origin": match placement.origin() {
                    jlreq_core::PlacementOrigin::Cluster(ordinal) => json!({"cluster": ordinal}),
                    jlreq_core::PlacementOrigin::Construct(ordinal) => json!({"construct": ordinal}),
                },
                "range": [placement.range().start, placement.range().end],
                "inline": placement.inline().units(),
                "block": placement.block().units(),
                "advance": placement.advance().units(),
                "size": size_json(placement.size()),
                "frame": frame_name(placement.frame()),
                "writing_mode": writing_mode_name(placement.writing_mode()),
                "transform": transform_name(placement.transform()),
            })).collect::<Vec<_>>(),
            "attachments": line.attachments().iter().map(|attachment| json!({
                "construct": attachment.construct(),
                "range": [attachment.range().start, attachment.range().end],
                "inline": attachment.inline().units(),
                "block": attachment.block().units(),
                "advance": attachment.advance().units(),
                "size": size_json(attachment.size()),
                "writing_mode": writing_mode_name(attachment.writing_mode()),
                "transform": transform_name(attachment.transform()),
                "symbol": attachment.symbol().map(|symbol| symbol.to_string()),
            })).collect::<Vec<_>>(),
            "trims": line.trims().iter().map(|trim| json!({
                "cluster": trim.cluster(),
                "amount": trim.amount().units(),
                "side": match trim.side() {
                    jlreq_core::TrimSide::Before => "before",
                    jlreq_core::TrimSide::After => "after",
                },
                "rule": trim.jlreq().to_string(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "diagnostics": layout.diagnostics().iter().map(|diagnostic| json!({
            "code": diagnostic.code(),
            "severity": match diagnostic.severity() {
                jlreq_core::Severity::Info => "info",
                jlreq_core::Severity::Warning => "warning",
                jlreq_core::Severity::Error => "error",
            },
            "range": diagnostic.range().map(|range| [range.start, range.end]),
            "jlreq": diagnostic.jlreq().map(|address| address.to_string()),
        })).collect::<Vec<_>>(),
    })
}

fn size_json(size: Size) -> Value {
    json!({"inline": size.inline().units(), "block": size.block().units()})
}

const fn frame_name(frame: Frame) -> &'static str {
    match frame {
        Frame::FullEm => "full-em",
        Frame::Proportional => "proportional",
        Frame::HalfEm => "half-em",
        _ => "unknown",
    }
}

const fn writing_mode_name(mode: WritingMode) -> &'static str {
    match mode {
        WritingMode::HorizontalTb => "horizontal-tb",
        WritingMode::VerticalRl => "vertical-rl",
    }
}

const fn transform_name(transform: CoordinateTransform) -> &'static str {
    match transform {
        CoordinateTransform::Identity => "identity",
        CoordinateTransform::RotateClockwise => "rotate-clockwise",
        CoordinateTransform::TateChuYoko => "tate-chu-yoko",
    }
}"#;

const OUTPUT_FIELDS: &str = r#"def outputLimit (value : Int) : Int :=
  if value < -2147483648 then -2147483648 else if value > 2147483647 then 2147483647 else value

def storedUnit (reader : SavedReader) (field : OutputMeasure) (value : Int) : Int :=
  match reader,field with
  | .rust,_ | .ocaml,.coordinate | .ocaml,.size | .racket,.size => outputLimit value
  | _,_ => value

def writeUnit (reader : SavedReader) (field : OutputMeasure) (value : Int) : JsonDatum :=
  let raw := storedUnit reader field value
  .number (match reader,field with
    | .haskell,_ => max (-2147483648) (min 2147483647 raw)
    | .racket,.coordinate | .racket,.depth | .ocaml,.depth => outputLimit raw
    | .spec,_ => outputLimit value
    | _,_ => raw)

def frameLabel (reader : SavedReader) (frame : RowFrame) : JsonDatum :=
  .text (match reader,frame with
    | .racket,.full => "full-em"
    | .racket,.proportional => "proportional"
    | .racket,_ => "half-em"
    | _,.full => "full-em"
    | _,.proportional => "proportional"
    | _,.half => "half-em").toList

def transformLabel (reader : SavedReader) (transform : RowTransform) : JsonDatum :=
  .text (match reader,transform with
    | .racket,.clockwise => "rotate-clockwise"
    | .racket,.upright => "tate-chu-yoko"
    | .racket,_ => "identity"
    | _,.identity => "identity"
    | _,.clockwise => "rotate-clockwise"
    | _,.upright => "tate-chu-yoko").toList

def axisLabel (reader : SavedReader) (vertical : Bool) : JsonDatum :=
  .text (match reader with
    | .racket => if vertical then "vertical-rl" else "horizontal-tb"
    | _ => if !vertical then "horizontal-tb" else "vertical-rl").toList

def rowBoxExample : RowBox := ⟨(3,6),8,-1,4,(4,8),false,.upright⟩

def outputDimensions (reader : SavedReader) (size : Int × Int) : JsonDatum :=
  .object [("inline".toList,writeUnit reader .size size.1),("block".toList,writeUnit reader .size size.2)]

def boxFields (reader : SavedReader) (box : RowBox) : List (List Char × JsonDatum) :=
  [("range".toList,rangeReply box.range),("inline".toList,writeUnit reader .coordinate box.along),
   ("block".toList,writeUnit reader .coordinate box.across),("advance".toList,writeUnit reader .coordinate box.advance),
   ("size".toList,outputDimensions reader box.size)]

def axisFields (reader : SavedReader) (box : RowBox) : List (List Char × JsonDatum) :=
  [("writing_mode".toList,axisLabel reader box.vertical),("transform".toList,transformLabel reader box.turn)]

def outputCluster (reader : SavedReader) (item : OutputCluster) : JsonDatum :=
  let origin := JsonDatum.object [("cluster".toList,.number item.ordinal)]
  .object ([("origin".toList,origin)] ++ boxFields reader item.box ++
    [("frame".toList,frameLabel reader item.frame)] ++ axisFields reader item.box)

def outputSymbol (reader : SavedReader) (symbol : Option Char) : JsonDatum :=
  match reader,symbol with
  | .haskell,some value => .text (value :: [])
  | .racket,some value | .ocaml,some value | .rust,some value => .text (String.singleton value).toList
  | .spec,some value => .text [value]
  | _,none => .null

def outputAttachment (reader : SavedReader) (item : OutputAttachment) : JsonDatum :=
  .object ([("construct".toList,.number item.construct)] ++ boxFields reader item.box ++
    axisFields reader item.box ++ [("symbol".toList,outputSymbol reader item.symbol)])

def outputTrim (reader : SavedReader) (trim : OutputTrim) : JsonDatum :=
  let side := if trim.before then "before" else "after"
  .object [("cluster".toList,.number trim.ordinal),("amount".toList,writeUnit reader .coordinate trim.amount),
    ("side".toList,.text side.toList),("rule".toList,.text trim.rule.toList)]

def warningFields : RowWarning → String × String
  | .overfull => ("layout.overfull","3.8.1")
  | .widow => ("layout.widow","3.5.4")
  | .frame => ("layout.frame-contradicts-advance","3.1.2")

def reportLabels (reader : SavedReader) (kind : RowWarning) : String × String :=
  match reader,kind with
  | .racket,.frame => ("layout.frame-contradicts-advance","3.1.2")
  | .racket,.overfull => ("layout.overfull","3.8.1")
  | .racket,_ => ("layout.widow","3.5.4")
  | _,_ => warningFields kind

def outputDiagnostic (reader : SavedReader) (item : RowDiagnostic) : JsonDatum :=
  let labels := reportLabels reader item.kind
  let range := match reader with
    | .rust | .ocaml | .haskell => (some item.range).map rangeReply |>.getD .null
    | _ => rangeReply item.range
  .object [("code".toList,.text labels.1.toList),("severity".toList,.text "warning".toList),
    ("range".toList,range),("jlreq".toList,.text labels.2.toList)]

def outputArray {α : Type} (reader : SavedReader) (write : α → JsonDatum) (items : List α) : List JsonDatum :=
  match reader with
  | .racket => (items.foldl (fun acc item => write item :: acc) []).reverse
  | _ => items.map write

def outputLineExample : OutputLine :=
  ⟨(3,6),(8,-1),(4,8),[⟨1,rowBoxExample,.half⟩],[⟨0,rowBoxExample,some '﹅'⟩],[⟨1,4,true,"3.1.5"⟩]⟩

def outputLine (reader : SavedReader) (line : OutputLine) : JsonDatum :=
  .object [("range".toList,rangeReply line.range),
    ("inline_origin".toList,writeUnit reader .coordinate line.origin.1),
    ("block_origin".toList,writeUnit reader .coordinate line.origin.2),
    ("inline_extent".toList,writeUnit reader .coordinate line.extent.1),
    ("block_extent".toList,writeUnit reader .depth line.extent.2),
    ("clusters".toList,.array (outputArray reader (outputCluster reader) line.clusters)),
    ("attachments".toList,.array (outputArray reader (outputAttachment reader) line.attachments)),
    ("trims".toList,.array (outputArray reader (outputTrim reader) line.trims))]

def composedExample : ComposedParagraph := ⟨[outputLineExample],[⟨.overfull,(3,6)⟩,⟨.frame,(3,6)⟩]⟩

def paragraphRows (reader : SavedReader) (result : ComposedParagraph) : ParagraphRows :=
  (outputArray reader (outputLine reader) result.lines,outputArray reader (outputDiagnostic reader) result.reports)

def standaloneBody (reader : SavedReader) (result : ComposedParagraph) : JsonDatum :=
  let rows := paragraphRows reader result
  .object [("lines".toList,.array rows.1),("diagnostics".toList,.array rows.2)]

def standaloneRecord (reader : SavedReader) (id : String) (result : ComposedParagraph) : String :=
  compactJson reader (replyEnvelope reader paragraphProtocol id (standaloneBody reader result))

def composeRows (reader : SavedReader) (engine : ParagraphEngine) : RowComposer := fun value =>
  match engine value with
  | .error message => .error message
  | .ok result => .ok (paragraphRows reader result)

abbrev ParagraphEngine := JsonDatum → Except ParagraphIssue ComposedParagraph

def standaloneAnswer (reader : SavedReader) (engine : ParagraphEngine) (id : String) (value : JsonDatum) :
    String ⊕ String :=
  match engine value with
  | .error (.fatal message) => .inl message
  | .error .exhausted =>
    .inr (compactJson reader (replyEnvelope reader paragraphProtocol id
      (refusalBody transitionCode (rangeReply (0,transitionEnd value)))))
  | .ok result => .inr (standaloneRecord reader id result)

def compositionDomain (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum) : Prop :=
  (assignedDomain (.paragraph value) ∧ standaloneReady rows width (.paragraph value)) ∨
    continuousDomain rows width value

def paragraphAnswer (reader : SavedReader) (engine : ParagraphEngine) (pages : LayoutContent) : LayoutContent :=
  fun route points assets styles line id request =>
    match request with
    | .paragraph value => standaloneAnswer reader engine id value
    | .document .. => pages route points assets styles line id request

def paragraphRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (engine : ParagraphEngine) (pages : LayoutContent) : List (List UInt8) → Transcript :=
  continuousRun reader rows width ideograph (composeRows reader engine) (paragraphAnswer reader engine pages)

def paragraphMessages : List UInt8 :=
  ("{\"id\":\"段\",\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"request\":{\"writing_mode\":\"vertical-rl\",\"line_extent\":30," ++
   "\"source\":\"注\",\"frame\":\"full-em\",\"size\":{\"inline\":6,\"block\":6},\"clusters\":[{\"range\":[0,3],\"advance\":6}]}}\n").toUTF8.data.toList ++ continuousMessage"#;

fn paragraph_output(tree: &Tree) -> Result<(), Error> {
    tree.primitives(
        required(
            tree,
            "crates/jlreq-conformance/src/sample_engine/protocol.rs",
        )?,
        PARAGRAPH_OUTPUT,
    )?;
    Definitions::read(tree, LAYOUT_ROWS, "Wire")?.check(OUTPUT_FIELDS)
}

const PICTURE_ORDER: &str = r#"def pictureBlocked (reader : SavedReader) (blocks : List PreparedBlock) (name : String) : Bool :=
  blocks.any fun b => b.id == name &&
    match reader with
    | .haskell | .ocaml => match b.role with | .body => false | _ => true
    | .racket => requiresHeadingPage b.role
    | .rust | .spec => false

def pictureDepth (reader : SavedReader) (em gap lines : Nat) : Nat :=
  match reader with
  | .rust | .spec => em * lines + gap * (lines - 1)
  | .haskell | .ocaml | .racket => (((lines : Int) - 1) * (em + (gap : Int)) + em).toNat

def pictureFlag (reader : SavedReader) (blocks : List PreparedBlock)
    (width depth : Nat) (p : PreparedPicture) : Bool :=
  match reader with
  | .rust => if p.depth > depth ∨ p.inline > width then true else !(decide (p.depth ≤ depth))
  | .haskell | .ocaml | .racket =>
    decide (p.inline > width) || decide (p.depth > depth) ||
      (p.wrap.isSome && pictureBlocked reader blocks p.mark.target)
  | .spec => decide (p.inline > width ∨ p.depth > depth)

def touchingPicture : PreparedPicture :=
  ⟨⟨"fit","p",3⟩,32,92,(2,1),some ⟨"inline-start",4,1⟩⟩

def pictureScan (reader : SavedReader) (flag : PreparedPicture → Bool)
    (pictures : List PreparedPicture) : Except String (Option String) :=
  match reader with
  | .rust => .ok (pictures.findSome? fun p => if flag p then some p.mark.id else none)
  | .haskell =>
    if pictures.any flag then
      match pictures.filter flag with
      | p :: _ => .ok (some p.mark.id)
      | [] => .error "missing illustration"
    else .ok none
  | .ocaml | .racket | .spec => .ok ((pictures.find? flag).map (·.mark.id))

def boundaryPictures : List PreparedPicture :=
  [touchingPicture,⟨⟨"wide","p",0⟩,33,92,(2,1),none⟩,⟨⟨"deep","p",3⟩,32,93,(2,1),none⟩]

def firstPicture (reader : SavedReader) (blocks : List PreparedBlock) (width em gap lines : Nat)
    (pictures : List PreparedPicture) : Except String (Option String) :=
  pictureScan reader (pictureFlag reader blocks width (pictureDepth reader em gap lines)) pictures

def boundaryAssets : Attachments := ⟨[],boundaryPictures,[]⟩

def pictureRefusal (reader : SavedReader) (name : String) : JsonDatum :=
  let bounds := match reader with
    | .haskell => rangeReply (0,0)
    | .rust | .ocaml | .racket | .spec => JsonDatum.array [.number 0,.number 0]
  .object [("refusal".toList,.object [(blockIdField.toList,.text name.toList),
    ("code".toList,.text "layout.illustration-does-not-fit".toList),("range".toList,bounds)])]

def pictureChoice (reader : SavedReader) (blocks : List PreparedBlock)
    (pictures : List PreparedPicture) (issue : Except String (Option String)) : Except String (Option String) :=
  match reader,blocks,issue with
  | .ocaml,[],.ok none | .racket,[],.ok none =>
    match pictures with
    | [] => .error "missing illustration"
    | p :: _ => .ok (some p.mark.id)
  | _,_,_ => issue

def pageViolation (width : Nat) (body : JsonDatum) (assets : Attachments) : Option PreparedPicture :=
  let page := noteField "page" body
  let em := noteNumber "em" page
  let gap := noteNumber "line_gap" page
  let lines := noteNumber "lines_per_column" page
  assets.pictures.find? fun p => decide (p.inline > width ∨ p.depth > em * lines + gap * (lines - 1))

def fittingDomain (rows : ClassRows) (width : Char → Option Char) (geometry : GridSize)
    (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (input : BlockRequest) : Prop :=
  layoutDomain rows width (.paginated geometry columns) points assets line input ∧
  match input with
  | .paragraph _ => False
  | .document body frame blocks =>
    frame.grid = .page geometry columns ∧ blocks ≠ [] ∧ pageViolation geometry.2.2 body assets = none

def illustrationAnswer (reader : SavedReader) (next : LayoutContent) : LayoutContent :=
  fun route points assets styles line id input =>
    match route,input with
    | .paginated geometry _,.document body _ blocks =>
      let page := noteField "page" body
      let issue := firstPicture reader blocks geometry.2.2 (noteNumber "em" page)
        (noteNumber "line_gap" page) (noteNumber "lines_per_column" page) assets.pictures
      match pictureChoice reader blocks assets.pictures issue with
      | .error message => .inl message
      | .ok (some key) => .inr (documentRecord reader id (pictureRefusal reader key))
      | .ok none => next route points assets styles line id input
    | _,_ => next route points assets styles line id input

def illustrationRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (engine : ParagraphEngine) (pages : LayoutContent) : List (List UInt8) → Transcript :=
  paragraphRun reader rows width ideograph engine (illustrationAnswer reader pages)"#;

fn illustration_priority(tree: &Tree) -> Result<(), Error> {
    super::page_grid::check_pagination(tree)?;
    Definitions::read(tree, ILLUSTRATION_PRIORITY, "Wire")?.check(PICTURE_ORDER)
}

const LINE_RECURRENCE: &str = r#"def lineCeiling : Nat := 4611686018427387903

def lineSum (reader : SavedReader) (a b : Nat) : Nat :=
  match reader with
  | .rust => min (min (a + b) 18446744073709551615) lineCeiling
  | _ => min (a + b) lineCeiling

def tupleBefore (a b : LineRank) : Bool :=
  if a.1 != b.1 then decide (a.1 < b.1)
  else if a.2.1 != b.2.1 then decide (a.2.1 < b.2.1)
  else decide (a.2.2 < b.2.2)

def costBefore (a b : LineRank) : Bool :=
  decide (a.1 < b.1 ∨ a.1 = b.1 ∧ a.2.1 < b.2.1)

def bestRank : List LineRank → Option LineRank
  | [] => none
  | a :: tail => some (Search.best a tail)

def rankWinner (reader : SavedReader) (ranks : List LineRank) : Option LineRank :=
  match reader with
  | .rust => bestRank ranks.reverse
  | .spec => bestRank ranks
  | .haskell =>
    match ranks with
    | [] => none
    | a :: rest => some (rest.foldl (fun kept next => if tupleBefore next kept then next else kept) a)
  | .ocaml | .racket =>
    match ranks with
    | [] => none
    | a :: rest => some (rest.foldl (fun kept next => if costBefore next kept then next else kept) a)

def partitionFloor (mandatory : List Nat) (stop : Nat) : Nat :=
  (mandatory.filter (· < stop)).foldr max 0

def lineOpen (reader : SavedReader) (mandatory : List Nat) (start stop : Nat) : Bool :=
  decide (start < stop) &&
    match reader with
    | .rust | .racket => decide (partitionFloor mandatory stop ≤ start)
    | .haskell => !(mandatory.any fun m => decide (start < m) && decide (m < stop))
    | .ocaml => mandatory.all (fun m => !(decide (start < m ∧ m < stop)))
    | .spec => !(mandatory.any fun m => decide (start < m ∧ m < stop))

def extendLine (reader : SavedReader) (price : EdgePrice) (stop : Nat) (entry : LineEntry) : LineRank :=
  let cost := price entry.1 stop
  (lineSum reader entry.2.1 cost.1,lineSum reader entry.2.2.1 cost.2,entry.1)

def lineRanks (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) : List LineRank :=
  (table.filter fun item => lineOpen reader mandatory item.1 stop).map (extendLine reader price stop)

def searchRank (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) : Option LineRank :=
  rankWinner reader (lineRanks reader price mandatory table stop)

def visitLine (reader : SavedReader) (price : EdgePrice) (mandatory : List Nat)
    (table : List LineEntry) (stop : Nat) : List LineEntry :=
  match searchRank reader price mandatory table stop with
  | none => table
  | some rank => table ++ [(stop,rank)]

def lineKeys (stop : Nat) (forced permitted : Nat → Bool) : List Nat :=
  ((List.range stop).filter (fun k => k != 0 && (forced k || permitted k))) ++ [stop]

def lineBarriers (stop : Nat) (forced permitted : Nat → Bool) : List Nat :=
  (lineKeys stop forced permitted).filter (fun k => k == stop || forced k)

def lineTable (reader : SavedReader) (price : EdgePrice) (stop : Nat)
    (forced permitted : Nat → Bool) : List LineEntry :=
  let initial := [(0,0,0,0)]
  if stop = 0 then initial else
    (lineKeys stop forced permitted).foldl (visitLine reader price (lineBarriers stop forced permitted)) initial

def zeroPrice : EdgePrice := fun _ _ => (0,0)

def linkedLines (table : List LineEntry) : Prop :=
  ∀ e ∈ table, e.1 = 0 ∨ (e.2.2.2 < e.1 ∧ e.2.2.2 ∈ table.map Prod.fst)

inductive Arrangement (price : EdgePrice) (keys mandatory : List Nat) : Nat → LineRank → Prop where
  | origin : Arrangement price keys mandatory 0 (0,0,0)
  | step {a b : Nat} {prior : LineRank} :
      b ∈ keys → lineOpen .spec mandatory a b = true →
      Arrangement price keys mandatory a prior →
      Arrangement price keys mandatory b
        (prior.1 + (price a b).1,prior.2.1 + (price a b).2,a)

def lineLink (table : List LineEntry) (stop : Nat) : Option Nat :=
  (table.find? (fun e => e.1 == stop)).map (·.2.2.2)

def linePath (reader : SavedReader) (price : EdgePrice) (stop : Nat) (forced permitted : Nat → Bool) :
    Option (List Nat) :=
  Search.backtrack (lineLink (lineTable reader price stop forced permitted)) (stop + 1)

structure BreakProblem where
  stop : Nat
  forced : Nat → Bool
  permitted : Nat → Bool
  price : Bool → EdgePrice
  clusters : Nat → Nat → Nat
  minimum : Option Nat

def lastClusters (problem : BreakProblem) (path : List Nat) : Nat :=
  match path.reverse with
  | stop :: start :: _ => problem.clusters start stop
  | _ => 0

def replaceLines (reader : SavedReader) (natural alternate : List Nat) (wanted held : Nat) : Bool :=
  let same := decide (alternate.length = natural.length)
  let intervals := decide (alternate.length - 1 = natural.length - 1)
  match reader with
  | .rust | .ocaml => same && decide (held ≥ wanted)
  | .haskell => intervals && decide (held ≥ wanted)
  | .racket => decide (held ≥ wanted) && intervals
  | .spec => Search.replace natural.length alternate.length wanted held

def selectLines (reader : SavedReader) (problem : BreakProblem) (natural alternate : List Nat) : List Nat × Bool :=
  match problem.minimum with
  | none => (natural,false)
  | some wanted =>
    if problem.stop = 0 ∨ lastClusters problem natural ≥ wanted then (natural,false)
    else if replaceLines reader natural alternate wanted (lastClusters problem alternate) then (alternate,false)
    else (natural,true)

def linePasses (reader : SavedReader) (problem : BreakProblem) : Option (List Nat × Bool) := do
  let pass := fun retry => linePath reader (problem.price retry) problem.stop problem.forced problem.permitted
  let natural ← pass false
  let retry := problem.minimum.any fun wanted =>
    decide (problem.stop ≠ 0 ∧ lastClusters problem natural < wanted)
  let alternate ← if retry then pass true else some natural
  return selectLines reader problem natural alternate

def widowChoice : BreakProblem :=
  ⟨9,(fun _ => false),(fun k => k == 3 || k == 6),
    (fun retry a b => (if a = 0 ∧ b = 9 then 1 else 0,
      if b = 9 ∧ a = (if retry then 6 else 3) then 7 else 0)),
    (fun a b => (b - a) / 3),some 2⟩

abbrev LinePreparation := JsonDatum → Except ParagraphIssue BreakProblem

abbrev LinePlacement := JsonDatum → List Nat → Bool → Except String ComposedParagraph

def searchedParagraph (reader : SavedReader) (prepare : LinePreparation)
    (place : LinePlacement) : ParagraphEngine := fun input => do
  let problem ← prepare input
  let some (path,warning) := linePasses reader problem
    | .error (.fatal "no admissible arrangement")
  (place input path warning).mapError ParagraphIssue.fatal

def chosenLines (prepare : LinePreparation) (input : JsonDatum) (path : List Nat) (warning : Bool) : Prop :=
  ∃ problem, prepare input = .ok problem ∧ linePasses .spec problem = some (path,warning)

def exampleBreaks : LinePreparation := fun _ => .ok widowChoice

def examplePlacement : LinePlacement := fun _ _ warning =>
  .ok (if warning then composedExample else ⟨[outputLineExample],[]⟩)

def lineSearchRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : LayoutContent) : List (List UInt8) → Transcript :=
  illustrationRun reader rows width ideograph (searchedParagraph reader prepare place) pages"#;

fn line_search(tree: &Tree) -> Result<(), Error> {
    super::search::check_line_search(tree)?;
    Definitions::read(tree, LINE_SEARCH, "Wire")?.check(LINE_RECURRENCE)
}

const LIMIT_GUARDS: &str = r#"def constructsCode : String := "compose.construct-limit"

def stopsCode : String := "compose.tab-stop-limit"

def countLimit (reader : SavedReader) (constructs stops : Nat) : Option String :=
  match reader with
  | .spec =>
    if constructs ≤ 4096 then if stops ≤ 4096 then none else some stopsCode
    else some constructsCode
  | .rust =>
    if constructs > 4096 then some constructsCode
    else if stops > 4096 then some stopsCode else none
  | .haskell | .ocaml | .racket =>
    if decide (4096 < constructs) then some constructsCode
    else if decide (4096 < stops) then some stopsCode else none

def sourceEnd (reader : SavedReader) (input : JsonDatum) : Nat :=
  match reader with
  | .haskell => coveredEnd 0 (inputSpans input)
  | .ocaml | .racket => (String.ofList (inputChars input)).toByteArray.size
  | .rust | .spec => (String.ofList (inputChars input)).utf8ByteSize

def inputLimit (reader : SavedReader) (input : JsonDatum) : Option String :=
  let stops := inputItems input "tab_stops"
  match reader with
  | .ocaml => countLimit reader (constructItems input).toArray.size stops.toArray.size
  | _ => countLimit reader (constructItems input).length stops.length

def paragraphFailure (reader : SavedReader) (input : JsonDatum) (offset : Option Nat) : Option ParagraphFailure :=
  match offset with
  | some point => some (refusedCode,point,point)
  | none => (inputLimit reader input).map fun code => (code,0,sourceEnd reader input)

def paragraphResponse (reader : SavedReader) (id : String) (failure : ParagraphFailure) : String :=
  compactJson reader (replyEnvelope reader paragraphProtocol id (refusalBody failure.1 (rangeReply failure.2)))

def documentFailure (reader : SavedReader) (id block : String) (failure : ParagraphFailure) : String :=
  let fields := [(blockIdField.toList,JsonDatum.text block.toList),
    ("code".toList,.text failure.1.toList),("range".toList,rangeReply failure.2)]
  documentRecord reader id (.object [("refusal".toList,.object fields)])

def limitedParagraph (reader : SavedReader) (engine : ParagraphEngine) (id : String) (input : JsonDatum) :
    String ⊕ String :=
  match paragraphFailure reader input none with
  | some failure => .inr (paragraphResponse reader id failure)
  | none => standaloneAnswer reader engine id input

abbrev ParagraphFailure := String × Nat × Nat

abbrev LimitedResult := (String × ParagraphFailure) ⊕ ParagraphRows

def limitedRows (reader : SavedReader) (compose : RowComposer) (prior : ParagraphRows) :
    List ContinuousJob → Except String LimitedResult
  | [] => .ok (.inr (restoreRows reader prior))
  | (block,offset) :: rest =>
    match paragraphFailure reader block.text offset with
    | some reason => .ok (.inl (block.id,reason))
    | none =>
      match compose block.text with
      | .error (.fatal message) => .error message
      | .error .exhausted => .ok (.inl (block.id,transitionCode,0,sourceEnd reader block.text))
      | .ok output => limitedRows reader compose (storeRows reader block.id prior output) rest

def limitedOutput (reader : SavedReader) (id : String) (geometry : Option GridSize) :
    Except String LimitedResult → String ⊕ String
  | .error message => .inl message
  | .ok (.inl (key,reason)) => .inr (documentFailure reader id key reason)
  | .ok (.inr rows) => .inr (documentRecord reader id (continuousBody reader geometry (.inr rows)))

def admittedDomain (rows : ClassRows) (width : Char → Option Char) (input : JsonDatum) : Prop :=
  compositionDomain rows width input ∧ inputLimit .spec input = none

def limitAnswer (reader : SavedReader) (engine : ParagraphEngine) (pages : LayoutContent) : LayoutContent :=
  fun route points assets styles line id request =>
    match route,request with
    | _,.paragraph value => limitedParagraph reader engine id value
    | .continuous geometry,.document _ _ blocks =>
      limitedOutput reader id geometry (limitedRows reader (composeRows reader engine) ([],[]) (blocks.zip points))
    | _,.document .. => illustrationAnswer reader pages route points assets styles line id request

def limitRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : LayoutContent) : List (List UInt8) → Transcript :=
  preflightRun reader rows width ideograph (limitAnswer reader (searchedParagraph reader prepare place) pages)"#;

fn paragraph_limits(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, PARAGRAPH_LIMITS, "Wire")?.check(LIMIT_GUARDS)
}

const HEADING_CHECKS: &str = r#"def headingGrid (measure columns gap : Nat) : Prop :=
  0 < measure ∧ measure * columns + gap * (columns - 1) ≤ 2147483647

def blockGap (body : JsonDatum) : Nat :=
  noteNumber "column_gap" (noteField "page" body)

def spanFitsGrid (reader : SavedReader) (measure columns gap count first : Nat) : Bool :=
  match reader with
  | .rust => decide (count ≤ columns ∧ first ≤ columns - count) &&
      decide (0 < measure ∧ 0 < count) && spanAllowed .rust measure count gap
  | .haskell => decide (first + count ≤ columns)
  | .ocaml => decide (count + first ≤ columns)
  | .racket => !(decide (columns < first + count))
  | .spec => decide (columns ≥ first + count)

def declaredSpan : RequestedRole → Prop
  | .heading _ _ _ (some count) _ => 2 ≤ count
  | _ => True

def blockReady (block : PreparedBlock) : Prop :=
  declaredSpan block.role ∧ completeClusters block.text = true

def spanRequest : JsonDatum :=
  .object [("kind".toList,.text "heading".toList),("id".toList,.text ['h']),
    ("line_span".toList,.number 1),("column_span".toList,.number 2),
    ("first_column".toList,.number 1),("text".toList,noteField "text" markedNote)]

def spanExample : PreparedBlock :=
  ⟨"h",.heading 1 false "auto" (some 2) (some 1),noteExampleText⟩

def headingRole (reader : SavedReader) (role : RequestedRole) : Bool :=
  match reader with
  | .spec => requiresHeadingPage role
  | .rust | .haskell | .ocaml | .racket =>
    match role with
    | .heading .. | .shared .. => true
    | _ => false

def outsideGrid (reader : SavedReader) (measure columns gap : Nat) : RequestedRole → Bool
  | .heading _ _ _ (some count) start => !(spanFitsGrid reader measure columns gap count (start.getD 0))
  | _ => false

def sourceEmpty (reader : SavedReader) (input : JsonDatum) : Bool :=
  match reader with
  | .rust => (inputChars input).isEmpty
  | _ => sourceEnd reader input == 0

def headingFailure : String := "layout.heading-does-not-fit"

def pageBlockIssue (reader : SavedReader) (measure columns gap : Nat)
    (block : PreparedBlock) (offset : Option Nat) : Option ParagraphFailure :=
  match paragraphFailure reader block.text offset with
  | some refused => some refused
  | none =>
    if headingRole reader block.role then
      let outside := outsideGrid reader measure columns gap block.role
      let empty := sourceEmpty reader block.text
      if outside || empty then some (headingFailure,0,sourceEnd reader block.text) else none
    else none

def requestedIssue (measure columns gap : Nat) (block : PreparedBlock)
    (offset : Option Nat) : Option ParagraphFailure :=
  let title := requiresHeadingPage block.role
  let wrong := sourceEmpty .spec block.text || outsideGrid .spec measure columns gap block.role
  (paragraphFailure .spec block.text offset).orElse fun _ =>
    if title && wrong then some (headingFailure,0,sourceEnd .spec block.text) else none

def roleIndexes (index : Nat) (prior : List Nat) : RequestedRole → List Nat
  | .body => prior
  | _ => index :: prior

def reservationFailed (reader : SavedReader) (measure columns gap index : Nat)
    (prior : List Nat) (role : RequestedRole) : Bool :=
  match reader,role with
  | .rust,.body => false
  | .rust,_ => prior.contains index || outsideGrid .rust measure columns gap role
  | _,_ => false

def admitBlocks (reader : SavedReader) (measure columns gap : Nat) :
    Nat → List Nat → List ContinuousJob → Except String Admission
  | _,_,[] => .ok (.inr ())
  | index,prior,(block,offset) :: rest =>
    match pageBlockIssue reader measure columns gap block offset with
    | some problem => .ok (.inl (block.id,problem))
    | none =>
      if reservationFailed reader measure columns gap index prior block.role then .error "invalid reservation"
      else admitBlocks reader measure columns gap (index + 1) (roleIndexes index prior block.role) rest

def firstBlockIssue (measure columns gap : Nat) (jobs : List ContinuousJob) :
    Option (String × ParagraphFailure) :=
  jobs.findSome? fun job =>
    (requestedIssue measure columns gap job.1 job.2).map fun reason => (job.1.id,reason)

def cachedIssue (rows : ClassRows) (width : Char → Option Char) (block : PreparedBlock) : Option Nat :=
  callerOffset .spec rows width (fun _ => false) block.text

def spanDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),
    ("page".toList,.object [("em".toList,.number 10),("characters_per_line".toList,.number 3),
      ("lines_per_column".toList,.number 1),("columns".toList,.number 2),
      ("line_gap".toList,.number 0),("column_gap".toList,.number 0)]),
    ("blocks".toList,.array [spanRequest])]

def spanFrame : DocumentFrame := ⟨true,.page (10,60,30) ⟨2,by decide⟩,30,[spanRequest]⟩

def pagePermit (measure columns gap : Nat) (job : ContinuousJob) : Prop :=
  job.2 = none ∧ inputLimit .spec job.1.text = none ∧
    (requiresHeadingPage job.1.role = true →
      sourceEmpty .spec job.1.text = false ∧ outsideGrid .spec measure columns gap job.1.role = false)

def headingDomain (rows : ClassRows) (width : Char → Option Char) (size : GridSize)
    (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments) (line : Nat)
    (input : BlockRequest) : Prop :=
  fittingDomain rows width size columns points assets line input ∧
  match input with
  | .paragraph _ => False
  | .document body _ blocks =>
    ∀ job ∈ blocks.zip points, pagePermit size.2.2 columns.val (blockGap body) job

def headingAnswer (reader : SavedReader) (pages : LayoutContent) : LayoutContent :=
  fun route points assets styles line id request =>
    match route,request with
    | .paginated geometry columns,.document body _ blocks =>
      match admitBlocks reader geometry.2.2 columns.val (blockGap body) 0 [] (blocks.zip points) with
      | .error message => .inl message
      | .ok (.inl (key,issue)) => .inr (documentFailure reader id key issue)
      | .ok (.inr ()) => pages route points assets styles line id request
    | _,_ => pages route points assets styles line id request

def headingRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : LayoutContent) : List (List UInt8) → Transcript :=
  limitRun reader rows width ideograph prepare place (headingAnswer reader pages)"#;

fn heading_admission(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, HEADING_ADMISSION, "Wire")?.check(HEADING_CHECKS)
}

const NOTE_ADMISSION_CHECKS: &str = r#"def noteJobs (points : List (Option Nat)) (blocks : List PreparedBlock) (assets : Attachments) :
    List NoteJob :=
  assets.notes.zip (points.drop blocks.length)

def readyNote (rows : ClassRows) (width : Char → Option Char) (job : NoteJob) : Prop :=
  (∃ request frame item, readNote .spec request frame item = .ok job.1) ∧
  completeClusters job.1.block.text = true ∧
  pageBuild .spec rows width (fun _ => false) job.1.block.text = .ok job.2

def notedBlock : JsonDatum :=
  .object [("kind".toList,.text "paragraph".toList),("id".toList,.text ['p']),
    ("text".toList,noteField "text" markedNote)]

def notedDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),
    ("page".toList,.object [("em".toList,.number 10),("characters_per_line".toList,.number 3),
      ("lines_per_column".toList,.number 3),("columns".toList,.number 2),
      ("line_gap".toList,.number 0),("column_gap".toList,.number 0)]),
    ("blocks".toList,.array [notedBlock]),("notes".toList,.array [markedNote])]

def notedFrame : DocumentFrame := ⟨true,.page (30,60,30) ⟨2,by decide⟩,30,[notedBlock]⟩

def placedSide : PreparedNote := { preparedSide with inset := 0 }

def notedBody : PreparedBlock := ⟨"p",.body,noteExampleText⟩

def missingNoteRows (reader : SavedReader) (output : ComposedParagraph) : Bool :=
  match reader with
  | .rust => (paragraphRows reader output).1.length != output.lines.length
  | _ => false

abbrev NoteSelection := (String × ParagraphFailure) ⊕ List ComposedNote

def registerNotes (reader : SavedReader) (compose : ParagraphEngine) :
    List ComposedNote → List NoteJob → Except String NoteSelection
  | prior,[] => .ok (.inr prior.reverse)
  | prior,job :: rest =>
    match paragraphFailure reader job.1.block.text job.2 with
    | some issue => .ok (.inl (job.1.block.id,issue))
    | none =>
      match compose job.1.block.text with
      | .error (.fatal message) => .error message
      | .error .exhausted => .ok (.inl (job.1.block.id,transitionCode,0,sourceEnd reader job.1.block.text))
      | .ok output =>
        if missingNoteRows reader output then .error "incomplete layout"
        else registerNotes reader compose ((job.1,output) :: prior) rest

def notePermit (rows : ClassRows) (width : Char → Option Char) (note : PreparedNote) : Prop :=
  readyNote rows width (note,none) ∧ inputLimit .spec note.block.text = none

def notePrefix (reader : SavedReader) (compose : ParagraphEngine) (jobs : List NoteJob) : Prop :=
  ∀ item ∈ jobs, paragraphFailure reader item.1.block.text item.2 = none ∧
    ∃ result, compose item.1.block.text = .ok result

def composedBy (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (entry : ComposedNote) : Prop :=
  notePermit rows width entry.1 ∧ compose entry.1.block.text = .ok entry.2

def noteTags (reader : SavedReader) (placed : ComposedNote) : List JsonDatum :=
  (paragraphRows reader placed.2).2.map (tagItem placed.1.block.id "diagnostic")

def noteReports (reader : SavedReader) (notes : List ComposedNote) : List JsonDatum :=
  let groups := notes.foldl (fun prior placed => noteTags reader placed :: prior) []
  match reader with
  | .spec => notes.flatMap (noteTags .spec)
  | .haskell => groups.reverse.flatten
  | _ => restoreItems reader (notes.foldl (fun prior placed =>
      storeItems reader placed.1.block.id "diagnostic" prior (paragraphRows reader placed.2).2) [])

def noteDiagnosticKey : String := "diagnostic"

def registeredDomain (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (size : GridSize) (columns : Fin 2147483648) (points : List (Option Nat)) (assets : Attachments)
    (line : Nat) (input : BlockRequest) (notes : List ComposedNote) : Prop :=
  headingDomain rows width size columns points assets line input ∧
  notes.map Prod.fst = assets.notes ∧ ∀ entry ∈ notes, composedBy rows width compose entry

def registrationAnswer (reader : SavedReader) (compose : ParagraphEngine) (next : RegisteredContent) :
    LayoutContent :=
  fun route points assets styles line id input =>
    match route,input with
    | .paginated ..,.document _ _ blocks =>
      match registerNotes reader compose [] (noteJobs points blocks assets) with
      | .error reason => .inl reason
      | .ok (.inl (key,reason)) => .inr (documentFailure reader id key reason)
      | .ok (.inr notes) => next notes (noteReports reader notes) route points assets styles line id input
    | _,_ => next [] [] route points assets styles line id input

def reportMarker : RegisteredContent := fun _ reports _ _ _ _ _ _ _ => .inr (compactJson .spec (.array reports))

def registrationInput (rows : ClassRows) (width : Char → Option Char) (value : JsonDatum) : Prop :=
  admittedDomain rows width value ∨
    ∃ note, notePermit rows width note ∧ note.block.text = value

def registrationRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : RegisteredContent) : List (List UInt8) → Transcript :=
  headingRun reader rows width ideograph prepare place
    (registrationAnswer reader (searchedParagraph reader prepare place) pages)

def noteMessages : List UInt8 :=
  paragraphMessages ++ (compactJson .spec (.object [
    ("id".toList,.text ['d']),("protocol".toList,.text "jlreq.conformance.document/1".toList),
    ("spec".toList,.text "jlreq-2020-08-11+unicode-17.0.0".toList),
    ("request".toList,notedDocument)])).toUTF8.data.toList ++ [10]"#;

fn note_admission(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, NOTE_ADMISSION, "Wire")?.check(NOTE_ADMISSION_CHECKS)
}

const NOTE_ORDER_CHECKS: &str = r#"def notePosition (ids : List String) (row : NoteLine) : NotePosition :=
  (ids.idxOf row.1.target,row.1.byte)

def positionLE (key : NoteLine → NotePosition) (a b : NoteLine) : Bool :=
  decide ((key a).1 < (key b).1 ∨ ((key a).1 = (key b).1 ∧ (key a).2 ≤ (key b).2))

def tiedRows (key : NoteLine → NotePosition) (atKey : NotePosition) (items : List NoteLine) : List NoteLine :=
  items.filter fun row => key row == atKey

def rowAt (id target : String) (byte : Nat) : NoteLine :=
  ({placedSide with block := { placedSide.block with id },target,byte},outputLineExample)

def byteKey (row : NoteLine) : NotePosition := (0,row.1.byte)

def targetRows (target : String) (rows : List NoteLine) : List NoteLine :=
  rows.filter fun row => row.1.target == target

def linesOfNote (pair : ComposedNote) : List NoteLine :=
  pair.2.lines.map (fun line => (pair.1,line))

def allNoteLines (notes : List ComposedNote) : List NoteLine :=
  notes.flatMap linesOfNote

def collectedGroup (reader : SavedReader) (target : String) (notes : List ComposedNote) : List NoteLine :=
  let chosen := fun pair : ComposedNote => if pair.1.target == target then linesOfNote pair else []
  match reader with
  | .haskell => notes.reverse.foldl (fun acc pair => chosen pair ++ acc) []
  | .ocaml => notes.foldl (fun acc pair => acc ++ chosen pair) []
  | .racket =>
    (notes.foldl (fun acc pair => (chosen pair).foldl (fun kept line => line :: kept) acc) []).reverse
  | _ => targetRows target (allNoteLines notes)

def inputNotes : List ComposedNote :=
  [((rowAt "late" "a" 0).1,composedExample),((rowAt "x" "z" 3).1,composedExample),
    ((rowAt "last" "a" 0).1,composedExample),((rowAt "y" "z" 0).1,composedExample)]

def earlierMark (reader : SavedReader) (row other : NoteLine) : Bool :=
  match reader with
  | .racket => !(decide (other.1.byte < row.1.byte))
  | _ => decide (row.1.byte ≤ other.1.byte)

def orderedGroup (reader : SavedReader) (key : String) (notes : List ComposedNote) : List NoteLine :=
  (collectedGroup reader key notes).mergeSort (earlierMark reader)

def bandLine (row : NoteLine) : Bool :=
  match row.1.mode with
  | .inl _ => false
  | .inr _ => true

def marginLine (row : NoteLine) : Bool := !bandLine row

def emittedGroup (group : List NoteLine) : List NoteLine :=
  let kept := group.filter marginLine
  if kept.isEmpty then [] else kept

def orderNotes (reader : SavedReader) (ids : List String) (notes : List ComposedNote) : OrderedNotes :=
  let all := allNoteLines notes
  let groups := ids.map (fun key => orderedGroup reader key notes)
  let ordered := groups.flatten
  let compare := positionLE (notePosition ids)
  match reader with
  | .rust => ((all.filter marginLine).mergeSort compare,(all.filter bandLine).mergeSort compare)
  | .haskell => ((groups.map emittedGroup).flatten,ordered.filter bandLine)
  | .ocaml =>
    let parts := ordered.partition bandLine
    (parts.2,parts.1)
  | .racket => ((groups.map (fun group => group.filter marginLine)).flatten,ordered.filter bandLine)
  | .spec =>
    let rows := all.mergeSort compare
    (rows.filter marginLine,rows.filter bandLine)

def sampleBand : PreparedNote := { placedSide with mode := .inr 8 }

def orderedAnswer (reader : SavedReader) (next : OrderedContent) : RegisteredContent :=
  fun notes reports route points assets styles line id input =>
    match input with
    | .document _ _ blocks =>
      let ordered := orderNotes reader (blocks.map (·.id)) notes
      next ordered reports route points assets styles line id input
    | .paragraph _ => next ([],[]) reports route points assets styles line id input

def areaMarker : OrderedContent := fun areas reports _ _ _ _ _ _ _ =>
  .inr (compactJson .spec (.array [.number areas.1.length,.number areas.2.length,.array reports]))

def orderedRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : OrderedContent) : List (List UInt8) → Transcript :=
  registrationRun reader rows width ideograph prepare place (orderedAnswer reader pages)"#;

fn note_order(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, NOTE_ORDER, "Wire")?.check(NOTE_ORDER_CHECKS)
}

const NOTE_OVERFLOW_CHECKS: &str = r#"def depthGap (reader : SavedReader) (depth : Nat) : Nat :=
  match reader with
  | .rust => depth / 2 + depth % 2
  | .ocaml | .haskell => (depth + 1) / 2
  | .racket => depth.succ / 2
  | .spec => (depth + 1) / 2

def subtractNote (room used : Int) : Option Int :=
  let left := room - used
  if -2147483648 ≤ left ∧ left ≤ 2147483647 then some left else none

def reserveDepth (room depth : Nat) (first : Bool) : Option Int := do
  let available ← subtractNote room depth
  let remaining ← subtractNote available (depthGap .rust depth)
  let result ← if first then subtractNote remaining 2 else some remaining
  if result < 0 then none else some result

def noteFit (measure cell room depth : Nat) : Bool :=
  decide (cell ≤ measure) && (reserveDepth room depth true).isSome

def bodyExtent (vertical : Bool) (size : GridSize) : Nat :=
  if vertical then size.1 else size.2.1

def baselineDepth (em gap lines : Nat) : Nat :=
  (lines - 1) * (em + gap) + em

def columnRoom (reader : SavedReader) (body : JsonDatum) (vertical : Bool) (size : GridSize) : Nat :=
  let page := noteField "page" body
  let lines := noteNumber "lines_per_column" page
  let em := noteNumber "em" page
  let gap := noteNumber "line_gap" page
  match reader with
  | .haskell | .ocaml => baselineDepth em gap lines
  | .rust | .racket | .spec => bodyExtent vertical size

def noteCell (note : PreparedNote) : Nat :=
  noteNumber "inline" (noteField "size" note.block.text)

def marginCell (frame : DocumentFrame) (note : PreparedNote) : Prop :=
  0 < noteCell note ∧ ∀ side, note.mode = .inl side →
    frame.vertical = side ∧ note.inset = frame.measure % noteCell note

def noteOnTitle (blocks : List PreparedBlock) (row : NoteLine) : Bool :=
  blocks.any fun block =>
    block.id == row.1.target && match block.role with
      | .body => false
      | _ => true

def noteHeight (line : OutputLine) : Prop :=
  0 < line.extent.2 ∧ line.extent.2 ≤ 2147483647

def capacityRow (frame : DocumentFrame) (blocks : List PreparedBlock) (row : NoteLine) : Prop :=
  noteHeight row.2 ∧ marginCell frame row.1 ∧ noteOnTitle blocks row = false

def placedHeights (compose : ParagraphEngine) (rows : ClassRows) (width : Char → Option Char) : Prop :=
  ∀ entry, composedBy rows width compose entry → ∀ line ∈ entry.2.lines, noteHeight line

def nativeDepth (reader : SavedReader) (row : NoteLine) : Nat :=
  (storedUnit reader .depth row.2.extent.2).toNat

def bandBlocked (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (row : NoteLine) : Bool :=
  let room := columnRoom reader body frame.vertical size
  let depth := nativeDepth reader row
  match reader with
  | .rust => decide (depth > room)
  | .haskell | .ocaml | .racket => decide (room < depth)
  | .spec => !(decide (depth ≤ room))

def marginBlocked (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (row : NoteLine) : Bool :=
  let room := columnRoom reader body frame.vertical size
  let depth := nativeDepth reader row
  match reader with
  | .rust => !(noteFit size.2.2 (noteCell row.1) room depth)
  | .ocaml | .haskell | .racket =>
    decide (row.1.inset ≥ size.2.2) || decide (depth + depthGap reader depth + 2 > room)
  | .spec => decide (size.2.2 ≤ row.1.inset) ||
      decide (room < depth + (depth + 1) / 2 + 2)

def bandOverflow : String := "layout.line-does-not-fit"

def footOverflow : String := "layout.footnote-does-not-fit"

def sideOverflow : String := "layout.sidenote-does-not-fit"

def marginReason (reader : SavedReader) (vertical : Bool) (row : NoteLine) : String :=
  match reader,row.1.mode with
  | .rust,.inl side => if side then sideOverflow else footOverflow
  | .racket,.inr _ => bandOverflow
  | _,_ => if vertical then sideOverflow else footOverflow

def noteProblem (code : String) (row : NoteLine) : String × ParagraphFailure :=
  (row.1.block.id,code,row.2.range)

def validAreas (body : JsonDatum) (frame : DocumentFrame) (size : GridSize)
    (columns : Fin 2147483648) (blocks : List PreparedBlock) (areas : OrderedNotes) : Prop :=
  readFrame .spec body = .ok frame ∧ frame.grid = .page size columns ∧
  (∀ row ∈ areas.1, capacityRow frame blocks row ∧ bandLine row = false) ∧
  (∀ row ∈ areas.2, capacityRow frame blocks row ∧ bandLine row = true)

def noteIssues (reader : SavedReader) (items : List NoteLine) (test : NoteLine → Bool)
    (emit : NoteLine → NoteIssue) : List NoteIssue :=
  match reader with
  | .haskell => (items.filter test).map emit
  | _ => ((items.find? test).map emit).toList

def bandProblem (reader : SavedReader) (vertical : Bool) (row : NoteLine) : NoteIssue :=
  match reader with
  | .racket => noteProblem (if bandLine row then bandOverflow else marginReason reader vertical row) row
  | _ => noteProblem bandOverflow row

def noteOverflow (reader : SavedReader) (body : JsonDatum) (frame : DocumentFrame)
    (size : GridSize) (blocks : List PreparedBlock) (areas : OrderedNotes) : Option NoteIssue :=
  let margin := fun row => noteProblem (marginReason reader frame.vertical row) row
  let bands := noteIssues reader areas.2 (bandBlocked reader body frame size) (bandProblem reader frame.vertical)
  let margins := noteIssues reader areas.1 (marginBlocked reader body frame size) margin
  let targets := match reader with
    | .rust | .ocaml => areas.1
    | _ => areas.1 ++ areas.2
  let titles := noteIssues reader targets (noteOnTitle blocks) margin
  let bandFailure := bands.head?
  let marginFailure := margins.head?
  match reader with
  | .rust => match bandFailure with
    | some issue => some issue
    | none => marginFailure.orElse (fun _ => titles.head?)
  | .haskell => (bands ++ margins ++ titles).head?
  | .ocaml =>
    match bandFailure,marginFailure.orElse (fun _ => titles.head?) with
    | some issue,_ => some issue
    | none,other => other
  | .racket => bandFailure.orElse fun _ => marginFailure.orElse fun _ => titles.head?
  | .spec => bandFailure.orElse fun _ => marginFailure

def tallBand : JsonDatum :=
  .object [("id".toList,.text ['b']),("kind".toList,.text "parallel".toList),
    ("anchor".toList,.object [("block_id".toList,.text ['p']),("offset".toList,.number 0)]),
    ("text".toList,.object [("source".toList,.text ['注']),("frame".toList,.text "full-em".toList),
      ("size".toList,.object [("inline".toList,.number 5),("block".toList,.number 9)]),
      ("clusters".toList,.array [.object [("range".toList,.array [.number 0,.number 3]),
        ("advance".toList,.number 5)]])])]

def overflowPage : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("page".toList,noteField "page" noteDocument),
    ("blocks".toList,.array [notedBlock]),("notes".toList,.array [markedNote,tallBand])]

def overflowFrame : DocumentFrame := {noteFrame with blocks := [notedBlock]}

def overflowBody : PreparedBlock :=
  let fields := match noteField "text" markedNote with | .object fields => fields | _ => []
  { notedBody with text := inheritedText overflowFrame fields }

def overflowBand : PreparedNote :=
  let text := inheritedText {overflowFrame with measure := 15}
    (match noteField "text" tallBand with | .object fields => fields | _ => [])
  ⟨⟨"b",.body,text⟩,"p",0,.inr 15,0,paragraphStyle .spec text⟩

def overflowingAreas : OrderedNotes :=
  ([(preparedSide,⟨(0,3),(0,0),(6,6),[],[],[]⟩)],[(overflowBand,⟨(0,3),(0,0),(5,9),[],[],[]⟩)])

def fittingNotes (body : JsonDatum) (frame : DocumentFrame) (size : GridSize) (areas : OrderedNotes) : Prop :=
  (∀ row ∈ areas.1, marginBlocked .spec body frame size row = false) ∧
  (∀ row ∈ areas.2, bandBlocked .spec body frame size row = false)

def overflowAnswer (reader : SavedReader) (next : OrderedContent) : OrderedContent :=
  fun areas reports route points assets styles line id input =>
    let proceed := fun (_ : Unit) => next areas reports route points assets styles line id input
    match route,input with
    | .paginated size _,.document body frame blocks =>
      match noteOverflow reader body frame size blocks areas with
      | some (key,problem) => .inr (documentFailure reader id key problem)
      | none => proceed ()
    | _,_ => proceed ()

def overflowRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : OrderedContent) : List (List UInt8) → Transcript :=
  orderedRun reader rows width ideograph prepare place (overflowAnswer reader pages)"#;

fn note_overflow(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, NOTE_OVERFLOW, "Wire")?.check(NOTE_OVERFLOW_CHECKS)
}

const TABLE_ADMISSION_CHECKS: &str = r#"def reserveLines (room : Nat) : List Nat → Option Nat
  | [] => some room
  | line :: rest => if line > room then none else reserveLines (room - line) rest

def takeRows (free : Nat) : List Nat → Nat × Nat
  | [] => (0,free)
  | row :: rest =>
    if row > free then (0,free)
    else
      let later := takeRows (free - row) rest
      (later.1 + 1,later.2)

def tableCells (used em gap : Nat) : Nat :=
  (used + gap - 1) / (em + gap) + 1

def tableStart (room : Nat) (table : PreparedTable) : Option (Nat × Nat) := do
  let free ← reserveLines room [table.caption,table.header]
  let result := takeRows free table.rows
  guard (0 < result.1)
  return (result.1,room - result.2)

def tableInput (table : PreparedTable) : Prop :=
  0 < table.inline ∧ table.inline ≤ 2147483647 ∧ table.rows ≠ [] ∧
  table.rows.all (fun n => decide (0 < n ∧ n ≤ 2147483647)) = true

def measuredTable : PreparedTable :=
  ⟨⟨"t","p",0⟩,8,6,5,[9,7],some 0,true,true⟩

def tableOnTitle (blocks : List PreparedBlock) (table : PreparedTable) : Bool :=
  blocks.any fun block =>
    block.id == table.mark.target && match block.role with
      | .body => false
      | _ => true

def locatedTable (blocks : List PreparedBlock) (table : PreparedTable) : Prop :=
  tableInput table ∧ markPair table.mark ∈ bodyIndex blocks ∧ tableOnTitle blocks table = false

def tableRequest : JsonDatum := .object [("tables".toList,.array [anchoredTable])]

def tableRejected (reader : SavedReader) (blocks : List PreparedBlock)
    (measure room : Nat) (table : PreparedTable) : Bool :=
  let title := tableOnTitle blocks table
  let wide := decide (table.inline > measure)
  let deep := table.rows.any (fun depth => decide (depth > room))
  let excess := fun row => decide (table.caption + table.header + row > room)
  match reader with
  | .rust =>
    let valid := decide (0 < table.inline) && decide (table.inline ≤ measure) &&
      !table.rows.isEmpty && table.rows.all (fun d => decide (0 < d))
    decide (markPair table.mark ∉ bodyIndex blocks) || title || !valid || deep || !(tableStart room table).isSome
  | .haskell => title || wide || deep || excess (table.rows.take 1).sum
  | .ocaml => title || wide || deep || match table.rows with
    | [] => true
    | first :: _ => excess first
  | .racket => title || wide || deep || table.rows.isEmpty || excess (table.rows.headD 0)
  | .spec => wide || deep || table.rows.isEmpty || excess (table.rows.headD 0)

def tableFits (measure room : Nat) (table : PreparedTable) : Prop :=
  table.inline ≤ measure ∧ table.rows.all (fun row => decide (row ≤ room)) = true ∧
    ∃ first rest, table.rows = first :: rest ∧ table.caption + table.header + first ≤ room

def tablePosition (ids : List String) (entry : TableEntry) : Nat × Nat :=
  (ids.idxOf entry.1.mark.target,entry.1.mark.byte)

def tableBefore (ids : List String) (earlier later : TableEntry) : Bool :=
  let slot := tablePosition ids earlier
  let key := tablePosition ids later
  decide (slot.1 < key.1 ∨ slot.1 = key.1 ∧ slot.2 ≤ key.2)

def insertTable (ids : List String) (entry : TableEntry) : List TableEntry → List TableEntry
  | [] => [entry]
  | head :: tail =>
    if tableBefore ids head entry then head :: insertTable ids entry tail
    else entry :: head :: tail

def tablePlan (ids : List String) (tables : List PreparedTable) : List TableEntry :=
  tables.zipIdx.foldl (fun plan entry => insertTable ids entry plan) []

def reversedTables : List PreparedTable :=
  [{measuredTable with mark := ⟨"x","p",3⟩,inline := 12},measuredTable,
    {measuredTable with mark := ⟨"y","p",0⟩}]

def failedRegistration (rejected : PreparedTable → Bool) (plan : List TableEntry) : Option Nat :=
  let bad := plan.filter fun entry => rejected entry.1
  (bad.map Prod.snd).min?

def failedTable (reader : SavedReader) (blocks : List PreparedBlock) (measure room : Nat)
    (tables : List PreparedTable) : Option PreparedTable :=
  let rejected := tableRejected reader blocks measure room
  match reader with
  | .rust => (failedRegistration rejected (tablePlan (blocks.map (·.id)) tables)).bind (fun i => tables[i]?)
  | .haskell => (tables.filter rejected).head?
  | _ => tables.find? rejected

def tableCode : String := "layout.table-does-not-fit"

def tableProblem (reader : SavedReader) (table : PreparedTable) : String × ParagraphFailure :=
  match reader with
  | .rust => (table.mark.id,"layout.table-does-not-fit",0,0)
  | .haskell => (table.mark.id,tableCode,(0,0))
  | .ocaml | .racket | .spec => (table.mark.id,tableCode,0,0)

def tableAnswer (reader : SavedReader) (next : OrderedContent) : OrderedContent :=
  fun areas reports route points assets styles line id input =>
    let proceed := fun (_ : Unit) => next areas reports route points assets styles line id input
    match route,input with
    | .paginated size _,.document body frame blocks =>
      let depth := columnRoom reader body frame.vertical size
      match failedTable reader blocks frame.measure depth assets.tables with
      | some table =>
        let problem := tableProblem reader table
        .inr (documentFailure reader id problem.1 problem.2)
      | none => proceed ()
    | _,_ => proceed ()

def tablePage : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("page".toList,noteField "page" noteDocument),
    ("blocks".toList,.array [notedBlock]),("tables".toList,.array [anchoredTable])]

def tableMessages : List UInt8 :=
  (compactJson .spec (.object [
    ("id".toList,.text ['n']),("protocol".toList,.text "jlreq.conformance.document/1".toList),
    ("spec".toList,.text "jlreq-2020-08-11+unicode-17.0.0".toList),
    ("request".toList,tablePage)])).toUTF8.data.toList ++ [10]

def tableRun (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (pages : OrderedContent) : List (List UInt8) → Transcript :=
  overflowRun reader rows width ideograph prepare place (tableAnswer reader pages)"#;

fn table_admission(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, TABLE_ADMISSION, "Wire")?.check(TABLE_ADMISSION_CHECKS)
}

const PAGE_FAILURE_CHECKS: &str = r#"def reachedBound (reader : SavedReader) (first : Nat) (values : List Nat) : Nat :=
  match reader with
  | .rust => values.foldl max first
  | .racket => values.foldl (fun best key => if key > best then key else best) first
  | .haskell | .ocaml | .spec => ((first :: values).max?).getD first

def reachedPage (reader : SavedReader) (visits : List PageAddress) : PageAddress :=
  let source := reachedBound reader 0 (visits.map Prod.fst)
  let row := visits.filter (fun atKey => atKey.1 == source)
  (source,reachedBound reader 0 (row.map Prod.snd))

def reachedBy (point last : PageAddress) : Prop :=
  point.1 < last.1 ∨ point.1 = last.1 ∧ point.2 ≤ last.2

def pageBlockAt (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) : Option PreparedBlock :=
  match reader with
  | .haskell => (blocks.drop index).head?
  | .ocaml | .racket => blocks.toArray[index]?
  | .spec | .rust => blocks[index]?

def lineFailure : String := "layout.line-does-not-fit"

def blockedIssue (reader : SavedReader) (block : PreparedBlock) (failed : Option PreparedTable) :
    String × ParagraphFailure :=
  match failed with
  | some table => tableProblem reader table
  | none =>
    let code := if headingRole reader block.role then headingFailure else lineFailure
    (block.id,code,0,sourceEnd reader block.text)

def pageProblem (reader : SavedReader) (blocks : List PreparedBlock) (tables : List PreparedTable)
    (blocked : PageBlockage blocks tables) : Option (String × ParagraphFailure) := do
  let point := reachedPage reader blocked.visits
  let block ← pageBlockAt reader blocks point.1
  let failed := (blocked.failure point).map fun index => tables[index.val]
  return blockedIssue reader block failed

def staleTable : PageBlockage [overflowBody,spanExample] [measuredTable] :=
  ⟨[(0,3),(1,0)],by simp,fun point => if point == (0,0) then some ⟨0,by decide⟩ else none⟩

def finishPage {Step : Type} (reader : SavedReader) (job : PageJob) (reports : List JsonDatum)
    (id : String) (render : PageRendering Step) (answer : PageAttempt Step job) : String ⊕ String :=
  match answer with
  | .inl blocked =>
    match pageProblem reader job.blocks job.assets.tables blocked with
    | some error => .inr (documentFailure reader id error.1 error.2)
    | none => .inl "missing paragraph"
  | .inr groups => render job groups reports id

def unpairedTitle : JsonDatum :=
  .object [("kind".toList,.text "run-in-heading".toList),("id".toList,.text ['h']),
    ("text".toList,noteField "text" markedNote)]

def unpairedDocument : JsonDatum :=
  .object [("writing_mode".toList,.text "vertical-rl".toList),("page".toList,noteField "page" noteDocument),
    ("blocks".toList,.array [notedBlock,unpairedTitle])]

def unpairedFrame : DocumentFrame := {noteFrame with blocks := [notedBlock,unpairedTitle]}

def unpairedBlock : PreparedBlock := ⟨"h",.shared false none none false,overflowBody.text⟩

def pageExample : PageJob :=
  ⟨unpairedDocument,unpairedFrame,[overflowBody,unpairedBlock],(8,47,32),⟨1,by decide⟩,emptyAssets,([],[])⟩

def titleStop : PageBlockage pageExample.blocks pageExample.assets.tables :=
  ⟨[(0,3),(1,0)],by simp [pageExample],fun _ => none⟩

def pageExampleRendering : PageRendering Nat :=
  fun _ groups _ _ => .inr (toString groups.flatten.length)

def sameBlockage {blocks : List PreparedBlock} {tables : List PreparedTable}
    (left right : PageBlockage blocks tables) : Prop :=
  reachedPage .spec left.visits = reachedPage .spec right.visits ∧
    left.failure (reachedPage .spec left.visits) = right.failure (reachedPage .spec right.visits)

def samePageAttempt {Step : Type} {job : PageJob} (left right : PageAttempt Step job) : Prop :=
  match left,right with
  | .inl first,.inl second => sameBlockage first second
  | .inr chosen,.inr other => chosen = other
  | _,_ => False

def pageAnswer {Step : Type} (reader : SavedReader) (search : PageSearch Step)
    (render : PageRendering Step) : OrderedContent :=
  fun areas reports route _ assets _ _ id input =>
    match route,input with
    | .paginated size columns,.document body frame blocks =>
      let job : PageJob := ⟨body,frame,blocks,size,columns,assets,areas⟩
      finishPage reader job reports id render (search job)
    | _,_ => .inl "missing page grid"

def titleTrace : PageSearch Nat :=
  fun job =>
    if bounded : 1 < job.blocks.length then
      .inl ⟨[(0,3),(1,0)],by simp; omega,fun _ => none⟩
    else .inr []

def pageMessages : List UInt8 :=
  (compactJson .spec (.object [
    ("id".toList,.text ['n']),("protocol".toList,.text "jlreq.conformance.document/1".toList),
    ("spec".toList,.text "jlreq-2020-08-11+unicode-17.0.0".toList),
    ("request".toList,unpairedDocument)])).toUTF8.data.toList ++ (10 :: tableMessages)

def pageRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (search : PageSearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  tableRun reader rows width ideograph prepare place (pageAnswer reader search render)

def eligiblePage (rows : ClassRows) (width : Char → Option Char) (compose : ParagraphEngine)
    (job : PageJob) (reports : List JsonDatum) : Prop :=
  ∃ points line notes, registeredDomain rows width compose job.size job.columns points job.assets line
    (.document job.body job.frame job.blocks) notes ∧
    job.areas = orderNotes .spec (job.blocks.map (·.id)) notes ∧ reports = noteReports .spec notes ∧
    fittingNotes job.body job.frame job.size job.areas ∧
    ∀ table ∈ job.assets.tables, tableFits job.size.2.2 (bodyExtent job.frame.vertical job.size) table"#;

fn page_failure(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, PAGE_FAILURE, "Wire")?.check(PAGE_FAILURE_CHECKS)
}

const HEADING_PAIR_CHECKS: &str = r#"def sharesBody : RequestedRole → Bool
  | .shared .. => true
  | _ => false

def blockVertical (block : PreparedBlock) : Bool :=
  ruleString (noteField "writing_mode" block.text) == some "vertical-rl"

def pairReady (vertical : Bool) (block : PreparedBlock) : Prop :=
  blockReady block ∧ blockVertical block = vertical ∧
    (sharesBody block.role = true → sourceEmpty .spec block.text = false)

def headingMode (block : PreparedBlock) : Option Bool :=
  if vacantNote .racket block.text then none else some (blockVertical block)

def bodyRole : RequestedRole → Bool
  | .body => true
  | _ => false

def pairedBody (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) : Bool :=
  match pageBlockAt reader blocks (index + 1) with
  | none => false
  | some block =>
    match reader with
    | .haskell => bodyRole block.role && decide (sourceEnd .haskell block.text > 0)
    | .ocaml => bodyRole block.role && decide (sourceEnd .ocaml block.text > 0)
    | .racket => !headingRole .racket block.role && !block.endnote && !vacantNote .racket block.text
    | .rust => bodyRole block.role && (headingMode block).isSome
    | .spec => bodyRole block.role && !sourceEmpty .spec block.text

def sharedIndex (blocks : List PreparedBlock) (index : Nat) : Bool :=
  match blocks[index]? with
  | some block => sharesBody block.role
  | none => false

def rustMissing (blocks : List PreparedBlock) (index : Nat) : Bool :=
  let source := blocks[index]?.bind headingMode
  let body := blocks[index + 1]?.bind fun next =>
    if bodyRole next.role then headingMode next else none
  body.isNone || source != body

def firstUnpaired (blocks : List PreparedBlock) : Option Nat :=
  ((List.range blocks.length).filter (sharedIndex blocks)).find? (rustMissing blocks)

def pairBarrier (reader : SavedReader) (blocks : List PreparedBlock) (index : Nat) : Bool :=
  match reader with
  | .rust => firstUnpaired blocks == some index
  | _ => sharedIndex blocks index && !pairedBody reader blocks index

def pairPrefix (reader : SavedReader) (blocks : List PreparedBlock) : Nat → Bool
  | 0 => true
  | n + 1 => pairPrefix reader blocks n && !pairBarrier reader blocks n

def headingStep (reader : SavedReader) (blocks : List PreparedBlock) (fromPos toPos : PageAddress) : Bool :=
  !pairBarrier reader blocks fromPos.1 &&
    ((fromPos.1 == toPos.1 && decide (fromPos.2 < toPos.2)) ||
      (toPos.1 == fromPos.1 + 1 && toPos.2 == 0))

def headingWalk (reader : SavedReader) (blocks : List PreparedBlock) :
    PageAddress → List PageAddress → Bool
  | _, [] => true
  | current, next :: rest => headingStep reader blocks current next && headingWalk reader blocks next rest

def beforeHeading (blocks : List PreparedBlock) (point : PageAddress) : Prop :=
  pairPrefix .spec blocks point.1 = true ∧ (pairBarrier .spec blocks point.1 = true → point.2 = 0)

def visitedHeading (reader : SavedReader) (blocks : List PreparedBlock) (point : PageAddress) : Prop :=
  ∃ path, headingWalk reader blocks (0,0) path = true ∧ point ∈ (0,0) :: path

def followsHeadings {Step : Type} (reader : SavedReader) (job : PageJob) (attempt : PageAttempt Step job) :
    Prop :=
  match attempt with
  | .inl blocked =>
    (∀ point ∈ (0,0) :: blocked.visits, visitedHeading reader job.blocks point) ∧
    (∀ point, blocked.failure point ≠ none → pairBarrier reader job.blocks point.1 = false)
  | .inr _ => visitedHeading reader job.blocks (job.blocks.length,0)

def enteredBlock {Step : Type} (job : PageJob) (attempt : PageAttempt Step job) (index : Nat) : Prop :=
  match attempt with
  | .inl blocked => (index,0) ∈ (0,0) :: blocked.visits
  | .inr _ => index < job.blocks.length

def pairSearch {Step : Type} (reader : SavedReader) (search : PairedSearch Step) : PageSearch Step :=
  fun job => search job (headingWalk reader job.blocks (0,0))

def pairTrial : PairedSearch Nat :=
  fun job allow =>
    if one : 0 < job.blocks.length then
      if two : 1 < job.blocks.length ∧ allow [(0,3),(1,0)] = true then
        .inl ⟨[(0,3),(1,0)],by simp; omega,fun _ => none⟩
      else .inl ⟨[],by simp [one],fun _ => none⟩
    else .inr []

def headingComparison {Step : Type} (job : PageJob) (left right : PageAttempt Step job) : Prop :=
  followsHeadings .spec job left ∧ followsHeadings .spec job right ∧
    (∀ i, firstUnpaired job.blocks = some i → (enteredBlock job left i ↔ enteredBlock job right i)) ∧
    ((∀ i, firstUnpaired job.blocks = some i → ¬ enteredBlock job right i) → samePageAttempt left right)

def pairedRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (search : PairedSearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  pageRun reader rows width ideograph prepare place (pairSearch reader search) render"#;

fn heading_pair(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, HEADING_PAIR, "Wire")?.check(HEADING_PAIR_CHECKS)
}

const TABLE_FAILURE_CHECKS: &str = r#"def tableEarlier (a b : TableEntry) : Prop :=
  a.1.mark.byte < b.1.mark.byte ∨ a.1.mark.byte = b.1.mark.byte ∧ a.2 < b.2

def paragraphTables (ids : List String) (tables : List PreparedTable) (paragraph : Nat) : List TableEntry :=
  (tablePlan ids tables).filter fun entry => (tablePosition ids entry).1 == paragraph

def tableByByte (a b : TableEntry) : Bool :=
  decide (a.1.mark.byte ≤ b.1.mark.byte)

def localTables (ids : List String) (tables : List PreparedTable) (paragraph : Nat) : List TableEntry :=
  (tables.zipIdx.filter fun entry => (tablePosition ids entry).1 == paragraph).mergeSort tableByByte

def namedTables (target : String) (tables : List PreparedTable) : List TableEntry :=
  (tables.zipIdx.filter fun entry => entry.1.mark.target == target).mergeSort tableByByte

def tableWindow (start finish : Nat) (entry : TableEntry) : Bool :=
  decide (start ≤ entry.1.mark.byte ∧ entry.1.mark.byte < finish)

def beforeLine (ids : List String) (paragraph offset : Nat) (entry : TableEntry) : Bool :=
  let slot := tablePosition ids entry
  decide (slot.1 < paragraph ∨ slot.1 = paragraph ∧ slot.2 < offset)

def releasedTables (ids : List String) (tables : List PreparedTable) (paragraph start finish : Nat) :
    List TableEntry :=
  ((tablePlan ids tables).dropWhile (beforeLine ids paragraph start)).takeWhile
    (beforeLine ids paragraph finish)

def tableOrdinal (group : List TableEntry) (registration : Nat) : Nat :=
  (group.map Prod.snd).idxOf registration

def remainingTables (group : List TableEntry) (start : Nat) : List TableEntry :=
  group.filter fun e => decide (start ≤ e.1.mark.byte)

def attemptedIn (group : List TableEntry) (attempt : TableAttempt) : Prop :=
  attempt.entry ∈ group.filter (tableWindow attempt.start attempt.finish)

def tableStamp (attempt : TableAttempt) : Nat × Nat × Nat :=
  (attempt.start,attempt.entry.1.mark.byte,attempt.entry.2)

def tiedAttempts : List TableAttempt :=
  let group := paragraphTables ["p"] reversedTables 0
  [⟨0,6,group[1]⟩,⟨0,3,group[0]⟩]

def failureRank (line : Bool) (group : List TableEntry) (attempt : TableAttempt) : Nat :=
  let numbered := if line then group.filter (tableWindow attempt.start attempt.finish) else group
  tableOrdinal numbered attempt.entry.2

def rankedChoice (line : Bool) (group : List TableEntry) (a b : TableAttempt) : Bool :=
  let i := failureRank line group a
  let j := failureRank line group b
  decide (a.start < b.start ∨ a.start = b.start ∧
    (i < j ∨ i = j ∧ a.entry.1.mark.id ≤ b.entry.1.mark.id))

def stampChoice (a b : Nat × Nat × Nat) : Bool :=
  Search.laterTable a b == b

def attemptedBefore (a b : TableAttempt) : Prop :=
  a.start < b.start ∨ a.start = b.start ∧ ¬ tableEarlier b.entry a.entry

def chooseFailure (reader : SavedReader) (group : List TableEntry) (a b : TableAttempt) : Bool :=
  match reader with
  | .haskell => rankedChoice true group a b
  | .ocaml => rankedChoice false group a b
  | _ => stampChoice (tableStamp a) (tableStamp b)

def recordTable (reader : SavedReader) (group : List TableEntry) (old : Option TableAttempt)
    (attempt : TableAttempt) : Option TableAttempt :=
  match old with
  | none => some attempt
  | some previous => if chooseFailure reader group previous attempt then some attempt else old

def maximumTable (history : List TableAttempt) (result : Option TableAttempt) : Prop :=
  match result with
  | none => history = []
  | some winner => winner ∈ history ∧ ∀ attempt ∈ history, attemptedBefore attempt winner

def failedNames (start : Nat) (history : List TableAttempt) : List String :=
  (history.filter (fun item => item.start == start)).map (fun item => item.entry.1.mark.id)

def failedName (names : List String) (entry : TableEntry) : Bool :=
  names.any fun id => entry.1.mark.id == id

def reverseTable (group : List TableEntry) (start : Nat) (history : List TableAttempt) : Option TableEntry :=
  let failed := failedName (failedNames start history)
  List.find? failed group.reverse

def reachedAttempts (start : Nat) (history : List TableAttempt) : Prop :=
  ∀ attempt ∈ history, attempt.start ≤ start

def failedAtLine (reader : SavedReader) (ids : List String) (tables : List PreparedTable)
    (point : PageAddress) (history : List TableAttempt) : Option Nat :=
  let localGroup := localTables ids tables point.1
  let plan := paragraphTables ids tables point.1
  let latest := fun (items : List TableEntry) =>
    Search.failedTable point.2 ((history.foldl (recordTable reader items) none).map tableStamp)
  match reader with
  | .rust => latest plan
  | .haskell | .ocaml => latest localGroup
  | .racket => (reverseTable localGroup point.2 history).map Prod.snd
  | .spec => (reverseTable plan point.2 history).map Prod.snd

def sameTableStops (start : Nat) (left right : List TableAttempt) : Prop :=
  ∀ entry, (∃ x ∈ left, x.start = start ∧ x.entry = entry) ↔
    (∃ y ∈ right, y.start = start ∧ y.entry = entry)

def tableFailureBody : PreparedBlock :=
  ⟨"p",.body,inheritedText notedFrame [
    ("source".toList,.text ['本','文']),("frame".toList,.text "full-em".toList),
    ("size".toList,.object [("inline".toList,.number 6),("block".toList,.number 6)]),
    ("clusters".toList,.array [
      .object [("range".toList,.array [.number 0,.number 3]),("advance".toList,.number 6)],
      .object [("range".toList,.array [.number 3,.number 6]),("advance".toList,.number 6)]])]⟩

def firstLineStops : TableHistory [tableFailureBody] reversedTables :=
  ⟨[],by simp,fun i => if i = 0 then tiedAttempts else [],by
    intro paragraph x member
    split at member
    · rename_i eq
      subst paragraph
      refine ⟨?_,ties_valid x member⟩
      simp only [tiedAttempts,List.mem_cons,List.not_mem_nil,or_false] at member
      rcases member with rfl | rfl <;> exact List.mem_cons_self
    · contradiction⟩

def tableIndex (size : Nat) (selected : Option Nat) : Option (Fin size) :=
  selected.bind fun k => if h : k < size then some ⟨k,h⟩ else none

def recordedStop (reader : SavedReader) {blocks : List PreparedBlock} {tables : List PreparedTable}
    (history : TableHistory blocks tables) : PageBlockage blocks tables :=
  ⟨history.visits,history.bounded,fun point => tableIndex tables.length
    (failedAtLine reader (blocks.map (·.id)) tables point (history.attempts point.1))⟩

def sameHistory {blocks : List PreparedBlock} {tables : List PreparedTable}
    (left right : TableHistory blocks tables) : Prop :=
  (∀ p, p ∈ (0,0) :: left.visits ↔ p ∈ (0,0) :: right.visits) ∧
  let point := reachedPage .spec left.visits
  sameTableStops point.2 (left.attempts point.1) (right.attempts point.1)

def recordedAttempt {Step : Type} (reader : SavedReader) (job : PageJob)
    (outcome : TableOutcome Step job) : PageAttempt Step job :=
  match outcome with
  | .inl history => .inl (recordedStop reader history)
  | .inr groups => .inr groups

def comparableHistories {Step : Type} (reader : SavedReader) (job : PageJob)
    (left right : TableOutcome Step job) : Prop :=
  let first := recordedAttempt reader job left
  let second := recordedAttempt .spec job right
  (∃ index, firstUnpaired job.blocks = some index ∧
    followsHeadings .spec job first ∧ followsHeadings .spec job second ∧
    enteredBlock job first index ∧ enteredBlock job second index) ∨
  match left,right with
  | .inl a,.inl b => sameHistory a b
  | .inr a,.inr b => a = b
  | _,_ => False

def failureJob : PageJob :=
  ⟨notedDocument,notedFrame,[tableFailureBody],(30,60,30),⟨2,by decide⟩,
    {emptyAssets with tables := reversedTables},([],[])⟩

def historySearch {Step : Type} (reader : SavedReader) (search : HistorySearch Step)
    (job : PageJob) : TableOutcome Step job :=
  search job (headingWalk reader job.blocks (0,0))

def recordPages {Step : Type} (reader : SavedReader) (search : HistorySearch Step) : PageSearch Step :=
  fun job => recordedAttempt reader job (historySearch reader search job)

def historyTrial : HistorySearch Nat :=
  fun job _ =>
    if one : 0 < job.blocks.length then .inl ⟨[],by simp [one],fun _ => [],by simp⟩
    else .inr []

def historyRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (prepare : LinePreparation) (place : LinePlacement)
    (search : HistorySearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  pageRun reader rows width ideograph prepare place (recordPages reader search) render"#;

fn table_failure(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, TABLE_FAILURE, "Wire")?.check(TABLE_FAILURE_CHECKS)
}

const LINE_ADDRESSES_CHECKS: &str = r"def candidateBytes (stated : List Nat) (inside : Nat → Bool) : List Nat :=
  0 :: (stated.filter fun offset => !inside offset)

def ocamlBytes (input : AddressInput) : List Nat :=
  0 :: sortedOffsets ((input.written.filter fun offset => !input.inside offset) ++ input.tabs)

def reachableBytes (stop : Nat) (candidates : List Nat) : List Nat :=
  if stop = 0 then [0] else candidates

def itemBytes (items : List (Nat × Nat)) (stop : Nat) : List Nat :=
  (items.map Prod.fst) ++ [stop]

def addressBytes (reader : SavedReader) (input : AddressInput) : List Nat :=
  match reader with
  | .rust => reachableBytes input.stop (candidateBytes (sortedOffsets (input.written ++ input.tabs)) input.inside)
  | .ocaml => reachableBytes input.stop (ocamlBytes input)
  | .racket => itemBytes input.items input.stop
  | .haskell | .spec => List.range (input.stop + 1)

def addressInputValid (input : AddressInput) : Prop :=
  let all := input.written ++ input.tabs
  all.Nodup ∧ input.stop ∈ input.written ∧ input.inside input.stop = false ∧
    (∀ offset ∈ input.tabs, input.inside offset = false) ∧
    (∀ offset ∈ all, offset = 0 → input.stop = 0) ∧
    (∀ offset ∈ all, input.inside offset = false → offset ∈ 0 :: input.items.map Prod.snd) ∧
    clusterCoverage input.boundaries input.stop 0 input.items = true

def addressExample : AddressInput :=
  ⟨12,[3,6,12],[9],fun k => k == 3,[0,3,6,8,9,12],[(0,6),(6,8),(8,9),(9,12)]⟩

def orderedBytes (points : List Nat) : Prop :=
  points[0]? = some 0 ∧ points.Pairwise (· < ·)

def lineByte (points : LinePoints) (paragraph index : Nat) : Nat :=
  (points paragraph)[index]?.getD 0

def lineAddress (points : LinePoints) (point : PageAddress) : PageAddress :=
  (point.1,lineByte points point.1 point.2)

def positionIndex (points : LinePoints) (point : PageAddress) : PageAddress :=
  (point.1,(points point.1).idxOf point.2)

def inParagraph (points : LinePoints) (point : PageAddress) : Prop :=
  point.2 < (points point.1).length

def lineVisits (points : LinePoints) (visits : List PageAddress) : List PageAddress :=
  visits.map (lineAddress points)

def lineAttempt (points : LinePoints) (paragraph : Nat) (attempt : TableAttempt) : TableAttempt :=
  ⟨(lineByte points paragraph attempt.start),lineByte points paragraph attempt.finish,attempt.entry⟩

def byteHistory {job : PageJob} (history : IndexedHistory job) : TableHistory job.blocks job.assets.tables :=
  ⟨lineVisits history.points history.visits,by
    intro point member
    rw [line_visits _ history.ordered] at member
    obtain ⟨position,visited,rfl⟩ := List.mem_map.mp member
    exact (history.bounded position visited).1,
    fun i => (history.attempts i).map (lineAttempt history.points i),by
    intro paragraph attempt used
    obtain ⟨item,present,rfl⟩ := List.mem_map.mp used
    obtain ⟨reached,_,released⟩ := history.valid _ item present
    rw [line_visits _ history.ordered]
    exact ⟨List.mem_map_of_mem (f := lineAddress history.points) reached,released⟩⟩

def indexedStops : IndexedHistory failureJob :=
  ⟨fun _ => [0,3,6],by intro; unfold orderedBytes; decide,[],by simp [failureJob,inParagraph],
    fun i => if i = 0 then [⟨0,2,tiedAttempts[0].entry⟩,⟨0,1,tiedAttempts[1].entry⟩] else [],by
      intro paragraph attempt present
      split at present
      · rename_i eq
        subst paragraph
        simp only [List.mem_cons,List.not_mem_nil,or_false] at present
        rcases present with rfl | rfl
        · exact ⟨List.mem_cons_self,by unfold inParagraph; decide,List.mem_filter.mpr ⟨List.getElem_mem _,rfl⟩⟩
        · exact ⟨List.mem_cons_self,by unfold inParagraph; decide,List.mem_filter.mpr ⟨List.getElem_mem _,rfl⟩⟩
      · contradiction⟩

def historyFits (points : LinePoints) {job : PageJob} (log : TableHistory job.blocks job.assets.tables) : Prop :=
  (∀ p ∈ (0,0) :: log.visits, p.2 ∈ points p.1) ∧
    (∀ i, ∀ item ∈ log.attempts i, item.finish ∈ points i)

def attemptIndex (points : LinePoints) (paragraph : Nat) (item : TableAttempt) : TableAttempt :=
  ⟨(points paragraph).idxOf item.start,(points paragraph).idxOf item.finish,item.entry⟩

def indexHistory (job : PageJob) (points : LinePoints) (ordered : ∀ p, orderedBytes (points p))
    (history : TableHistory job.blocks job.assets.tables)
    (fits : historyFits (job := job) points history) : IndexedHistory job :=
  match history with
  | ⟨visits,bounded,attempts,valid⟩ =>
    ⟨points,ordered,visits.map (positionIndex points),by
      intro p present
      have list : (0,0) :: visits.map (positionIndex points) =
          ((0,0) :: visits).map (positionIndex points) := by rw [List.map_cons,origin_index _ ordered]
      rw [list] at present
      obtain ⟨a,used,rfl⟩ := List.mem_map.mp present
      exact ⟨bounded a used,(position_index points a (fits.1 _ used)).1⟩,
      fun i => (attempts i).map (attemptIndex points i),by
        intro i attempt member
        obtain ⟨a,used,rfl⟩ := List.mem_map.mp member
        obtain ⟨visited,released⟩ := valid _ _ used
        have start : a.start ∈ points i := fits.1 _ visited
        have finish : a.finish ∈ points i := fits.2 _ _ used
        refine ⟨?_,List.idxOf_lt_length_of_mem finish,?_⟩
        · have seen := List.mem_map_of_mem (f := positionIndex points) visited
          rw [List.map_cons,origin_index _ ordered] at seen
          exact seen
        · rw [attempt_index _ _ _ start finish]
          exact released⟩

def paragraphPoints (reader : SavedReader) (inputs : Nat → AddressInput) : LinePoints :=
  fun i => addressBytes reader (inputs i)

def tiedInput : AddressInput :=
  ⟨6,[6,3],[],fun _ => false,[0,3,6],[(0,3),(3,6)]⟩

def nativeHistory (reader : SavedReader) (inputs : Nat → AddressInput)
    (valid : ∀ i, addressInputValid (inputs i)) (job : PageJob)
    (history : TableHistory job.blocks job.assets.tables)
    (available : historyFits (job := job) (paragraphPoints .rust inputs) history) : IndexedHistory job :=
  indexHistory job (paragraphPoints reader inputs) (fun i => address_bytes reader _ (valid i)) history
    (history_fits reader inputs valid job history available)

def lastVisit (reader : SavedReader) {job : PageJob} (history : IndexedHistory job) : PageAddress :=
  lineAddress history.points (reachedPage reader history.visits)";

fn line_addresses(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, LINE_ADDRESSES, "Wire")?.check(LINE_ADDRESSES_CHECKS)
}

const SEARCH_WORK_CHECKS: &str = r"def searchLimit : Nat := 8000000

def checkedCharge (capacity limit used amount : Nat) : Option Nat :=
  let next := used + amount
  if next > capacity then none else if next > limit then none else some next

def chargeAll (capacity limit : Nat) : Nat → List Nat → Option Nat
  | used,[] => some used
  | used,amount :: rest => (checkedCharge capacity limit used amount).bind
      fun next => chargeAll capacity limit next rest

def reachedEnd (step : ChargeStep) : Bool := step.forced || step.permitted

def growSpan (step : ChargeStep) (start : SearchStart) : SearchStart :=
  start.map fun (distance,tab) => (distance + step.width,tab || step.tab)

def chargeSpan (constructs : Nat) : SearchStart → List Nat
  | none => [1]
  | some (distance,tab) => [1] ++ [distance + constructs] ++ if tab then [distance + 1] else []

def collectSpan (n : Nat) (tab : Bool) (state : SpanTotals) : SpanTotals :=
  ⟨state.active + 1,state.lengths + n,state.tabs + (if tab then 1 else 0),
    state.tabLengths + (if tab then n else 0)⟩

def spanTotals : List SearchStart → SpanTotals
  | [] => ⟨0,0,0,0⟩
  | none :: rest => spanTotals rest
  | some (n,tab) :: rest => collectSpan n tab (spanTotals rest)

def growTotals (step : ChargeStep) (state : SpanTotals) : SpanTotals :=
  let lengths := state.lengths + step.width * state.active
  let tabs := if step.tab then state.active else state.tabs
  let marked := if step.tab then lengths else state.tabLengths + step.width * tabs
  ⟨state.active,lengths,tabs,marked⟩

def spanCharge (constructs raw : Nat) (s : SpanTotals) : Nat :=
  raw + s.lengths + s.active * constructs + s.tabLengths + s.tabs

def initialStarts : List SearchStart := [some (0,false)]

def endCharges (constructs : Nat) (step : ChargeStep) (moved : List SearchStart) : List Nat :=
  if reachedEnd step then moved.flatMap (chargeSpan constructs) else []

def keepStarts (step : ChargeStep) (moved : List SearchStart) : List SearchStart :=
  if step.forced then initialStarts
  else if step.permitted then some (0,false) :: moved
  else if step.declared then none :: moved
  else moved

def searchCharges (constructs : Nat) (starts : List SearchStart) : List ChargeStep → List Nat
  | [] => []
  | step :: rest =>
    let moved := starts.map (growSpan step)
    endCharges constructs step moved ++ searchCharges constructs (keepStarts step moved) rest

def exampleWork : List ChargeStep :=
  [⟨1,true,false,false,false⟩,⟨1,false,true,false,true⟩,⟨1,true,false,true,false⟩,⟨1,false,true,false,false⟩]

def freshWork (used : Nat) : WorkState := ⟨used,0,⟨1,0,0,0⟩⟩

def workStep (constructs : Nat) (state : WorkState) (step : ChargeStep) : WorkState :=
  let admitted := reachedEnd step
  let raw := if admitted || step.declared then state.raw + 1 else state.raw
  let moved := growTotals step state.spans
  let used := if admitted then state.used + spanCharge constructs raw moved else state.used
  if step.forced then freshWork used
  else ⟨used,raw,if admitted then collectSpan 0 false moved else moved⟩

def pendingWork (used : Nat) (starts : List SearchStart) : WorkState :=
  ⟨used,starts.length - 1,spanTotals starts⟩

def mergeVisit (n : Nat) (tab : Bool) (step : ChargeStep) : ChargeStep :=
  { step with width := n + step.width, tab := tab || step.tab }

def silentVisit (n : Nat) (tab : Bool) : ChargeStep := ⟨n,false,false,false,tab⟩

def originState (s : OriginState) (w : WorkState) : Prop :=
  s.used = w.used ∧ s.candidate = s.partition + (w.raw + 1) ∧
  s.reached = w.spans.active ∧ s.marked = w.spans.tabs ∧
  s.origins + w.spans.lengths = s.reached * s.position ∧
  s.markedOrigins + w.spans.tabLengths = s.marked * s.position

def initialOrigin : OriginState := ⟨0,1,0,1,0,0,0,0⟩

def originCharge (constructs : Nat) (s : OriginState) (step : ChargeStep) : Nat :=
  let finish := s.position + step.width
  let tabs := if step.tab then s.reached else s.marked
  let tabOrigins := if step.tab then s.origins else s.markedOrigins
  let spans := s.reached * (finish + constructs) - s.origins
  let extra := tabs * (finish + 1) - tabOrigins
  s.candidate - s.partition + spans + extra

def originStep (constructs : Nat) (s : OriginState) (step : ChargeStep) : OriginState :=
  let finish := s.position + step.width
  let admitted := reachedEnd step
  let tabs := if step.tab then s.reached else s.marked
  let tabOrigins := if step.tab then s.origins else s.markedOrigins
  let index := if admitted || step.declared then s.candidate + 1 else s.candidate
  let used := if admitted then s.used + originCharge constructs s step else s.used
  if step.forced then ⟨finish,index,s.candidate,1,finish,0,0,used⟩
  else ⟨finish,index,s.partition,if admitted then s.reached + 1 else s.reached,
    if admitted then s.origins + finish else s.origins,tabs,tabOrigins,used⟩

def withinWork (limit amount : Nat) : Option Nat :=
  if amount ≤ limit then some amount else none

def originRun (limit constructs : Nat) (s : OriginState) : List ChargeStep → Option Nat
  | [] => withinWork limit s.used
  | step :: rest =>
    if s.used > limit then none
    else originRun limit constructs (originStep constructs s step) rest

def compactVisits : List ChargeStep → List ChargeStep
  | [] => []
  | step :: rest =>
    let tail := compactVisits rest
    if step.declared || reachedEnd step then step :: tail
    else match tail with
      | [] => []
      | last :: more => mergeVisit step.width step.tab last :: more

def countedWork (constructs : Nat) (steps : List ChargeStep) : Nat :=
  (steps.foldl (workStep constructs) (freshWork 0)).used

def bothPasses (retry : Bool) (cost : Nat) : Nat :=
  if retry then cost + cost else cost

def passCharges (retry : Bool) (amounts : List Nat) : List Nat :=
  if retry then amounts ++ amounts else amounts

def retryWork (limit : Nat) (retry : Bool) : Option Nat → Option Nat
  | none => none
  | some used => if retry then withinWork limit (used + used) else some used

def unprunedWork (reader : SavedReader) (capacity limit constructs : Nat)
    (steps : List ChargeStep) (retry : Bool) : Option Nat :=
  let inspections := searchCharges constructs initialStarts steps
  match reader with
  | .rust => chargeAll capacity limit 0 (passCharges retry inspections)
  | .ocaml => retryWork limit retry (originRun limit constructs initialOrigin (compactVisits steps))
  | .haskell => retryWork limit retry (withinWork limit (countedWork constructs steps))
  | .racket => retryWork limit retry (withinWork limit (countedWork constructs (compactVisits steps)))
  | .spec => withinWork limit (bothPasses retry inspections.sum)

structure WorkInput where
  constructs : Nat
  declared : Nat → Bool
  clusterEnd : Nat → Bool
  tabEnd : Nat → Bool

def chargeAt (problem : BreakProblem) (input : WorkInput) (k : Nat) : ChargeStep :=
  ⟨if input.clusterEnd k then 1 else 0,input.declared k,problem.permitted k,
    k == problem.stop || problem.forced k,input.tabEnd k⟩

def workPositions (stop : Nat) : List Nat :=
  if stop = 0 then [] else ((List.range stop).filter fun k => k != 0) ++ [stop]

def workVisits (problem : BreakProblem) (input : WorkInput) : List ChargeStep :=
  (workPositions problem.stop).map (chargeAt problem input)

def exampleMeter : WorkInput :=
  ⟨1,(fun n => n == 3 || n == 6),(fun n => n % 3 == 0),(fun _ => false)⟩

def needsWidowPass (problem : BreakProblem) (path : List Nat) : Bool :=
  problem.minimum.any fun wanted =>
    decide (problem.stop ≠ 0 ∧ lastClusters problem path < wanted)

def requiredWork (problem : BreakProblem) (input : WorkInput) : Nat :=
  let natural := linePath .spec (problem.price false) problem.stop problem.forced problem.permitted
  let retry := needsWidowPass problem (natural.getD [])
  bothPasses retry (countedWork input.constructs (workVisits problem input))

def chargedLines (reader : SavedReader) (limit : Nat) (problem : BreakProblem)
    (input : WorkInput) : Option (List Nat × Bool) := do
  let pass := fun retry => linePath reader (problem.price retry) problem.stop problem.forced problem.permitted
  let natural ← pass false
  let retry := needsWidowPass problem natural
  let _ ← unprunedWork reader (2^64 - 1) limit input.constructs (workVisits problem input) retry
  let alternate ← if retry then pass true else some natural
  return selectLines reader problem natural alternate";

fn search_work(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, SEARCH_WORK, "Wire")?.check(SEARCH_WORK_CHECKS)
}

const SEARCH_REFUSAL_CHECKS: &str = r#"abbrev WorkMeasurement := JsonDatum → BreakProblem × WorkInput

abbrev SpecialPlan := JsonDatum → BreakProblem × (Nat → Bool)

def meteredBreaks (reader : SavedReader) (limit : Nat) (measure : WorkMeasurement) : LinePreparation :=
  fun input =>
    let (problem,work) := measure input
    match chargedLines reader limit problem work with
    | none => .error .exhausted
    | some _ => .ok problem

def smallMeasurement : WorkMeasurement := fun _ => (widowChoice,exampleMeter)

def meteredParagraph (reader : SavedReader) (limit : Nat) (measure : WorkMeasurement)
    (place : LinePlacement) : ParagraphEngine :=
  searchedParagraph reader (meteredBreaks reader limit measure) place

def boundaryMeasurement (count formulas left right : Nat) : BreakProblem × WorkInput :=
  let available := fun k => k % 3 == 0 && k != left && k != right
  let problem : BreakProblem := ⟨3 * count,(fun _ => false),available,(fun _ _ _ => (0,0)),
    (fun a b => (b - a) / 3),none⟩
  (problem,⟨formulas,available,(fun k => k % 3 == 0),(fun _ => false)⟩)

def boundaryCharge (count formulas left right : Nat) (retry : Bool) : Nat :=
  let (problem,work) := boundaryMeasurement count formulas left right
  bothPasses retry (countedWork formulas (workVisits problem work))

def excessText : JsonDatum :=
  let cluster := fun k : Nat => JsonDatum.object [
    ("range".toList,rangeReply (3 * k,3 * (k + 1))),("advance".toList,.number 8)]
  let gap := fun k : Nat => JsonDatum.object [
    ("offset".toList,.number (3 * k)),("kind".toList,.text "allowed".toList)]
  let formula := JsonDatum.object [("kind".toList,.text "formula".toList),("range".toList,rangeReply (0,3))]
  .object [("source".toList,.text (List.replicate 69 '日')),
    ("size".toList,.object [("inline".toList,.number 8),("block".toList,.number 8)]),
    ("frame".toList,.text "full-em".toList),("writing_mode".toList,.text "horizontal-tb".toList),
    ("line_extent".toList,.number 32),("alignment".toList,.text "justify".toList),
    ("clusters".toList,.array ((List.range 69).map cluster)),
    ("breaks".toList,.array (((List.range 69).filter fun k => k != 0 && k != 19 && k != 23).map gap)),
    ("constructs".toList,.array (List.replicate 3487 formula))]

def measuredWork (reader : SavedReader) (value : JsonDatum) (starts : Nat → Bool) : WorkInput :=
  let count := match reader with
    | .ocaml => (constructItems value).toArray.size
    | _ => (constructItems value).length
  let positions := inputSpans value
  let signs := (positions.filter (inputTab reader value)).map Prod.snd
  ⟨count,starts,(fun p => (positions.map Prod.snd).contains p),signs.contains⟩

def excessMeasurement : WorkMeasurement := fun value =>
  let allowed := (statedOffsets value).contains
  let problem : BreakProblem := ⟨transitionEnd value,(mandatoryPoints value).contains,allowed,
    (fun _ _ _ => (0,0)),(fun a b => (b - a) / 3),none⟩
  (problem,measuredWork .spec value allowed)

def searchFailure (input : JsonDatum) : ParagraphFailure := (transitionCode,0,transitionEnd input)

def readyRows (reader : SavedReader) (engine : ParagraphEngine) (jobs : List ContinuousJob) : Prop :=
  ∀ job ∈ jobs, paragraphFailure reader job.1.text job.2 = none ∧ ∃ output, engine job.1.text = .ok output

def measuredResponse (reader : SavedReader) (engine : ParagraphEngine) (id : String) (geometry : Option GridSize)
    (jobs : List ContinuousJob) : String ⊕ String :=
  limitedOutput reader id geometry (limitedRows reader (composeRows reader engine) ([],[]) jobs)

def excessBlock : PreparedBlock := ⟨"over",.body,excessText⟩

def excessNote : PreparedNote := { placedSide with block := excessBlock }

def keepReplies (past : List (List UInt8)) (s : Reader) : Reader :=
  { s with replies := s.replies ++ past }

def withOutput (past : List (List UInt8)) (result : Transcript) : Transcript :=
  (past ++ result.1,result.2)

def afterOutput (s : Reader) : Reader :=
  ⟨s.stream - 1,s.messages - 1,s.number + 1,[],[],none⟩

def canReply (s : Reader) (chars : List Char) : Prop :=
  s.error = none ∧ s.stream ≠ 0 ∧ s.messages ≠ 0 ∧ blank s.bytes.reverse = false ∧
    decode ⟨s.bytes.reverse.toArray⟩ = some chars

def finishInput (answer : Content) (s : Reader) (chunks : List (List UInt8)) : Transcript :=
  close (send answer) (chunks.foldl (feed (send answer)) s)

def deliveredOutput (s : Reader) (output : String) : List (List UInt8) :=
  s.replies.reverse ++ [output.toUTF8.data.toList ++ [10]]

def regularInput (reader : SavedReader) (value : JsonDatum) : Bool :=
  (constructItems value).isEmpty && !((inputSpans value).any (inputTab reader value))

def searchMeasurement (reader : SavedReader) (plan : SpecialPlan) : WorkMeasurement :=
  fun value => ((plan value).1,measuredWork reader value (plan value).2)

def registrationBreaks (reader : SavedReader) (regular : LinePreparation) (plan : SpecialPlan) : LinePreparation :=
  fun value =>
    if regularInput reader value then regular value
    else meteredBreaks reader searchLimit (searchMeasurement reader plan) value

def excessPlan : SpecialPlan :=
  fun value => ((excessMeasurement value).1,(statedOffsets value).contains)

def budgetRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (regular : LinePreparation) (plan : SpecialPlan) (place : LinePlacement)
    (search : HistorySearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  historyRun reader rows width ideograph (registrationBreaks reader regular plan) place search render"#;

fn search_refusal(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, SEARCH_REFUSAL, "Wire")?.check(SEARCH_REFUSAL_CHECKS)
}

const SEARCH_PRUNING_CHECKS: &str = r"def widthFloor (prefixAt : Nat → Nat) (startPos endPos : Nat) : Nat :=
  if startPos < endPos - 1 then prefixAt (endPos - 1) - prefixAt startPos else 0

def widthPrefix (advances : List Nat) (upto : Nat) : Nat :=
  min (advances.take upto).sum 9223372036854775807

def floorCost (low available : Nat) : Nat := min (low - available) lineCeiling

def pickLine (kept : Option LineRank) (rank : LineRank) : LineRank :=
  match kept with
  | none => rank
  | some prior => if Search.precedes rank prior then rank else prior

def pruneScan (available : Nat) (kept : Option LineRank) :
    List (Option (Nat × LineRank)) → Option LineRank × Nat
  | [] => (kept,0)
  | none :: rest =>
    let result := pruneScan available kept rest
    (result.1,1 + result.2)
  | some (low,rank) :: rest =>
    let next := pickLine kept rank
    if Search.stop low available next.1 then (some next,1)
    else
      let result := pruneScan available (some next) rest
      (result.1,1 + result.2)

def fullWinner (kept : Option LineRank) (rows : List (Option (Nat × LineRank))) : Option LineRank :=
  bestRank (kept.toList ++ rows.filterMap (fun row => row.map Prod.snd))

def visitsUntil (available best : Nat) : List (Option (Nat × LineRank)) → Nat
  | [] => 0
  | none :: rest => 1 + visitsUntil available best rest
  | some (low,_) :: rest =>
    if best < floorCost low available then 1 else 1 + visitsUntil available best rest

def respectsFloor (available : Nat) : List (Option (Nat × LineRank)) → Prop
  | [] => True
  | none :: rest => respectsFloor available rest
  | some (low,_) :: rest =>
    (∀ later rank, some (later,rank) ∈ rest → floorCost low available ≤ rank.1) ∧
    respectsFloor available rest

def winnerOverrun (winner : Option LineRank) : Nat :=
  (winner.map Prod.fst).getD lineCeiling

def regularRows (advances : List Nat) (ordinal : Nat → Nat) (price : EdgePrice) (stop : Nat)
    (slots : List (Option LineEntry)) : List (Option (Nat × LineRank)) :=
  slots.map fun slot => slot.map fun entry =>
    (widthFloor (widthPrefix advances) (ordinal entry.1) (ordinal stop),extendLine .rust price stop entry)

def denseInspections (ends : Nat) : Nat :=
  ((List.range ends).map Nat.succ).sum

def workRows (rows : List (Option (Nat × LineRank))) : List (Option (Nat × Nat)) :=
  rows.map fun row => row.map fun value => (value.1,value.2.1)

def countRegular (available : Nat) (kept : Option Nat) :
    List (Option (Nat × Nat)) → Option Nat × Nat
  | [] => (kept,0)
  | none :: rest =>
    let result := countRegular available kept rest
    (result.1,1 + result.2)
  | some (low,cost) :: rest =>
    let best := min (kept.getD cost) cost
    if best < floorCost low available then (some best,1)
    else
      let result := countRegular available (some best) rest
      (result.1,1 + result.2)";

fn search_pruning(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, SEARCH_PRUNING, "Wire")?.check(SEARCH_PRUNING_CHECKS)
}

const REGULAR_WORK_CHECKS: &str = r"abbrev PricePlan := JsonDatum → BreakProblem × RegularMeter

structure RegularMeter where
  advances : List Nat
  ordinal : Nat → Nat
  available : Nat
  declared : Nat → Bool

def minimumTerm (suppressed : Bool) (advance trim : Nat) : Nat :=
  if suppressed then 0 else advance - trim

def minimumPrefix (widths : List Nat) : Nat :=
  widths.foldl (fun prior own => min (prior + own) 9223372036854775807) 0

def regularBarrier (problem : BreakProblem) (k : Nat) : Bool :=
  k == problem.stop || problem.forced k

def regularEnd (problem : BreakProblem) (k : Nat) : Bool :=
  regularBarrier problem k || problem.permitted k

def keepBlocked {α : Type} (input : RegularMeter) (k : Nat) (slots : List (Option α)) : List (Option α) :=
  if input.declared k then none :: slots else slots

def keepReached {α : Type} (problem : BreakProblem) (k : Nat)
    (item : Option α) (slots : List (Option α)) : List (Option α) :=
  if regularBarrier problem k then [item] else item :: slots

def regularScan (problem : BreakProblem) (input : RegularMeter) (price : EdgePrice) :
    List (Option LineEntry) → List Nat → List LineEntry × List Nat
  | _,[] => ([],[])
  | slots,k :: ks =>
    if regularEnd problem k then
      let rows := regularRows input.advances input.ordinal price k slots
      let decision := pruneScan input.available none rows
      let item := decision.1.map fun rank => (k,rank)
      let rest := regularScan problem input price (keepReached problem k item slots) ks
      (item.toList ++ rest.1,decision.2 :: rest.2)
    else regularScan problem input price (keepBlocked input k slots) ks

def boundedPrices (input : RegularMeter) (price : EdgePrice) : Prop :=
  (∀ a b, a < b → input.ordinal a ≤ input.ordinal b) ∧
  ∀ a b, a < b →
    floorCost (widthFloor (widthPrefix input.advances) (input.ordinal a) (input.ordinal b))
      input.available ≤ (price a b).1

def widowMeter : RegularMeter :=
  ⟨[1,1,1],(· / 3),3,(fun k => k == 2 || k == 3 || k == 6)⟩

def costSlots (slots : List (Option LineEntry)) : List (Option (Nat × Nat)) :=
  slots.map fun slot => slot.map fun entry => (entry.1,entry.2.1)

def costRows (input : RegularMeter) (cost : Nat → Nat → Nat) (k : Nat)
    (slots : List (Option (Nat × Nat))) : List (Option (Nat × Nat)) :=
  slots.map fun slot => slot.map fun entry =>
    (widthFloor (widthPrefix input.advances) (input.ordinal entry.1) (input.ordinal k),
      lineSum .spec entry.2 (cost entry.1 k))

def costScan (problem : BreakProblem) (input : RegularMeter) (cost : Nat → Nat → Nat) :
    List (Option (Nat × Nat)) → List Nat → List Nat
  | _,[] => []
  | slots,k :: ks =>
    if regularEnd problem k then
      let rows := costRows input cost k slots
      let result := countRegular input.available none rows
      let item := result.1.map fun overrun => (k,overrun)
      result.2 :: costScan problem input cost (keepReached problem k item slots) ks
    else costScan problem input cost (keepBlocked input k slots) ks

def partitionPlan (problem : BreakProblem) (mandatory : List Nat) (base : Nat)
    (positions : List Nat) : Prop :=
  ∀ k ∈ positions, base ≤ k ∧ partitionFloor mandatory k =
    max base (partitionFloor (positions.filter (regularBarrier problem)) k)

def openSlots (base : Nat) (table : List LineEntry) (slots : List (Option LineEntry)) : Prop :=
  slots.filterMap id = (table.filter fun item => decide (base ≤ item.1)).reverse

def regularPass (problem : BreakProblem) (input : RegularMeter) (retry : Bool) : List LineEntry × List Nat :=
  let result := regularScan problem input (problem.price retry) [some (0,0,0,0)] (workPositions problem.stop)
  ((0,0,0,0) :: result.1,result.2)

def inspectCosts (available : Nat) : Nat → List (Option (Nat × Nat)) → Nat × Nat
  | kept,[] => (kept,0)
  | kept,none :: tail =>
    let rest := inspectCosts available kept tail
    (rest.1,1 + rest.2)
  | kept,some (low,cost) :: tail =>
    let best := if kept = 0 then 0 else min kept cost
    if best < floorCost low available then (best,1)
    else
      let rest := inspectCosts available best tail
      (rest.1,1 + rest.2)

def unitCharges (amounts : List Nat) : List Nat :=
  amounts.flatMap fun amount => List.replicate amount 1

def chargeUntil (limit : Nat) : Nat → List Nat → Option Nat
  | used,[] => withinWork limit used
  | used,n :: ns => if used > limit then none else chargeUntil limit (used + n) ns

def regularWork (reader : SavedReader) (limit : Nat) (problem : BreakProblem)
    (input : RegularMeter) (retry : Bool) : Option Nat :=
  let first := (regularPass problem input false).2
  let second := (regularPass problem input true).2
  let projected := costScan problem input (fun a b => (problem.price false a b).1)
    [some (0,0)] (workPositions problem.stop)
  match reader with
  | .rust => chargeAll (2^64 - 1) limit 0 (unitCharges (if retry then first ++ second else first))
  | .haskell => retryWork limit retry (withinWork limit projected.sum)
  | .ocaml | .racket => retryWork limit retry (chargeUntil limit 0 projected)
  | .spec => withinWork limit (bothPasses retry first.sum)

def regularPath (reader : SavedReader) (problem : BreakProblem) (input : RegularMeter)
    (retry : Bool) : Option (List Nat) :=
  match reader with
  | .rust => Search.backtrack (lineLink (regularPass problem input retry).1) (problem.stop + 1)
  | _ => linePath reader (problem.price retry) problem.stop problem.forced problem.permitted

def regularRequired (problem : BreakProblem) (input : RegularMeter) : Nat :=
  let path := linePath .spec (problem.price false) problem.stop problem.forced problem.permitted
  bothPasses (needsWidowPass problem (path.getD [])) (regularPass problem input false).2.sum

def regularLines (reader : SavedReader) (limit : Nat) (problem : BreakProblem)
    (input : RegularMeter) : Option (List Nat × Bool) := do
  let pass := regularPath reader problem input
  let natural ← pass false
  let retry := needsWidowPass problem natural
  let _ ← regularWork reader limit problem input retry
  let alternate ← if retry then pass true else some natural
  return selectLines reader problem natural alternate

def regularPrices (problem : BreakProblem) (input : RegularMeter) : Prop :=
  (∀ retry, boundedPrices input (problem.price retry)) ∧
    (∀ a b, (problem.price true a b).1 = (problem.price false a b).1)

def rawPlan (plan : PricePlan) : SpecialPlan :=
  fun value => ((plan value).1,(plan value).2.declared)

def regularBreaks (reader : SavedReader) (limit : Nat) (plan : PricePlan) : LinePreparation :=
  fun value =>
    let (problem,input) := plan value
    match regularLines reader limit problem input with
    | none => .error .exhausted
    | some _ => .ok problem

def priceExample : PricePlan := fun _ => (widowChoice,widowMeter)

def pricedBreaks (reader : SavedReader) (plan : PricePlan) : LinePreparation :=
  registrationBreaks reader (regularBreaks reader searchLimit plan) (rawPlan plan)

def pricedRun {Step : Type} (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (plan : PricePlan) (place : LinePlacement)
    (search : HistorySearch Step) (render : PageRendering Step) : List (List UInt8) → Transcript :=
  historyRun reader rows width ideograph (pricedBreaks reader plan) place search render

def unitProblem (length : Nat) : BreakProblem :=
  ⟨length,(fun _ => false),(fun _ => true),(fun _ => zeroPrice),(fun a b => b - a),none⟩";

fn regular_work(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, REGULAR_WORK, "Wire")?.check(REGULAR_WORK_CHECKS)
}

const EDGE_COST_CHECKS: &str = r"def feeSum (a b : Nat) : Nat :=
  if (a : Int) > (lineCeiling : Int) - b then lineCeiling else a + b

def lineProduct (reader : SavedReader) (a b : Nat) : Nat :=
  match reader with
  | .rust => min (min (a * b) 18446744073709551615) lineCeiling
  | .ocaml => if b ≠ 0 ∧ a > lineCeiling / b then lineCeiling else a * b
  | _ => min (a * b) lineCeiling

def feeRepeat (count rate : Nat) : Nat :=
  if count ≤ 18446744073709551615 then lineProduct .rust count rate
  else if rate = 0 then 0 else lineCeiling

def feeDelta (available : Nat) (width : Option Int) : Int :=
  max (-9223372036854775808) (min 9223372036854775807
    ((available : Int) - width.getD 9223372036854775807))

def exactOverrun (available : Nat) (width : Option Int) : Nat :=
  match width with
  | none => lineCeiling
  | some width => min (width - available).toNat lineCeiling

def componentOverrun (reader : SavedReader) (available : Nat) (width : Option Int) : Nat :=
  match reader with
  | .rust =>
    let delta := feeDelta available width
    if 0 ≤ delta then 0 else min delta.natAbs lineCeiling
  | .ocaml =>
    let value := width.getD 9223372036854775807
    if value = 9223372036854775807 then lineCeiling
    else if value ≤ available then 0 else min (value - available).toNat lineCeiling
  | .haskell =>
    match width with
    | none => min (2^62) lineCeiling
    | some value => min (max 0 (value - available)).toNat lineCeiling
  | .racket =>
    match width with
    | none => lineCeiling
    | some value => if value ≤ available then 0 else min (value - available).toNat lineCeiling
  | .spec => exactOverrun available width

def shortUnits (available : Nat) (width : Option Int) (em : Nat) : Nat :=
  match width with
  | none => 0
  | some width => min (available - width).toNat (1000 * em)

def roundedParts (miss em : Nat) : Nat :=
  (1440 * miss + em) / (2 * em)

def rustParts (delta : Int) (base : Nat) : Nat :=
  if delta < 0 then 0 else
    let em := max base 1
    let miss := min delta.toNat (lineProduct .rust em 1000)
    let numerator := lineSum .rust (lineProduct .rust miss (720 * 2)) em
    let denominator := lineProduct .rust em 2
    if denominator = 0 then 0 else numerator / denominator

def componentParts (reader : SavedReader) (available : Nat) (width : Option Int) (em : Nat) : Nat :=
  match reader with
  | .rust => rustParts (feeDelta available width) em
  | .ocaml =>
    let measured := width.getD 9223372036854775807
    if (available : Int) ≤ measured then 0 else
      roundedParts (min (feeDelta available width).toNat (em * 1000)) em
  | .racket =>
    match width with
    | none => 0
    | some value =>
      if (available : Int) ≤ value then 0 else
        let missed := min ((available : Int) - value).toNat (1000 * em)
        (2 * 720 * missed + em) / (2 * em)
  | .haskell | .spec => roundedParts (shortUnits available width em) em

def partWeight (last even : Bool) : Nat :=
  if last then 1 else if even then 200 else 100

def componentBadness (reader : SavedReader) (parts : Nat) (last even : Bool) : Nat :=
  let weight := partWeight last even
  let square := lineProduct reader parts parts
  match reader with
  | .rust => lineProduct .rust square weight
  | .ocaml => if last then square else lineProduct .ocaml weight square
  | .racket => lineProduct .racket weight square
  | .haskell => weight * parts * parts
  | .spec => weight * (parts * parts)

def exactFee (bad disc war formula widow : Nat) : Nat :=
  min (bad + disc + war + formula + widow) lineCeiling

def feeTotal (reader : SavedReader) (bad disc war formula widow : Nat) : Nat :=
  match reader with
  | .rust =>
    let charges := lineSum .rust (lineSum .rust disc war) (lineSum .rust formula widow)
    lineSum .rust bad charges
  | .ocaml =>
    let charges := feeSum (feeSum (feeSum disc war) formula) widow
    feeSum bad charges
  | .racket =>
    let charged := lineSum .racket (lineSum .racket disc war) formula
    lineSum .racket (lineSum .racket bad charged) widow
  | .haskell => min (bad + disc + war + formula + widow) (2^62 - 1)
  | .spec => exactFee bad disc war formula widow

def edgeCost (reader : SavedReader) (available : Nat) (width : Option Int) (em : Nat)
    (last even : Bool) (disc war formula widow : Nat) : Nat × Nat :=
  let parts := componentParts reader available width em
  let bad := componentBadness reader parts last even
  (componentOverrun reader available width,feeTotal reader bad disc war formula widow)

def exactEdge (available : Nat) (width : Option Int) (em : Nat)
    (last even : Bool) (disc war formula widow : Nat) : Nat × Nat :=
  let parts := roundedParts (shortUnits available width em) em
  (exactOverrun available width,exactFee (partWeight last even * (parts * parts)) disc war formula widow)";

fn edge_costs(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, EDGE_COSTS, "Wire")?.check(EDGE_COST_CHECKS)
}

const DISPLAY_FORMULA_CHECKS: &str = r"def disjointMath (rows : ClassRows) : Prop :=
  ∀ key, 17 ∈ classNumbers rows key → 18 ∉ classNumbers rows key

def classPriority (numbers : List Nat) : Option Nat :=
  if 17 ∈ numbers then some 17 else if 18 ∈ numbers then some 18 else none

def scalarMathClass (rows : ClassRows) (width : Char → Option Char) (ideograph : Char → Bool)
    (c : Char) : Option Nat :=
  if scalarListed rows width ideograph c 17 then some 17
  else if scalarListed rows width ideograph c 18 then some 18 else none

def followingClass (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (piece : List Char) : Option Nat :=
  match reader with
  | .rust =>
    match piece with
    | [c] => scalarMathClass rows width ideograph c
    | _ => none
  | .ocaml => (ocamlSingle piece).bind (scalarMathClass rows width ideograph)
  | .haskell => selectedMathClass rows width piece
  | .racket =>
    let key := racketMathKey rows width piece
    if piece.length == 1 then (racketListings rows ideograph key).find? formulaClass else none
  | .spec =>
    match piece with
    | [c] => classPriority (classNumbers rows (mathKey rows width c))
    | _ => none

def insideDisplay (reader : SavedReader) (ranges : List (Nat × Nat)) (stop offset prior : Nat) : Bool :=
  match reader with
  | .rust =>
    prior != 0 && ranges.any (fun r =>
      r.1 == 0 && r.2 == stop && r.1 < offset && offset < r.2)
  | .haskell => decide (0 < offset ∧ offset < stop) && ranges.contains (0,stop)
  | .ocaml | .racket =>
    ranges.any (fun range =>
      range.1 == 0 && range.2 == stop && range.1 < offset && offset < range.2)
  | .spec => decide (((0,stop) ∈ ranges ∧ 0 < offset) ∧ offset < stop)

def tokenFee (number : Option Nat) : Nat :=
  match number with
  | some 17 => 0
  | some 18 => 5184000000
  | _ => 10368000000

def displayFee (reader : SavedReader) (rows : ClassRows) (width : Char → Option Char)
    (ideograph : Char → Bool) (ranges : List (Nat × Nat)) (stop offset prior : Nat) (piece : List Char) : Nat :=
  if insideDisplay reader ranges stop offset prior
  then tokenFee (followingClass reader rows width ideograph piece)
  else 0

def threeTokenCosts (reader : SavedReader) (symbolWidth : Nat) (ranges : List (Nat × Nat)) : Nat × Nat :=
  let available := symbolWidth + 8
  let rows : ClassRows := [(['='],17),(['+'],18),(['+'],27)]
  let fee := displayFee reader rows (fun _ => none) (fun _ => false) ranges 3
  let first := fun w f => (edgeCost reader available (some w) 8 false false 0 0 f 0).2
  let last := fun w => (edgeCost reader available (some w) 8 true false 0 0 0 0).2
  (lineSum reader (first 8 (fee 1 1 ['='])) (last available),
   lineSum reader (first available (fee 2 2 ['+'])) (last 8))";

fn display_formula(tree: &Tree) -> Result<(), Error> {
    Definitions::read(tree, DISPLAY_FORMULA, "Wire")?.check(DISPLAY_FORMULA_CHECKS)
}

fn paragraph_options(tree: &Tree, production: &str) -> Result<(), Error> {
    math_tokens(tree)?;
    tree.primitives(
        required(
            tree,
            "crates/jlreq-conformance/src/sample_engine/protocol.rs",
        )?,
        SHAPED_ARGUMENTS,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/model.rs")?,
        CLUSTER_OVERRIDES,
    )?;
    tree.primitives(
        required(tree, "crates/jlreq-core/src/normalize.rs")?,
        SHAPED_COVERAGE,
    )?;
    let paragraph = Definitions::read(tree, PARAGRAPH, "Wire")?;
    paragraph.check(OPTION_FIELDS)?;
    paragraph.check(KINSOKU_OVERRIDES)?;
    profile_rows(tree, &paragraph, production)?;
    paragraph.check(STYLE_INPUT)?;
    paragraph.check(STYLE_VALUES)?;
    paragraph.check(CLUSTER_KEYS)?;
    paragraph.check(CONSTRUCT_ISSUES)?;
    let breaks = Definitions::read(tree, BREAKS, "Wire")?;
    breaks.check(FURIWAKE_CHECKS)?;
    breaks.check(TAB_SHAPES)?;
    breaks.check(REFUSAL_SHAPES)?;
    let tokens = Definitions::read(tree, MATH_TOKENS, "Wire")?;
    tokens.check(MATH_TOKEN_SHAPES)?;
    tokens.check(CALLER_SHAPES)?;
    let replies = Definitions::read(tree, REPLIES, "Wire")?;
    replies.check(REPLY_FIELDS)?;
    replies.check(WRITER_SHAPES)?;
    note_inputs(tree)?;
    attachment_inputs(tree)?;
    document_references(tree, production)?;
    document_dispatch(tree)?;
    continuous_layout(tree)?;
    paragraph_output(tree)?;
    illustration_priority(tree)?;
    line_search(tree)?;
    paragraph_limits(tree)?;
    heading_admission(tree)?;
    note_admission(tree)?;
    note_order(tree)?;
    note_overflow(tree)?;
    table_admission(tree)?;
    page_failure(tree)?;
    heading_pair(tree)?;
    table_failure(tree)?;
    line_addresses(tree)?;
    search_work(tree)?;
    search_refusal(tree)?;
    search_pruning(tree)?;
    regular_work(tree)?;
    edge_costs(tree)?;
    display_formula(tree)
}

fn setting_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    model.check(CONSTRUCT_FIELDS)?;
    model.check(ANNOTATION_FIELDS)?;
    for (end, test) in [(">=", "≥"), (">", ">")] {
        let settings = SETTINGS.replace("SAFETY", end);
        for (start, inside) in [("<", "≤"), ("<=", "<")] {
            if model
                .primitives(production, &settings.replace("START", start))
                .is_ok()
            {
                model.check(&RUBY_RANGES.replace("START", inside))?;
                return model.check(&ENDPOINTS.replace("SAFETY", test));
            }
        }
    }
    Err(Error::Unsupported("paragraph settings"))
}

const ENDPOINTS: &str = r"def breakInside (limit : Nat) (boundaries : List Nat) (offset : Nat) : Bool :=
  if offset == 0 || offset SAFETY limit || !boundaries.contains offset then false else true

def validStop (entry : Option Int × Bool) : Bool :=
  if (positiveUnit entry.1).isNone then false else entry.2

def settingFault (breaks constructs : List Bool) (stops : List (Option Int × Bool))
    (indent measure : Int) (alignment : Bool) (minimum : Int) (mode style : Bool) : Option Nat :=
  if !(breaks.all id) then some 0
  else if !(constructs.all id) then some 1
  else if !(stops.all validStop) then some 2
  else if indent < 0 ∨ indent ≥ measure then some 3
  else if !alignment then some 4
  else if minimum ≤ 0 ∨ minimum > 65535 then some 5
  else if !mode then some 6
  else if !style then some 7
  else none";

const SETTINGS: &str = r#"const SHAPED_TEXT_FIELDS: &[&str] = &["source", "size", "frame", "clusters"];

const STYLE_CHOICES: &[(&str, &[&str])] = &[
    (
        "kinsoku.level",
        &["very-loose", "loose", "strict", "very-strict"],
    ),
    (
        "adjustment.reduction_table",
        &["table-3", "table-4", "table-5"],
    ),
    ("spacing.line_end_punctuation", &["half-em", "solid"]),
    ("spacing.line_end_full_stop_comma", &["preferred", "jis"]),
    (
        "spacing.line_head_opening_bracket",
        &["pattern-1", "pattern-2", "pattern-3"],
    ),
    ("ruby.overhang_kana", &["kana", "jis", "any", "none"]),
    ("ruby.overhang_indent", &["permitted", "prohibited"]),
    ("ruby.alignment", &["nakatsuki", "katatsuki"]),
    ("ruby.group_distribution", &["jis", "flush"]),
    ("ruby.jukugo_layout", &["group", "phonetic"]),
    (
        "kinsoku.iteration_mark_at_line_head",
        &["prohibited", "permitted", "replaced"],
    ),
    ("adjustment.hanging_punctuation", &["none", "hanging"]),
    (
        "kinsoku.grouped_numeral_before_western",
        &["breakable", "unbreakable"],
    ),
    ("spacing.inseparable_kind", &["mark-family", "member"]),
    (
        "spacing.sentence_medial_dividing_mark",
        &["solid", "quarter-em"],
    ),
    (
        "adjustment.japanese_latin_expansion_ceiling",
        &["half-em", "third-em", "rigid"],
    ),
    ("adjustment.expansion_order", &["jis", "implementation"]),
    (
        "adjustment.preference",
        &["least-adjustment", "even-texture"],
    ),
    ("adjustment.remainder", &["leading", "trailing"]),
    (
        "classification.unlisted_code_point",
        &["by-frame", "ideographic"],
    ),
    (
        "classification.ambiguous_context",
        &["lowest-class", "highest-class"],
    ),
    (
        "classification.grouped_numeral_qualification",
        &["by-width", "by-role"],
    ),
    ("kinsoku.relaxation_mechanism", &["reclassify", "matrix"]),
];

const PROFILES: &[&str] = &[
    "jlreq-2020",
    "book-2020",
    "magazine-2020",
    "newspaper-2020",
    "jis-reading-2020",
];

fn validate_items(
    request: &Map<String, Value>,
    name: &str,
    check: impl Fn(&Value) -> Result<(), ValidationError>,
) -> Result<(), ValidationError> {
    if let Some(items) = request.get(name) {
        for entry in array(items, name)? {
            check(entry)?;
        }
    }
    Ok(())
}

fn validate_break(value: &Value, source: &str) -> Result<(), ValidationError> {
    let entry = object(value, "break")?;
    only_fields(entry, &["offset", "kind"], "break")?;
    let offset = offset(entry.get("offset"), "break offset")?;
    if offset == 0 || offset SAFETY source.len() || !source.is_char_boundary(offset) {
        return Err("break offset must be an internal UTF-8 boundary".into());
    }
    enum_string(
        entry.get("kind"),
        "break kind",
        &["allowed", "mandatory", "discretionary"],
    )?;
    Ok(())
}

fn annotated_fields(
    construct: &Map<String, Value>,
    kind: &str,
    format: TextFormat,
) -> Result<(), ValidationError> {
    if kind == "script" && matches!(format, TextFormat::Document) {
        only_fields(
            construct,
            &["kind", "range", "annotation", "position"],
            "script construct",
        )?;
        if let Some(side) = construct.get("position") {
            enum_string(Some(side), "script position", &["superscript", "subscript"])?;
        }
        Ok(())
    } else {
        only_fields(
            construct,
            &["kind", "range", "annotation"],
            "annotated construct",
        )
    }
}

fn validate_construct(
    value: &Value,
    source: &str,
    format: TextFormat,
) -> Result<(), ValidationError> {
    let construct = object(value, "construct")?;
    let kind = string(construct.get("kind"), "construct kind")?;
    let base_fields = &["kind", "range"];
    match kind {
        "ruby" => {
            only_fields(
                construct,
                &["kind", "range", "ruby_kind", "annotation", "runs"],
                "ruby construct",
            )?;
            let base = validate_source_range(construct, source, "construct range")?;
            enum_string(
                construct.get("ruby_kind"),
                "ruby kind",
                &["mono", "group", "jukugo"],
            )?;
            let reading = validate_annotation(required(construct, "annotation")?, "ruby annotation")?;
            for run in array(required(construct, "runs")?, "ruby runs")? {
                let run = object(run, "ruby run")?;
                only_fields(run, &["base", "annotation"], "ruby run")?;
                validate_ruby_slice(required(run, "base")?, source, base)?;
                validate_ruby_slice(required(run, "annotation")?, reading, (0, reading.len()))?;
            }
        },
        "emphasis-dots" => {
            only_fields(construct, &["kind", "range", "mark"], "emphasis construct")?;
            validate_source_range(construct, source, "construct range")?;
            one_char(construct.get("mark"), "emphasis mark")?;
        },
        "furiwake" => {
            only_fields(
                construct,
                &["kind", "range", "columns", "line_gap"],
                "furiwake construct",
            )?;
            validate_source_range(construct, source, "construct range")?;
            positive_u16(construct.get("columns"), "furiwake columns")?;
            non_negative_i32(construct.get("line_gap"), "furiwake line gap")?;
        },
        "jidori" => {
            only_fields(construct, &["kind", "range", "cells"], "jidori construct")?;
            validate_source_range(construct, source, "construct range")?;
            positive_u16(construct.get("cells"), "jidori cells")?;
        },
        "reference-mark" | "script" => {
            annotated_fields(construct, kind, format)?;
            validate_source_range(construct, source, "construct range")?;
            validate_annotation(required(construct, "annotation")?, "construct annotation")?;
        },
        "tate-chu-yoko" | "warichu" | "formula" => {
            only_fields(construct, base_fields, "construct")?;
            validate_source_range(construct, source, "construct range")?;
        },
        _ => return Err(format!("unknown construct kind {kind:?}").into()),
    }
    Ok(())
}

fn validate_annotation<'a>(value: &'a Value, name: &str) -> Result<&'a str, ValidationError> {
    let annotation = object(value, name)?;
    only_fields(annotation, SHAPED_TEXT_FIELDS, name)?;
    validate_shaped_text(annotation, name)?;
    string(annotation.get("source"), name)
}

fn validate_source_range(
    object: &Map<String, Value>,
    source: &str,
    name: &str,
) -> Result<(usize, usize), ValidationError> {
    let (start, end) = range(required(object, "range")?, name)?;
    if end > source.len() || !source.is_char_boundary(start) || !source.is_char_boundary(end) {
        return Err(format!("{name} must be a source UTF-8 range").into());
    }
    Ok((start, end))
}

fn invalid_ruby_slice(
    text: &str,
    (first, limit): (usize, usize),
    (start, end): (usize, usize),
) -> bool {
    start START first || end > limit || !text.is_char_boundary(start) || !text.is_char_boundary(end)
}

fn validate_ruby_slice(
    value: &Value,
    text: &str,
    bounds: (usize, usize),
) -> Result<(), ValidationError> {
    let endpoints = range(value, "ruby run range")?;
    if invalid_ruby_slice(text, bounds, endpoints) {
        return Err("ruby runs must use UTF-8 slices of the base and annotation".into());
    }
    Ok(())
}

fn validate_tab_stop(value: &Value) -> Result<(), ValidationError> {
    let stop = object(value, "tab stop")?;
    only_fields(stop, &["position", "alignment", "character"], "tab stop")?;
    positive_i32(stop.get("position"), "tab position")?;
    let alignment = enum_string(
        stop.get("alignment"),
        "tab alignment",
        &["start", "center", "end", "character"],
    )?;
    match (alignment, stop.get("character")) {
        ("character", Some(character)) => {
            one_char(Some(character), "tab character")?;
        },
        ("character", None) => return Err("character-aligned tab needs character".into()),
        (_, Some(_)) => return Err("only a character-aligned tab accepts character".into()),
        (_, None) => {},
    }
    Ok(())
}

fn validate_style(value: &Value) -> Result<(), ValidationError> {
    if value.is_string() {
        enum_string(Some(value), "style profile", PROFILES)?;
        return Ok(());
    }
    let style = object(value, "style")?;
    let names: BTreeSet<&str> = STYLE_CHOICES
        .iter()
        .map(|(name, _)| *name)
        .chain(std::iter::once("profile"))
        .collect();
    for (name, setting) in style {
        if !names.contains(name.as_str()) {
            return Err(format!("unknown style setting {name:?}").into());
        }
        if name == "profile" {
            enum_string(Some(setting), "style profile", PROFILES)?;
            continue;
        }
        let choices = STYLE_CHOICES
            .iter()
            .find_map(|(candidate, choices)| (*candidate == name).then_some(*choices))
            .ok_or_else(|| format!("unknown style setting {name:?}"))?;
        enum_string(Some(setting), name, choices)?;
    }
    let answer = |name: &str| style.get(name).and_then(Value::as_str);
    if !compatible_kinsoku(
        answer("kinsoku.level"),
        answer("kinsoku.grouped_numeral_before_western"),
        answer("kinsoku.relaxation_mechanism"),
    ) {
        return Err("incompatible settings for very-strict kinsoku".into());
    }
    Ok(())
}

/// Each profile sets the grouped numeral boundary to `breakable` and relaxation to `reclassify`.
/// The strictest level requires explicit overrides of both choices.
fn compatible_kinsoku(
    level: Option<&str>,
    numeral: Option<&str>,
    relaxation: Option<&str>,
) -> bool {
    level != Some("very-strict") || (numeral == Some("unbreakable") && relaxation == Some("matrix"))
}

fn writing_mode(value: Option<&Value>) -> Result<&str, ValidationError> {
    enum_string(value, "writing_mode", &["horizontal-tb", "vertical-rl"])
}

fn positive_u16(value: Option<&Value>, name: &str) -> Result<u16, ValidationError> {
    let value = value
        .and_then(Value::as_u64)
        .and_then(|value| match u16::try_from(value) {
            Ok(narrowed) => Some(narrowed),
            Err(_) => None,
        })
        .ok_or_else(|| format!("{name} must be a u16 integer"))?;
    if value == 0 {
        Err(format!("{name} must be positive").into())
    } else {
        Ok(value)
    }
}

fn one_char(value: Option<&Value>, name: &str) -> Result<char, ValidationError> {
    let value = string(value, name)?;
    let mut characters = value.chars();
    let character = characters
        .next()
        .ok_or_else(|| format!("{name} must not be empty"))?;
    if characters.next().is_some() {
        Err(format!("{name} must contain one Unicode scalar").into())
    } else {
        Ok(character)
    }
}"#;

const SOURCE_RANGES: &str = r"def haskellScalarBytes (c : Char) : Nat :=
  let code := c.toNat
  if code < 128 then 1 else if code < 2048 then 2 else if code < 65536 then 3 else 4

def haskellEdges (chars : List Char) : List Nat :=
  (chars.map haskellScalarBytes).scanl (· + ·) 0

def rustBoundary (source : String) (offset : Nat) : Bool :=
  (String.Pos.Raw.mk offset).isValid source

def racketBoundary (source : String) (offset : Nat) : Bool :=
  decide (offset ≤ source.utf8ByteSize) && (source.toByteArray.extract 0 offset).validateUTF8

def ocamlLeader (byte : UInt8) : Bool :=
  decide (byte < 128 ∨ byte ≥ 192)

def ocamlBoundary (source : String) (offset : Nat) : Bool :=
  if offset > source.utf8ByteSize then false
  else if offset = source.utf8ByteSize then true
  else if h : String.Pos.Raw.mk offset < source.rawEndPos then
    ocamlLeader (source.getUTF8Byte ⟨offset⟩ h)
  else false

def rustSpans (source : String) : Nat → List (Nat × Nat) → Bool
  | cursor, [] => cursor == source.utf8ByteSize
  | cursor, (a,b) :: rest =>
    if a ≥ b then false
    else if a START cursor || b > source.utf8ByteSize then false
    else if !rustBoundary source a || !rustBoundary source b then false
    else rustSpans source b rest

def haskellSpans (chars : List Char) (cursor : Nat) (spans : List (Nat × Nat)) : Bool :=
  let ends := cursor :: spans.map Prod.snd
  let checks := ends.zipWith (fun previous pair =>
    previous == pair.1 && pair.1 < pair.2 && (haskellEdges chars).contains pair.2) spans
  checks.all id &&
    cursor + (spans.map (fun pair => pair.2 - pair.1)).sum == (chars.map haskellScalarBytes).sum

def foldedSpans (boundary : Nat → Bool) : Nat → List (Nat × Nat) → Option Nat
  | cursor, [] => some cursor
  | cursor, (a,b) :: rest =>
    if cursor == a && cursor < b && boundary b then foldedSpans boundary b rest else none

def sourceCoverage (reader : SavedReader) (chars : List Char) (spans : List (Nat × Nat)) : Bool :=
  let source := String.ofList chars
  match reader with
  | .spec => clusterCoverage (haskellEdges chars) source.utf8ByteSize 0 spans
  | .rust => rustSpans source 0 spans
  | .haskell => haskellSpans chars 0 spans
  | .ocaml => foldedSpans (ocamlBoundary source) 0 spans == some source.utf8ByteSize
  | .racket => foldedSpans (racketBoundary source) 0 spans == some source.utf8ByteSize

def coveredEnd (cursor : Nat) (spans : List (Nat × Nat)) : Nat :=
  spans.foldl (fun _ pair => pair.2) cursor";

const REQUIRED_FIELDS: &str = r#"def nativeBounds (reader : SavedReader) (limit a b : Nat) : Bool :=
  match reader with
  | .rust => decide (a < b ∧ b ≤ 18446744073709551615)
  | .haskell => decide (a ≤ 9223372036854775807 ∧ b ≤ 9223372036854775807 ∧ a < b)
  | .ocaml => decide (a ≤ 2147483647 ∧ b ≤ 2147483647)
  | .racket => decide (a ≤ b ∧ b ≤ limit)
  | .spec => true

def inputOffsets (reader : SavedReader) (limit : Nat) : SavedCheck
  | .array [.number a,.number b] =>
    decide (0 ≤ a ∧ 0 ≤ b) && nativeBounds reader limit a.toNat b.toNat
  | _ => false

def inputOverride (check : SavedCheck) (value : JsonDatum) (key : String) : Bool :=
  match noteMember key value with
  | some item => check item
  | none => true

def inputClusterRole : SavedCheck :=
  savedChoice ["text","decimal-point","digit-group-separator","sentence-medial","sentence-terminator",
    "grouped-numeral","unit-symbol","quantity-symbol","formula","warichu-bracket"]

def clusterFields (reader : SavedReader) (limit : Nat) (value : JsonDatum) : Bool :=
  closedInput ["range","advance","size","frame","role"] value &&
    inputOffsets reader limit (noteField "range" value) &&
    savedMeasure reader .extent (noteField "advance" value) &&
    inputOverride (savedSize reader) value "size" && inputOverride (savedFrame reader) value "frame" &&
    inputOverride inputClusterRole value "role"

def inputClusters (reader : SavedReader) (chars : List Char) : SavedCheck
  | .array items => sourceCoverage reader chars (items.map noteInterval) &&
    items.all (clusterFields reader (String.ofList chars).utf8ByteSize)
  | _ => false

def measuredMessage : Nat → String
  | 0 => "unexpected request field"
  | 1 => "request source must be a string"
  | 2 => "invalid request size"
  | 3 => "invalid size inline"
  | 4 => "invalid size block"
  | 5 => "invalid request frame"
  | 6 => "invalid request clusters"
  | _ => "invalid line_extent"

def inputChars (value : JsonDatum) : List Char :=
  match noteField "source" value with
  | .text chars => chars
  | _ => []

def measuredIssue (reader : SavedReader) (value : JsonDatum) : Option Nat :=
  let size := noteField "size" value
  measuredFault (closedInput ["source","size","frame","clusters","line_extent","breaks","constructs",
      "tab_stops","first_line_indent","alignment","widow_minimum_clusters","writing_mode","style"] value)
    (ruleString (noteField "source" value)).isSome (closedInput ["inline","block"] size)
    (signedField size "inline") (signedField size "block")
    (savedFrame reader (noteField "frame" value))
    (inputClusters reader (inputChars value) (noteField "clusters" value)) (signedField value "line_extent")

def measuredCheck (reader : SavedReader) (settings : TextCheck) (value : JsonDatum) : Except String JsonDatum :=
  match measuredIssue reader value with
  | none => settings value
  | some code => .error (measuredMessage code)

def paragraphChecker (check : TextCheck) (next : BlockContent) : BlockContent :=
  fun line id input =>
    match input with
    | .document .. => next line id input
    | .paragraph value =>
      match check value with
      | .error reason => .inl (lineReason line reason)
      | .ok paragraph => next line id (.paragraph paragraph)

def measuredRun (reader : SavedReader) (settings : Bool → TextCheck) (next : BlockContent) :
    List (List UInt8) → Transcript :=
  blockRun reader (measuredCheck reader (settings true)) (paragraphChecker (measuredCheck reader (settings false)) next)

def firstParagraphProbe (fault : Bool → JsonDatum → Option String) : FrameContent :=
  fun line id input =>
    let answer := fun doc value =>
      match fault doc value with
      | none => Sum.inr id
      | some reason => Sum.inl (lineReason line reason)
    match input with
    | .paragraph value => answer false value
    | .document _ frame =>
      match frame.blocks with
      | [] => .inr id
      | item :: _ =>
        match prepareBlock .spec frame item with
        | .error reason => .inl (lineReason line reason)
        | .ok block => answer true block.text

def firstMeasurement : FrameContent :=
  firstParagraphProbe (fun _ value => (measuredIssue .spec value).map measuredMessage)"#;

fn measured_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    model.check(REQUIRED_FIELDS)?;
    for (gate, test) in [("<=", "≤"), ("<", "<")] {
        let fields = MEASURED.replace("POSITIVE", gate);
        for start in ["!=", "=="] {
            if model
                .primitives(production, &fields.replace("START", start))
                .is_ok()
            {
                model.check(&SOURCE_RANGES.replace("START", start))?;
                return model.check(&UNITS.replace("POSITIVE", test));
            }
        }
    }
    Err(Error::Unsupported("measured request fields"))
}

const UNITS: &str = r"def positiveUnit : Option Int → Option Int
  | none => none
  | some n =>
    if n < -2147483648 ∨ n > 2147483647 then none
    else if n POSITIVE 0 then none else some n

def measuredFault (closed source size : Bool) (width depth : Option Int)
    (frame clusters : Bool) (measure : Option Int) : Option Nat :=
  if !closed then some 0
  else if !source then some 1
  else if !size then some 2
  else if (positiveUnit width).isNone then some 3
  else if (positiveUnit depth).isNone then some 4
  else if !frame then some 5
  else if !clusters then some 6
  else if (positiveUnit measure).isNone then some 7
  else none

def clusterCoverage (boundaries : List Nat) (limit : Nat) : Nat → List (Nat × Nat) → Bool
  | cursor, [] => cursor == limit
  | cursor, (a,b) :: rest =>
    if a ≥ b then false
    else if a != cursor || b > limit then false
    else if !boundaries.contains a || !boundaries.contains b then false
    else clusterCoverage boundaries limit b rest";

const MEASURED: &str = r#"use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValidationError {
    detail: String,
    pub(crate) wire: Option<&'static str>,
}

impl ValidationError {
    fn message(reason: &'static str) -> Self {
        Self::from(reason).field(reason)
    }

    const fn or_field(self, reason: &'static str) -> Self {
        if self.wire.is_some() {
            self
        } else {
            self.field(reason)
        }
    }

    const fn field(mut self, message: &'static str) -> Self {
        self.wire = Some(message);
        self
    }
}

impl From<String> for ValidationError {
    fn from(message: String) -> Self {
        Self {
            detail: message,
            wire: None,
        }
    }
}

impl From<&str> for ValidationError {
    fn from(message: &str) -> Self {
        Self::from(message.to_owned())
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

const REQUEST_FIELDS: &[&str] = &[
    "source",
    "size",
    "frame",
    "clusters",
    "line_extent",
    "breaks",
    "constructs",
    "tab_stops",
    "first_line_indent",
    "alignment",
    "widow_minimum_clusters",
    "writing_mode",
    "style",
];

#[derive(Debug)]
pub(crate) enum UnitError {
    Missing,
    Range(std::num::TryFromIntError),
    NonPositive,
}

impl UnitError {
    fn describe(self, name: &str) -> ValidationError {
        match self {
            Self::Missing => format!("{name} must be an integer"),
            Self::Range(error) => format!("{name} is outside i32: {error}"),
            Self::NonPositive => format!("{name} must be positive"),
        }
        .into()
    }
}

fn checked_unit(value: Option<i64>) -> Result<i32, UnitError> {
    let value = value.ok_or(UnitError::Missing)?;
    i32::try_from(value).map_err(UnitError::Range)
}

fn i32_value(value: Option<&Value>, name: &str) -> Result<i32, ValidationError> {
    checked_unit(value.and_then(Value::as_i64)).map_err(|error| error.describe(name))
}

fn non_negative_i32(value: Option<&Value>, name: &str) -> Result<i32, ValidationError> {
    let value = i32_value(value, name)?;
    if value < 0 {
        Err(format!("{name} must not be negative").into())
    } else {
        Ok(value)
    }
}

pub(crate) fn positive_unit(value: Option<i64>) -> Result<i32, UnitError> {
    let value = checked_unit(value)?;
    if value POSITIVE 0 {
        Err(UnitError::NonPositive)
    } else {
        Ok(value)
    }
}

fn positive_i32(value: Option<&Value>, name: &str) -> Result<i32, ValidationError> {
    positive_unit(value.and_then(Value::as_i64)).map_err(|error| error.describe(name))
}

fn input_writing_mode(value: Option<&Value>) -> Result<&str, ValidationError> {
    writing_mode(value).map_err(|e| {
        e.field(if value.is_some_and(Value::is_string) {
            "invalid writing_mode"
        } else {
            "writing_mode must be a string"
        })
    })
}

#[derive(Clone, Copy)]
enum TextFormat {
    Paragraph,
    Document,
}

pub(crate) fn validate_request(value: &Value) -> Result<(), ValidationError> {
    validate_text(value, TextFormat::Paragraph)
}

fn validate_text(value: &Value, format: TextFormat) -> Result<(), ValidationError> {
    let request = object(value, "request")?;
    only_fields(request, REQUEST_FIELDS, "request")
        .map_err(|e| e.field("unexpected request field"))?;
    validate_shaped_text(request, "request")?;
    let line_extent = positive_i32(request.get("line_extent"), "line_extent")
        .map_err(|e| e.field("invalid line_extent"))?;

    let source = string(request.get("source"), "source")?;
    validate_items(request, "breaks", |entry| validate_break(entry, source))
        .map_err(|e| e.field("invalid breaks"))?;
    validate_items(request, "constructs", |entry| {
        validate_construct(entry, source, format)
    })
    .map_err(|e| e.field("invalid constructs"))?;
    validate_items(request, "tab_stops", validate_tab_stop)
        .map_err(|e| e.field("invalid tab_stops"))?;
    if let Some(first) = request.get("first_line_indent") {
        let indent = non_negative_i32(Some(first), "first_line_indent")
            .map_err(|e| e.field("invalid first_line_indent"))?;
        if indent >= line_extent {
            return Err(ValidationError::from(
                "first_line_indent must be smaller than line_extent",
            )
            .field("invalid first_line_indent"));
        }
    }
    if let Some(alignment) = request.get("alignment") {
        enum_string(
            Some(alignment),
            "alignment",
            &["start", "center", "end", "justify"],
        )
        .map_err(|e| e.field("invalid alignment"))?;
    }
    if let Some(widow) = request.get("widow_minimum_clusters") {
        positive_u16(Some(widow), "widow_minimum_clusters")
            .map_err(|e| e.field("invalid widow_minimum_clusters"))?;
    }
    if let Some(mode) = request.get("writing_mode") {
        input_writing_mode(Some(mode))?;
    }
    if let Some(style) = request.get("style") {
        validate_style(style).map_err(|e| e.field("invalid style"))?;
    }
    Ok(())
}

fn validate_shaped_text(shaped: &Map<String, Value>, name: &str) -> Result<(), ValidationError> {
    let source = string(shaped.get("source"), &format!("{name} source"))
        .map_err(|e| e.field("request source must be a string"))?;
    let value = required(shaped, "size").map_err(|e| e.field("invalid request size"))?;
    validate_size(value)?;
    frame(shaped.get("frame")).map_err(|e| e.field("invalid request frame"))?;
    validate_input_clusters(shaped, source).map_err(|e| e.field("invalid request clusters"))
}

fn validate_input_clusters(
    shaped: &Map<String, Value>,
    source: &str,
) -> Result<(), ValidationError> {
    let clusters = array(required(shaped, "clusters")?, "clusters")?;
    let mut expected_start = 0_usize;
    for entry in clusters {
        let cluster = object(entry, "cluster")?;
        only_fields(
            cluster,
            &["range", "advance", "size", "frame", "role"],
            "cluster",
        )?;
        let (start, end) = range(required(cluster, "range")?, "cluster range")?;
        if start START expected_start || end > source.len() {
            return Err("cluster ranges must cover the source exactly in order".into());
        }
        if !source.is_char_boundary(start) || !source.is_char_boundary(end) {
            return Err("cluster range must use UTF-8 boundaries".into());
        }
        non_negative_i32(cluster.get("advance"), "cluster advance")?;
        if let Some(value) = cluster.get("size") {
            validate_size(value)?;
        }
        if let Some(value) = cluster.get("frame") {
            frame(Some(value))?;
        }
        if let Some(value) = cluster.get("role") {
            enum_string(
                Some(value),
                "cluster role",
                &[
                    "text",
                    "decimal-point",
                    "digit-group-separator",
                    "sentence-medial",
                    "sentence-terminator",
                    "grouped-numeral",
                    "unit-symbol",
                    "quantity-symbol",
                    "formula",
                    "warichu-bracket",
                ],
            )?;
        }
        expected_start = end;
    }
    if expected_start != source.len() {
        return Err("cluster ranges must cover the source exactly in order".into());
    }
    Ok(())
}

fn validate_size(value: &Value) -> Result<(), ValidationError> {
    let size = object(value, "size").map_err(|e| e.field("invalid request size"))?;
    only_fields(size, &["inline", "block"], "size").map_err(|e| e.field("invalid request size"))?;
    positive_i32(size.get("inline"), "size inline").map_err(|e| e.field("invalid size inline"))?;
    positive_i32(size.get("block"), "size block").map_err(|e| e.field("invalid size block"))?;
    Ok(())
}

fn frame(value: Option<&Value>) -> Result<&str, ValidationError> {
    enum_string(value, "frame", &["full-em", "proportional", "half-em"])
}

fn offset_pair(value: &Value, name: &str) -> Result<(usize, usize), ValidationError> {
    let values = array(value, name)?;
    if values.len() != 2 {
        return Err(format!("{name} must contain exactly two offsets").into());
    }
    let start = offset(values.first(), &format!("{name} start"))?;
    let end = offset(values.get(1), &format!("{name} end"))?;
    Ok((start, end))
}

fn only_fields(
    object: &Map<String, Value>,
    allowed: &[&str],
    name: &str,
) -> Result<(), ValidationError> {
    if let Some(field) = object
        .keys()
        .find(|field| !allowed.contains(&field.as_str()))
    {
        return Err(format!("unknown {name} field {field:?}").into());
    }
    Ok(())
}

fn required<'a>(object: &'a Map<String, Value>, name: &str) -> Result<&'a Value, ValidationError> {
    Ok(object
        .get(name)
        .ok_or_else(|| format!("{name} is required"))?)
}

fn object<'a>(value: &'a Value, name: &str) -> Result<&'a Map<String, Value>, ValidationError> {
    Ok(value
        .as_object()
        .ok_or_else(|| format!("{name} must be an object"))?)
}

fn array<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], ValidationError> {
    Ok(value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("{name} must be an array"))?)
}

fn string<'a>(value: Option<&'a Value>, name: &str) -> Result<&'a str, ValidationError> {
    Ok(value
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{name} must be a string"))?)
}

fn enum_string<'a>(
    value: Option<&'a Value>,
    name: &str,
    choices: &[&str],
) -> Result<&'a str, ValidationError> {
    let value = string(value, name)?;
    if choices.contains(&value) {
        Ok(value)
    } else {
        Err(format!("unknown {name} {value:?}").into())
    }
}

fn offset(value: Option<&Value>, name: &str) -> Result<usize, ValidationError> {
    Ok(value
        .and_then(Value::as_u64)
        .and_then(|value| match usize::try_from(value) {
            Ok(narrowed) => Some(narrowed),
            Err(_) => None,
        })
        .ok_or_else(|| format!("{name} must be a non-negative platform-sized integer"))?)
}"#;

fn recorded_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    suite_fields(model, production)?;
    paragraph_fields(model, production)?;
    recorded_pages(model, production)?;
    recorded_settings(model, production)?;
    continuous_result(model, production)?;
    page_partition(model, production)?;
    recorded_objects(model, production)?;
    recorded_notes(model, production)?;
    document_outcome(model, production)
}

fn recorded_pages(model: &Definitions, production: &str) -> Result<(), Error> {
    for side in ["==", "!="] {
        let source = RECORDED.replace("SIDE", side);
        for (moved, kind) in [("!=", "!="), ("==", "!="), ("!=", "=="), ("==", "==")] {
            let candidate = source.replace("MOVED", moved).replace("MIXED", kind);
            if model.primitives(production, &candidate).is_ok() {
                let leaves = LEAVES.replace("SIDE", side);
                return model.check(&leaves.replace("MOVED", moved).replace("MIXED", kind));
            }
        }
    }
    Err(Error::Unsupported("recorded document placement"))
}

const LEAVES: &str =
    "def occupiedColumn (previous : Option Nat) (index cursor start : Nat) : Bool :=
  !(previous.any (fun prior => decide (prior ≥ index)) || start != cursor)

def recordedColumns (previous : Option Nat) (cursor stop : Nat) :
    List (Nat × Nat × Nat) → Bool
  | [] => cursor == stop
  | (index, start, finish) :: tail =>
    occupiedColumn previous index cursor start && decide (start < finish) &&
      recordedColumns (some index) finish stop tail

def rowsPartition (cursor stop : Nat) : List (Nat × Nat) → Prop
  | [] => cursor = stop
  | (start, finish) :: tail => start = cursor ∧ start < finish ∧ rowsPartition finish stop tail

def recordedSideEdge (limit left depth : Nat) : Bool :=
  if depth == 0 then false else decide (left + depth ≤ limit)

def recordedMargins (previous : Option Bool) : List Bool → Bool
  | [] => true
  | kind :: rest =>
    if previous.any (fun seen => seen MIXED kind) then false
    else recordedMargins (some kind) rest

def recordedLength : Option JsonDatum → Bool
  | none => true
  | some (.number value) => (positiveUnit (some value)).isSome
  | _ => false

def recordedContinuation (last part : NotePart) (start : Nat) (previous : Option (Nat × Nat)) : Bool :=
  let moved := last.address MOVED part.address
  last.anchor == part.anchor && last.stop == start &&
    last.next == (if moved then some part.address else none) &&
    previous == (if moved then some last.address else none)

def firstNoteLine (part : NotePart) (start : Nat) (previous : Option (Nat × Nat)) (seen : NoteSources) : Bool :=
  start == 0 && previous.isNone && !seen.body.contains part.name &&
    !seen.notes.contains part.name && seen.marks.contains part.anchor

def checkNoteLink (isEndnote : Bool) (endnote margin : Option NotePart)
    (part : NotePart) (start : Nat) (previous : Option (Nat × Nat)) (seen : NoteSources) : Bool :=
  let prior := if isEndnote then endnote else margin
  match prior with
  | some last =>
    if last.name == part.name then recordedContinuation last part start previous
    else last.next.isNone && firstNoteLine part start previous seen
  | none => firstNoteLine part start previous seen

def pageOutOfOrder (index next : Nat) (previous : Option Bool) (page : Nat × Bool) : Bool :=
  let (number, side) := page
  number != next || index != next / 2 || previous SIDE some side

def checkLeaves : Nat → Option Bool → List (Nat × Nat × Bool) → Bool
  | _, _, [] => true
  | next, previous, (index, number, side) :: rest =>
    !pageOutOfOrder index next previous (number, side) &&
      checkLeaves (next + 1) (some side) rest

def leaves : Nat → Bool → Nat → List (Nat × Nat × Bool)
  | _, _, 0 => []
  | number, side, count + 1 =>
    (number / 2, number, side) :: leaves (number + 1) (!side) count";

const RECORDED: &str = r#"fn read_anchor(value: &Value) -> Result<(&str, usize), ValidationError> {
    let anchor = object(value, "anchor")?;
    only_fields(anchor, &["block_id", "offset"], "anchor")?;
    Ok((
        non_empty_string(anchor.get("block_id"), "anchor block")?,
        offset(anchor.get("offset"), "anchor offset")?,
    ))
}

fn validate_figure(value: &Value) -> Result<(), ValidationError> {
    let data = object(value, "illustration")?;
    only_fields(data, &["placement", "anchor", "size"], "illustration")?;
    let anchor = object(required(data, "anchor")?, "anchor")?;
    only_fields(anchor, &["block_id", "offset"], "anchor")?;
    non_empty_string(anchor.get("block_id"), "anchor block")?;
    offset(anchor.get("offset"), "anchor offset")?;
    enum_string(
        data.get("placement"),
        "placement",
        &[
            "after-reference",
            "column-foot",
            "next-column",
            "inline-start",
            "inline-end",
        ],
    )?;
    validate_size(required(data, "size")?)
}
fn validate_columns(
    columns: &[Value],
    number: usize,
    lines: &[Value],
    cursor: &mut usize,
) -> Result<(), ValidationError> {
    let mut previous = None;
    for item in columns {
        let column = object(item, "column")?;
        only_fields(column, &["index", "lines"], "column")?;
        let (start, end) = range(required(column, "lines")?, "column lines")?;
        let index = offset(column.get("index"), "column index")?;
        if previous.is_some_and(|prior| prior >= index) || start != *cursor {
            return Err("columns must partition the lines in order".into());
        }
        for row in lines
            .get(start..end)
            .ok_or("column exceeds the line array")?
        {
            if offset(row.get("page"), "page")? != number
                || offset(row.get("column"), "column")? != index
            {
                return Err("line belongs to a different page or column".into());
            }
        }
        previous = Some(index);
        *cursor = end;
    }
    Ok(())
}

pub(crate) fn page_out_of_order(
    index: usize,
    next: usize,
    previous: Option<&str>,
    page: (usize, &str),
) -> bool {
    let (number, side) = page;
    number != next || index != next.div_euclid(2) || previous SIDE Some(side)
}

fn validate_spreads(spreads: &[Value], lines: &[Value]) -> Result<(), ValidationError> {
    let mut next = 1_usize;
    let mut cursor = 0_usize;
    let mut previous = None;
    for (index, item) in spreads.iter().enumerate() {
        let spread = object(item, "spread")?;
        only_fields(spread, &["index", "pages"], "spread")?;
        let pages = array(required(spread, "pages")?, "pages")?;
        if offset(spread.get("index"), "spread index")? != index || pages.is_empty() {
            return Err("invalid spread".into());
        }
        for leaf in pages {
            let page = object(leaf, "page")?;
            only_fields(
                page,
                &["number", "side", "columns", "running_head", "page_number"],
                "page",
            )?;
            let side = enum_string(page.get("side"), "side", &["left", "right"])?;
            let number = offset(page.get("number"), "page number")?;
            if page_out_of_order(index, next, previous, (number, side)) {
                return Err("invalid page progression".into());
            }
            let columns = array(required(page, "columns")?, "columns")?;
            validate_labels(page, columns.is_empty())?;
            validate_columns(columns, next, lines, &mut cursor)?;
            previous = Some(side);
            next = next.checked_add(1).ok_or("too many pages")?;
        }
    }
    if cursor != lines.len() {
        return Err("unplaced document line".into());
    }
    Ok(())
}

type Address = (usize, usize);

fn continuation(value: &Value) -> Result<Option<Address>, ValidationError> {
    if value.is_null() {
        return Ok(None);
    }
    offset_pair(value, "footnote continuation").map(Some)
}

struct Part<'a> {
    id: &'a str,
    mark: (&'a str, usize),
    at: Address,
    next: Option<Address>,
    end: usize,
}

#[derive(Clone, Copy)]
enum NoteChannel {
    Margin,
    End,
    Parallel,
}

#[derive(Default)]
struct Footnotes<'a> {
    note_kind: Option<&'static str>,
    marks: BTreeSet<(&'a str, usize)>,
    ids: BTreeSet<&'a str>,
    body: BTreeSet<&'a str>,
    last: Option<Part<'a>>,
    endnote: Option<Part<'a>>,
    parallel: Option<Part<'a>>,
    pending: BTreeSet<(usize, &'a str, usize)>,
}

impl<'a> Footnotes<'a> {
    fn body_line(&mut self, id: &'a str, line: &Value, at: Address) -> Result<(), ValidationError> {
        if self.ids.contains(id) || self.last.as_ref().is_some_and(|last| last.at == at) {
            return Err("invalid body line after a footnote".into());
        }
        if self.endnote.take().is_some_and(|part| part.next.is_some()) {
            return Err("interrupted endnote".into());
        }
        self.body.insert(id);
        let line = object(line, "body line")?;
        for item in array(required(line, "clusters")?, "body clusters")? {
            let cluster = object(item, "cluster placement")?;
            let (start, _) = range(required(cluster, "range")?, "cluster range")?;
            self.marks.insert((id, start));
            self.pending.remove(&(at.0, id, start));
        }
        Ok(())
    }

    fn verify_link(
        &mut self,
        part: &Part<'a>,
        (start, previous): (usize, Option<Address>),
        channel: NoteChannel,
    ) -> Result<(), ValidationError> {
        let prior = match channel {
            NoteChannel::End => &self.endnote,
            NoteChannel::Margin => &self.last,
            NoteChannel::Parallel => &self.parallel,
        };
        if let Some(last) = prior {
            if last.id == part.id {
                let moved = last.at MOVED part.at;
                if last.mark != part.mark
                    || last.end != start
                    || last.next != moved.then_some(part.at)
                    || previous != moved.then_some(last.at)
                {
                    return Err("inconsistent footnote continuation".into());
                }
                return Ok(());
            }
            if last.next.is_some() {
                return Err("missing footnote continuation".into());
            }
        }
        if start != 0
            || previous.is_some()
            || self.body.contains(part.id)
            || !self.ids.insert(part.id)
        {
            return Err("invalid note reference".into());
        }
        if !self.marks.contains(&part.mark) {
            if !matches!(channel, NoteChannel::Parallel) {
                return Err("missing note reference".into());
            }
            let page = part.at.0;
            let next = facing_page(page)?;
            self.pending.insert((next, part.mark.0, part.mark.1));
        }
        Ok(())
    }

    fn unruled_note(
        &mut self,
        row: &'a Map<String, Value>,
        (id, at): (&'a str, Address),
        parallel: bool,
    ) -> Result<(), ValidationError> {
        if row.contains_key("footnote")
            || row.contains_key("sidenote")
            || (parallel && row.contains_key("endnote"))
            || (!parallel && self.last.as_ref().is_some_and(|part| part.at == at))
        {
            return Err("conflicting note roles".into());
        }
        let kind = if parallel { "parallel_note" } else { "endnote" };
        positive_i32(row.get("measure"), "note measure")?;
        let fields = object(required(row, kind)?, kind)?;
        only_fields(fields, &["anchor", "previous", "next"], kind)?;
        let mark = read_anchor(required(fields, "anchor")?)?;
        let line = object(required(row, "line")?, "note line")?;
        if parallel {
            positive_i32(line.get("block_extent"), "parallel note depth")?;
        }
        let (start, end) = range(required(line, "range")?, "note range")?;
        let next = continuation(required(fields, "next")?)?;
        let previous = continuation(required(fields, "previous")?)?;
        let part = Part {
            id,
            mark,
            at,
            next,
            end,
        };
        if parallel {
            self.verify_link(&part, (start, previous), NoteChannel::Parallel)?;
            self.parallel = Some(part);
        } else {
            self.verify_link(&part, (start, previous), NoteChannel::End)?;
            self.endnote = Some(part);
        }
        Ok(())
    }

    fn record(&mut self, row: &'a Map<String, Value>) -> Result<(), ValidationError> {
        let at = (
            offset(row.get("page"), "page")?,
            offset(row.get("column"), "column")?,
        );
        let id = non_empty_string(row.get("block_id"), "block id")?;
        if row.contains_key("illustration") || row.contains_key("table") {
            return Ok(());
        }
        let line = required(row, "line")?;
        if row.contains_key("parallel_note") {
            return self.unruled_note(row, (id, at), true);
        }
        if self.parallel.as_ref().is_some_and(|part| part.at == at) {
            return Err("text after a parallel note in the same column".into());
        }
        if row.contains_key("endnote") {
            return self.unruled_note(row, (id, at), false);
        }
        let side = row.contains_key("sidenote");
        let kind = if side { "sidenote" } else { "footnote" };
        let Some(data) = row.get(kind) else {
            return self.body_line(id, line, at);
        };
        if (side && row.contains_key("footnote"))
            || self
                .note_kind
                .replace(kind)
                .is_some_and(|previous| previous MIXED kind)
        {
            return Err("mixed footnotes and sidenotes".into());
        }
        let fields = object(data, "footnote")?;
        only_fields(fields, &["anchor", "previous", "next", "rule"], "footnote")?;
        let anchor = object(required(fields, "anchor")?, "anchor")?;
        only_fields(anchor, &["block_id", "offset"], "anchor")?;
        let mark = (
            non_empty_string(anchor.get("block_id"), "anchor block")?,
            offset(anchor.get("offset"), "anchor offset")?,
        );
        let (start, end) = range(
            required(object(line, "footnote line")?, "range")?,
            "footnote range",
        )?;
        let first = self.last.as_ref().is_none_or(|last| last.at != at);
        let edge = if side {
            let x = non_negative_i32(row.get("x"), "x")?;
            let depth = positive_i32(line.get("block_extent"), "sidenote depth")?;
            x.checked_add(depth).ok_or("invalid sidenote position")?
        } else {
            non_negative_i32(row.get("y"), "y")?
        };
        validate_separator(required(fields, "rule")?, (edge, side), first)?;
        let next = continuation(required(fields, "next")?)?;
        let part = Part {
            id,
            mark,
            at,
            next,
            end,
        };
        self.verify_link(
            &part,
            (start, continuation(required(fields, "previous")?)?),
            NoteChannel::Margin,
        )?;
        self.last = Some(part);
        Ok(())
    }
}

fn validate_footnotes(lines: &[Value]) -> Result<(), ValidationError> {
    if lines.iter().any(|row| {
        row.get("footnote").is_some()
            || row.get("sidenote").is_some()
            || row.get("endnote").is_some()
            || row.get("parallel_note").is_some()
    }) {
        let mut notes = Footnotes::default();
        for row in lines {
            notes.record(object(row, "document line")?)?;
        }
        if notes.endnote.is_some_and(|part| part.next.is_some()) {
            return Err("dangling endnote continuation".into());
        }
        if notes.last.is_some_and(|part| part.next.is_some()) {
            return Err("dangling footnote continuation".into());
        }
        if !notes.pending.is_empty() || notes.parallel.is_some_and(|part| part.next.is_some()) {
            return Err("missing parallel note reference or continuation".into());
        }
    }
    Ok(())
}"#;

fn recorded_settings(model: &Definitions, production: &str) -> Result<(), Error> {
    for (operator, bound) in [(">=", "≥"), (">", ">")] {
        let source = EXPECTED_GRID.replace("LIMIT", operator);
        for grid in ["!=", "=="] {
            if model
                .primitives(production, &source.replace("GRID", grid))
                .is_ok()
            {
                return model.check(&SAVED_DOCUMENT.replace("LIMIT", bound).replace("GRID", grid));
            }
        }
    }
    Err(Error::Unsupported(
        "the requested grid and recorded column limits",
    ))
}

const SAVED_DOCUMENT: &str = r#"def insidePage (count index : Nat) : Bool := !decide (index LIMIT count)

def recordedGrid (shape : Bool) (requested recorded : Option (Option GridSize)) : Bool :=
  if !shape then false
  else match requested with
  | none => true
  | some actual =>
    match recorded with
    | none => true
    | some dimensions => if actual GRID dimensions then false else true

def savedColumnIndex (row : JsonDatum) : Nat :=
  noteNumber "column" row

def haskellColumn (n count : Int) : Bool :=
  decide (n < count)

def ocamlColumn (n count : Int) : Bool :=
  decide (n < count)

def racketColumn (n count : Nat) : Bool :=
  decide (n < count)

def fitsSavedPage (reader : SavedReader) (count : Fin 2147483648) (row : JsonDatum) : Bool :=
  match noteField "column" row with
  | .number n =>
    match reader with
    | .rust => savedMeasure .rust .extent (.number n) && insidePage count.val n.toNat
    | .ocaml => ocamlColumn n (count.val : Int)
    | .haskell => decide (n ≥ 0) && haskellColumn n (count.val : Int)
    | .racket => savedOrdinal (.number n) && racketColumn n.toNat count.val
    | .spec => decide (0 ≤ n ∧ n.toNat < count.val)
  | _ => false

def gridRequest : RequestedGrid → Option (Option GridSize)
  | .invalid => none
  | .continuous => some none
  | .page size _ => some (some size)

def gridMatches (reader : SavedReader) (page : RequestedGrid) (shown : Option GridSize) : Bool :=
  match reader with
  | .rust => recordedGrid true (gridRequest page) (some shown)
  | .spec => (gridRequest page).all fun wanted => wanted == shown
  | _ =>
    match page with
    | .invalid => true
    | .continuous => shown.isNone
    | .page size _ => shown == some size

def rowsFit (reader : SavedReader) (page : RequestedGrid) (lines : List JsonDatum) : Bool :=
  match page with
  | .page _ columns => lines.all (fitsSavedPage reader columns)
  | _ => true

def savedGrid (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("width",savedMeasure reader .dimension),("height",savedMeasure reader .dimension),
    ("line_extent",savedMeasure reader .dimension)]

def shownSize (grid : JsonDatum) : GridSize :=
  (noteNumber "width" grid,noteNumber "height" grid,noteNumber "line_extent" grid)

def pagedRecord (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader [("grid",savedGrid reader),("lines",savedArray),("spreads",savedArray),
    ("diagnostics",savedItems (savedBlockDiagnostic reader))] value

def savedPaged (reader : SavedReader) (page : RequestedGrid) (value : JsonDatum) : Bool :=
  let grid := noteField "grid" value
  pagedRecord reader value &&
    match noteField "spreads" value, noteField "lines" value with
    | .array leaves, .array lines =>
      savedPartition reader leaves lines && savedRows reader lines &&
      rowsFit reader page lines && gridMatches reader page (some (shownSize grid))
    | _, _ => false

def savedDocument (reader : SavedReader) (page : RequestedGrid) (value : JsonDatum) : Bool :=
  if hasRefusal value then savedDocumentRefusal reader value
  else if savedNull (noteField "grid" value) then
    savedContinuous reader value && gridMatches reader page none
  else savedPaged reader page value"#;

const EXPECTED_GRID: &str = r#"pub(crate) fn expected_grid(
    grid: Option<PageSettings>,
    expected: &Value,
) -> Result<(), ValidationError> {
    if let Some(dimensions) = expected.get("grid") {
        if let Some(((page, _, _), rows)) = grid.zip(expected.get("lines").and_then(Value::as_array))
        {
            let columns = page.metrics.body.counts.columns;
            for row in rows {
                if non_negative_i32(row.get("column"), "column")? LIMIT columns {
                    return Err("column outside the page grid".into());
                }
            }
        }
        let actual = grid.map(|(page, mode, _)| {
            let inline = page.metrics.size.inline;
            let block = page.metrics.size.block;
            let (width, height) = match mode {
                crate::protocol::WritingMode::HorizontalTb => (inline, block),
                crate::protocol::WritingMode::VerticalRl => (block, inline),
            };
            serde_json::json!({"width":width, "height":height, "line_extent":page.metrics.line_extent})
        });
        if actual.as_ref().unwrap_or(&Value::Null) GRID dimensions {
            return Err("the expected grid differs from the request".into());
        }
    }
    Ok(())
}"#;

fn recorded_notes(model: &Definitions, production: &str) -> Result<(), Error> {
    for operator in ["!", ""] {
        let source = SEPARATOR.replace("NEGATE", operator);
        for parity in ["!=", "=="] {
            if model
                .primitives(production, &source.replace("PARITY", parity))
                .is_ok()
            {
                let selected = SAVED_NOTES.replace("NEGATE", operator);
                return model.check(&selected.replace("PARITY", parity));
            }
        }
    }
    Err(Error::Unsupported("the first separator in a note column"))
}

const SAVED_NOTES: &str = r#"def noteMember (name : String) : JsonDatum → Option JsonDatum
  | .object fields => memberValue name fields
  | _ => none

def noteField (name : String) (value : JsonDatum) : JsonDatum :=
  (noteMember name value).getD .null

def noteNumber (name : String) (value : JsonDatum) : Nat :=
  (readOrdinal (noteMember name value)).getD 0

def rustRepeatedSeparator (first : Bool) : Bool :=
  NEGATEfirst

def haskellSeparator (first : Bool) : Bool :=
  first

def ocamlSeparator (first : Bool) : Bool :=
  first

def racketSeparator (first : Bool) : Bool :=
  first

def requiresSeparator (reader : SavedReader) (first : Bool) : Bool :=
  match reader with
  | .rust => !rustRepeatedSeparator first
  | .racket => racketSeparator first
  | .ocaml => ocamlSeparator first
  | .haskell => haskellSeparator first
  | _ => first

def separatorCheck (reader : SavedReader) (side : Bool) (edge x y width : Nat) : Bool :=
  match reader with
  | .rust =>
    if side then !(decide (x < edge) || decide (2147483647 < x + width))
    else !(decide (2147483647 < y + width) || decide (edge < y + width))
  | .ocaml =>
    if side then decide (x ≥ edge) && decide (x + width ≤ 2147483647)
    else decide (edge ≥ y + width)
  | _ =>
    if side then decide (edge ≤ x) && decide (x + width ≤ 2147483647)
    else decide (y + width ≤ edge)

def savedSeparator (reader : SavedReader) (first side : Bool) (edge : Nat) (value : JsonDatum) : Bool :=
  if requiresSeparator reader first then
    savedRecord reader
      [("x",savedMeasure reader .extent),("y",savedMeasure reader .extent),
       ("length",savedMeasure reader .dimension),("thickness",savedMeasure reader .dimension)] value &&
    separatorCheck reader side edge (noteNumber "x" value) (noteNumber "y" value) (noteNumber "thickness" value)
  else savedNull value

def hasParallelNote (row : JsonDatum) : Bool :=
  savedPresent "parallel_note" row

def hasSavedNote (row : JsonDatum) : Bool :=
  hasParallelNote row || (savedPresent "endnote" row || savedPresent "sidenote" row || savedPresent "footnote" row)

def attachedNote (row : JsonDatum) : List (String × SavedCheck) :=
  if hasSavedNote row then
    let name := if hasParallelNote row then "parallel_note" else
      if savedPresent "endnote" row then "endnote" else noteLabel (savedPresent "sidenote" row)
    [(name,fun _ => true)]
  else []

def textFields (reader : SavedReader) (row : JsonDatum) : List (String × SavedCheck) :=
  let width := if savedPresent "measure" row then [("measure",savedMeasure reader .dimension)] else []
  let extra := if savedPresent "interlinear_before" row then
    [("interlinear_before",savedMeasure reader .dimension)] else []
  [("line",savedLine reader)] ++ savedPosition reader ++ width ++ extra ++ attachedNote row

def savedTextRow (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader (textFields reader value) value

def emptyNotes : SavedNotes := ⟨⟨[],[],[]⟩,none,none,none,none,[]⟩

def notesClosed (state : SavedNotes) : Bool :=
  state.ending.all (fun part => part.next.isNone) && state.margin.all (fun part => part.next.isNone) &&
    state.parallel.all (fun part => part.next.isNone) && state.pending.isEmpty

def noteLocation (row : JsonDatum) : Nat × Nat :=
  (noteNumber "page" row,noteNumber "column" row)

def notePair : JsonDatum → Option (Nat × Nat)
  | .array [.number a,.number b] => some (a.toNat,b.toNat)
  | _ => none

def noteInterval (item : JsonDatum) : Nat × Nat :=
  (notePair (noteField "range" item)).getD (0,0)

def noteName (value : JsonDatum) : String :=
  (noteMember "block_id" value >>= ruleString).getD ""

def savedClusterStarts (name : String) (line : JsonDatum) : List (String × Nat) :=
  match noteField "clusters" line with
  | .array clusters => clusters.map fun cell => (name,(noteInterval cell).1)
  | _ => []

def rustUnpaired (page : Nat) : Bool := page % 2 PARITY 0

def facingMark (reader : SavedReader) (page : Nat) : Bool :=
  match reader with
  | .rust => !rustUnpaired page
  | .haskell | .ocaml => page % 2 == 0
  | .racket => decide (2 ∣ page)
  | .spec => decide ((page + 1) / 2 = page / 2)

def pendingMarks (reader : SavedReader) (pending : List (Nat × String × Nat))
    (page : Nat) (marks : List (String × Nat)) : List (Nat × String × Nat) :=
  let found := marks.map fun mark => (page,mark)
  match reader with
  | .rust | .ocaml | .racket => found.foldl (fun rest due => rest.filter (fun item => !(item == due))) pending
  | .haskell | .spec => pending.filter fun item => !(found.contains item)

def bodyOpen (state : SavedNotes) (row : JsonDatum) : Bool :=
  state.margin.all (fun prior => prior.address != noteLocation row)

def bodyStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  let name := noteName row
  if state.seen.notes.contains name || !bodyOpen state row || state.ending.any (fun part => part.next.isSome)
  then none
  else
    let marks := savedClusterStarts name (noteField "line" row)
    let seen := { state.seen with body := name :: state.seen.body, marks := marks ++ state.seen.marks }
    let pending := pendingMarks reader state.pending (noteLocation row).1 marks
    some { state with seen := seen, ending := none, pending := pending }

def noteFields (reader : SavedReader) (ending : Bool) (check : SavedCheck) : SavedCheck :=
  let members := [("anchor",savedMark reader),("previous",savedLink reader),("next",savedLink reader)]
  savedRecord reader (if ending then members else ("rule",check) :: members)

def marginFields (reader : SavedReader) (first side : Bool) (row note : JsonDatum) : Bool :=
  let x := noteNumber "x" row
  let depth := noteNumber "block_extent" (noteField "line" row)
  let edge := if side then x + depth else noteNumber "y" row
  if edge ≤ 2147483647 then
    (!side || recordedSideEdge 2147483647 x depth) &&
      noteFields reader false (savedSeparator reader first side edge) note
  else false

def hasSavedObject (row : JsonDatum) : Bool :=
  savedPresent "illustration" row || savedPresent "table" row

def noteStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  let ending := savedPresent "endnote" row
  let side := savedPresent "sidenote" row
  let prior := if ending then state.ending else state.margin
  let note := noteField (if ending then "endnote" else noteLabel side) row
  let here := noteLocation row
  let moved := prior.all (fun last => last.address != here)
  let fields := if ending then
      savedPresent "measure" row && bodyOpen state row && noteFields reader true savedNull note
    else state.side.all (fun previous => previous == side) && marginFields reader moved side row note
  let range := noteInterval (noteField "line" row)
  let mark := noteField "anchor" note
  let before := notePair (noteField "previous" note)
  let after := notePair (noteField "next" note)
  let piece : NotePart := ⟨noteName row,(noteName mark,noteNumber "offset" mark),range.2,here,after⟩
  if fields && checkNoteLink ending state.ending state.margin piece range.1 before state.seen then
    let names := if state.seen.notes.contains piece.name then state.seen.notes else piece.name :: state.seen.notes
    let seen := { state.seen with notes := names }
    let margin := if ending then state.margin else some piece
    let tail := if ending then some piece else state.ending
    some ⟨seen,margin,tail,if ending then state.side else some side,state.parallel,state.pending⟩
  else none

def parallelStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  let note := noteField "parallel_note" row
  let mark := noteField "anchor" note
  let here := noteLocation row
  let line := noteField "line" row
  let range := noteInterval line
  let before := notePair (noteField "previous" note)
  let after := notePair (noteField "next" note)
  let piece : NotePart := ⟨noteName row,(noteName mark,noteNumber "offset" mark),range.2,here,after⟩
  let known := state.seen.marks.contains piece.anchor
  let repeated := state.parallel.any (fun last => last.name == piece.name)
  let defer := !(known || repeated)
  let source := { state.seen with marks := piece.anchor :: state.seen.marks }
  let fields := savedPresent "measure" row && savedMeasure reader .dimension (noteField "block_extent" line) &&
    noteFields reader true savedNull note
  if fields && (!defer || facingMark reader here.1) &&
      checkNoteLink true state.parallel none piece range.1 before source then
    let names := if repeated then state.seen.notes else piece.name :: state.seen.notes
    let pending := if defer then (here.1 + 1,piece.anchor) :: state.pending else state.pending
    some { state with seen := { state.seen with notes := names }, parallel := some piece, pending := pending }
  else none

def savedStep (reader : SavedReader) (state : SavedNotes) (row : JsonDatum) : Option SavedNotes :=
  if hasSavedObject row then some state
  else if hasParallelNote row then parallelStep reader state row
  else if state.parallel.any (fun prior => prior.address == noteLocation row) then none
  else if hasSavedNote row then noteStep reader state row
  else bodyStep reader state row

def savedRowFold (reader : SavedReader) (state : SavedNotes) : List JsonDatum → Option SavedNotes
  | [] => some state
  | row :: rows => savedStep reader state row >>= fun next => savedRowFold reader next rows

def savedRowShape (reader : SavedReader) (row : JsonDatum) : Bool :=
  if hasSavedObject row then savedObjectRow reader row else savedTextRow reader row

def savedRows (reader : SavedReader) (rows : List JsonDatum) : Bool :=
  let pass := (savedRowFold reader emptyNotes rows).any notesClosed
  let shape := rows.all (savedRowShape reader)
  match reader with
  | .rust => (if rows.any hasSavedNote then pass else true) && shape
  | _ => shape && pass"#;

const SEPARATOR: &str = r#"fn facing_page(page: usize) -> Result<usize, ValidationError> {
    if page.rem_euclid(2) PARITY 0 {
        return Err("a parallel note cannot precede its reference spread".into());
    }
    page.checked_add(1)
        .ok_or_else(|| "missing facing page".into())
}

fn validate_separator(
    value: &Value,
    (top, side): (i32, bool),
    first: bool,
) -> Result<(), ValidationError> {
    if NEGATEfirst {
        return if value.is_null() {
            Ok(())
        } else {
            Err("repeated footnote separator".into())
        };
    }
    let rule = object(value, "footnote separator")?;
    only_fields(
        rule,
        &["x", "y", "length", "thickness"],
        "footnote separator",
    )?;
    let x = non_negative_i32(rule.get("x"), "separator x")?;
    positive_i32(rule.get("length"), "separator length")?;
    let y = non_negative_i32(rule.get("y"), "separator y")?;
    let thickness = positive_i32(rule.get("thickness"), "separator thickness")?;
    if side {
        if x < top || x.checked_add(thickness).is_none() {
            return Err("sidenote separator overlaps the note".into());
        }
    } else if y.checked_add(thickness).is_none_or(|edge| edge > top) {
        return Err("footnote separator overlaps the note".into());
    }
    Ok(())
}"#;

fn recorded_objects(model: &Definitions, production: &str) -> Result<(), Error> {
    for operator in ["!", ""] {
        if model
            .primitives(production, &TABLE_FRAGMENT.replace("NEGATE", operator))
            .is_ok()
        {
            return model.check(&SAVED_OBJECTS.replace("NEGATE", operator));
        }
    }
    Err(Error::Unsupported("the leading rule of a table fragment"))
}

const SAVED_OBJECTS: &str = r#"def savedMark (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("block_id",hasRuleText),("offset",savedOrdinal)]

def savedLink (reader : SavedReader) : SavedCheck
  | .null => true
  | .array [a,b] =>
    match reader with
    | .ocaml => match a,b with
      | .number page,.number column => decide (page ≥ 0) && decide (column ≥ 0)
      | _,_ => false
    | .racket => savedOrdinal a && savedOrdinal b && (savedOrdinal a && savedOrdinal b)
    | _ => savedOrdinal a && savedOrdinal b
  | _ => false

def savedFlag : SavedCheck
  | .truth _ => true
  | _ => false

def rustMissingRule (leading : Bool) : Bool :=
  NEGATEleading

def haskellRule (leading : Bool) : Bool :=
  leading

def ocamlRule (leading : Bool) : Bool :=
  leading

def racketRule (leading : Bool) : Bool :=
  leading

def leadingRule (reader : SavedReader) (leading : Bool) : Bool :=
  match reader with
  | .rust => !rustMissingRule leading
  | .racket => racketRule leading
  | .ocaml => ocamlRule leading
  | .haskell => haskellRule leading
  | _ => leading

def firstFragment (reader : SavedReader) (first : Bool) (a : Int) : Bool :=
  match reader with
  | .rust => !(decide (a = 0) != first)
  | .haskell | .ocaml => decide (a > 0) == !first
  | .racket => first == decide (a = 0)
  | .spec => decide (a = 0) == first

def trailingRule (reader : SavedReader) (last flag : Bool) : Bool :=
  match reader with
  | .rust => !(last && !flag)
  | .haskell => if last then flag else true
  | _ => !last || flag

def tableFlags (reader : SavedReader) (first last caption leading trailing : Bool) (start : Int) : Bool :=
  let allowed := match reader with
    | .rust => !(decide (start > 0) && caption)
    | .haskell => if !first then !caption else true
    | _ => first || !caption
  firstFragment reader first start && allowed && leadingRule reader leading && trailingRule reader last trailing

def linkedRules (reader : SavedReader) : SavedCheck
  | .object fields =>
    let first := ((memberValue "previous" fields).map savedNull).getD false
    let last := ((memberValue "next" fields).map savedNull).getD false
    match memberValue "rows" fields, memberValue "caption" fields,
      memberValue "leading_rule" fields, memberValue "trailing_rule" fields with
    | some (.array [.number start,_]),some (.truth caption),some (.truth leading),some (.truth trailing) =>
      if 0 ≤ start then tableFlags reader first last caption leading trailing start else false
    | _,_,_,_ => false
  | _ => false

def savedTable (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader [("anchor",savedMark reader),("size",savedSize reader),
    ("rows",savedRange reader .run),("previous",savedLink reader),("next",savedLink reader),
    ("caption",savedFlag),("header",savedFlag),("leading_rule",savedFlag),("trailing_rule",savedFlag)]
    value && linkedRules reader value

def savedPicture (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("anchor",savedMark reader),("size",savedSize reader),
    ("placement",savedChoice ["after-reference","column-foot","next-column","inline-start","inline-end"])]

def savedPosition (reader : SavedReader) : List (String × SavedCheck) :=
  [("block_id",hasRuleText),("page",savedOrdinal),("column",savedOrdinal),
   ("x",savedMeasure reader .extent),("y",savedMeasure reader .extent)]

def savedPresent (name : String) : SavedCheck
  | .object fields => (memberValue name fields).isSome
  | _ => false

def savedObjectRow (reader : SavedReader) (value : JsonDatum) : Bool :=
  let table := savedRecord reader (("table",savedTable reader) :: savedPosition reader) value
  let picture := savedRecord reader (("illustration",savedPicture reader) :: savedPosition reader) value
  match reader with
  | .haskell | .racket => if savedPresent "illustration" value then picture else table
  | .rust | .ocaml => if savedPresent "table" value then table else picture
  | .spec => table || picture"#;

const TABLE_FRAGMENT: &str = r#"fn validate_table(value: &Value) -> Result<(), ValidationError> {
    let data = object(value, "table")?;
    only_fields(
        data,
        &[
            "anchor",
            "size",
            "caption",
            "header",
            "rows",
            "previous",
            "next",
            "leading_rule",
            "trailing_rule",
        ],
        "table",
    )?;
    read_anchor(required(data, "anchor")?)?;
    validate_size(required(data, "size")?)?;
    let (start, _) = range(required(data, "rows")?, "table rows")?;
    let previous = continuation(required(data, "previous")?)?;
    let next = continuation(required(data, "next")?)?;
    let flag = |name: &str| -> Result<bool, ValidationError> {
        required(data, name)?
            .as_bool()
            .ok_or_else(|| "table flag must be boolean".into())
    };
    let caption = flag("caption")?;
    flag("header")?;
    let trailing = flag("trailing_rule")?;
    if (start == 0) != previous.is_none()
        || (start > 0 && caption)
        || NEGATEflag("leading_rule")?
        || (next.is_none() && !trailing)
    {
        return Err("inconsistent table fragment".into());
    }
    Ok(())
}"#;

fn page_partition(model: &Definitions, production: &str) -> Result<(), Error> {
    for operator in ["", "!"] {
        if model
            .primitives(production, &PAGE_LABELS.replace("NEGATE", operator))
            .is_ok()
        {
            return model.check(&SAVED_PARTITION.replace("NEGATE", operator));
        }
    }
    Err(Error::Unsupported("labels on a blank page"))
}

const SAVED_PARTITION: &str = r#"def takeListedRows : Nat → SavedCheck → List JsonDatum → Option (List JsonDatum)
  | 0, _, rows => some rows
  | _ + 1, _, [] => none
  | count + 1, accepts, row :: rest =>
    if accepts row then takeListedRows count accepts rest else none

def consumeRows (reader : SavedReader) (count : Nat) (accepts : SavedCheck)
    (rows : List JsonDatum) : Option (List JsonDatum) :=
  match reader with
  | .rust => if count > rows.length then none
    else if (rows.take count).all accepts then some (rows.drop count) else none
  | .haskell => if (rows.take count).length == count && (rows.take count).all accepts
    then some (rows.drop count) else none
  | .ocaml => takeListedRows count accepts rows
  | .racket => if count ≤ rows.length ∧ ∀ row ∈ rows.take count, accepts row = true
    then some (rows.drop count) else none
  | .spec => if count ≤ rows.length ∧ (rows.take count).all accepts = true
    then some (rows.drop count) else none

def readOrdinal : Option JsonDatum → Option Nat
  | some (.number n) => if 0 ≤ n then some n.toNat else none
  | _ => none

def recordedAddress (number column : Nat) : SavedCheck
  | .object fields =>
    readOrdinal (memberValue "page" fields) == some number &&
    readOrdinal (memberValue "column" fields) == some column
  | _ => false

def columnProgress (reader : SavedReader) (previous : Option Nat) (index cursor start : Nat) : Bool :=
  match reader with
  | .rust => occupiedColumn previous index cursor start
  | .ocaml => decide (Int.ofNat index > (previous.map Int.ofNat).getD (-1)) && start == cursor
  | _ => decide ((previous.map Nat.succ).getD 0 ≤ index) && cursor == start

def columnShape (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("index",savedOrdinal),("lines",savedRange reader .run)]

def savedColumn (reader : SavedReader) (page : Nat) (state : ColumnCursor)
    (value : JsonDatum) : Option ColumnCursor := do
  let .object fields := value | none
  guard (columnShape reader value)
  let (previous,cursor,rows) := state
  let index ← readOrdinal (memberValue "index" fields)
  let some (.array [.number a,.number b]) := memberValue "lines" fields | none
  guard (columnProgress reader previous index cursor a.toNat)
  let remaining ← consumeRows reader (b.toNat - a.toNat) (recordedAddress page index) rows
  return (some index,b.toNat,remaining)

def rustBlankPage (blank : Bool) : Bool :=
  NEGATEblank

def haskellPrinted (blank : Bool) : Bool :=
  !blank

def ocamlPrinted (blank : Bool) : Bool :=
  !blank

def racketPrinted (blank : Bool) : Bool :=
  !blank

def printablePage (reader : SavedReader) (blank : Bool) : Bool :=
  match reader with
  | .rust => !rustBlankPage blank
  | .racket => racketPrinted blank
  | .ocaml => ocamlPrinted blank
  | .haskell => haskellPrinted blank
  | _ => !blank

def savedLabel (reader : SavedReader) (blank : Bool) : SavedCheck :=
  if printablePage reader blank then
    savedRecord reader [("text",hasRuleText),("size",savedSize reader),
      ("writing_mode",savedChoice ["horizontal-tb","vertical-rl"]),
      ("x",savedMeasure reader .coordinate),("y",savedMeasure reader .coordinate)]
  else fun _ => false

def optionalCheck (key : String) (accepts : SavedCheck) (fields : List (List Char × JsonDatum)) :
    List (String × SavedCheck) :=
  if (memberValue key fields).isSome then [(key,accepts)] else []

def pageLabels (reader : SavedReader) (blank : Bool) (fields : List (List Char × JsonDatum)) :
    List (String × SavedCheck) :=
  optionalCheck "running_head" (savedLabel reader blank) fields ++
  optionalCheck "page_number" (savedLabel reader blank) fields

def savedArray : SavedCheck
  | .array _ => true
  | _ => false

def readSide : Option JsonDatum → Option Bool
  | some (.text name) =>
    if String.ofList name == "left" then some false
    else if String.ofList name == "right" then some true
    else none
  | _ => none

def pageShape (reader : SavedReader) (columns : List JsonDatum)
    (fields : List (List Char × JsonDatum)) : Bool :=
  let labels := pageLabels reader columns.isEmpty fields
  savedRecord reader ([("number",savedOrdinal),("side",savedChoice ["left","right"]),
    ("columns",savedArray)] ++ labels) (.object fields)

def pageProgress (reader : SavedReader) (spread number : Nat) (prior : Option Bool)
    (actual : Nat) (side : Bool) : Bool :=
  match reader with
  | .rust => !pageOutOfOrder spread number prior (actual,side)
  | _ => actual == number && number / 2 == spread && some side != prior

def savedPage (reader : SavedReader) (spread : Nat) (state : PageCursor)
    (value : JsonDatum) : Option PageCursor := do
  let .object fields := value | none
  let some (.array columns) := memberValue "columns" fields | none
  guard (pageShape reader columns fields)
  let (number,prior,cursor,rows) := state
  let side ← readSide (memberValue "side" fields)
  let actual ← readOrdinal (memberValue "number" fields)
  guard (pageProgress reader spread number prior actual side)
  let (_,finish,remaining) ← columns.foldlM (savedColumn reader number) (none,cursor,rows)
  return (number + 1,some side,finish,remaining)

def spreadShape (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("index",savedOrdinal),("pages",savedArray)]

def savedSpread (reader : SavedReader) (state : PageCursor)
    (entry : Nat × JsonDatum) : Option PageCursor := do
  let (index,value) := entry
  let .object fields := value | none
  guard (spreadShape reader value)
  let spread ← readOrdinal (memberValue "index" fields)
  let some (.array pages) := memberValue "pages" fields | none
  guard (spread == index && !pages.isEmpty)
  pages.foldlM (savedPage reader spread) state

def savedPartition (reader : SavedReader) (spreads rows : List JsonDatum) : Bool :=
  match spreads.zipIdx.map Prod.swap |>.foldlM (savedSpread reader) (1,none,0,rows) with
  | some (_,_,_,remaining) => remaining.isEmpty
  | none => false"#;

const PAGE_LABELS: &str = r#"fn validate_labels(page: &Map<String, Value>, blank: bool) -> Result<(), ValidationError> {
    for name in ["running_head", "page_number"] {
        if let Some(value) = page.get(name) {
            if NEGATEblank {
                return Err("a blank page cannot carry labels".into());
            }
            let label = object(value, name)?;
            only_fields(label, &["text", "size", "writing_mode", "x", "y"], name)?;
            non_empty_string(label.get("text"), name)?;
            validate_size(required(label, "size")?)?;
            input_writing_mode(label.get("writing_mode"))?;
            i32_value(label.get("x"), "label x")?;
            i32_value(label.get("y"), "label y")?;
        }
    }
    Ok(())
}"#;

fn continuous_result(model: &Definitions, production: &str) -> Result<(), Error> {
    for operator in ["!", ""] {
        if model
            .primitives(production, &DOCUMENT_ROWS.replace("NEGATE", operator))
            .is_ok()
        {
            return model.check(&CONTINUOUS_RESULT.replace("NEGATE", operator));
        }
    }
    Err(Error::Unsupported("continuous document rows"))
}

const CONTINUOUS_RESULT: &str = r#"def rustUnexpectedSpreads (empty : Bool) : Bool :=
  NEGATEempty

def haskellNoSpreads (empty : Bool) : Bool :=
  empty

def ocamlNoSpreads (empty : Bool) : Bool :=
  empty

def racketNoSpreads (empty : Bool) : Bool :=
  empty

def emptySpreads (reader : SavedReader) (empty : Bool) : Bool :=
  match reader with
  | .rust => !rustUnexpectedSpreads empty
  | .racket => racketNoSpreads empty
  | .ocaml => ocamlNoSpreads empty
  | .haskell => haskellNoSpreads empty
  | _ => empty

def savedSpreads (reader : SavedReader) : SavedCheck
  | .array items => emptySpreads reader items.isEmpty
  | _ => false

def savedBlockLine (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("block_id",hasRuleText),("line",savedLine reader)]

def savedBlockDiagnostic (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("block_id",hasRuleText),("diagnostic",savedDiagnostic reader)]

def savedContinuous (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("grid",savedNull),("lines",savedItems (savedBlockLine reader)),
    ("spreads",savedSpreads reader),("diagnostics",savedItems (savedBlockDiagnostic reader))]"#;

const DOCUMENT_ROWS: &str = r#"fn validate_document_rows(
    response: &Map<String, Value>,
    paginated: bool,
) -> Result<(), ValidationError> {
    let spreads = array(required(response, "spreads")?, "spreads")?;
    let lines = array(required(response, "lines")?, "lines")?;
    if paginated {
        validate_spreads(spreads, lines)?;
        validate_footnotes(lines)?;
    } else if NEGATEspreads.is_empty() {
        return Err("continuous layout contains pages".into());
    }
    for item in lines {
        let row = object(item, "document line")?;
        if paginated {
            if let Some(table) = row.get("table") {
                only_fields(
                    row,
                    &["block_id", "table", "page", "column", "x", "y"],
                    "table row",
                )?;
                non_empty_string(row.get("block_id"), "table id")?;
                non_negative_i32(row.get("x"), "x")?;
                non_negative_i32(row.get("y"), "y")?;
                validate_table(table)?;
                continue;
            }
            if let Some(figure) = row.get("illustration") {
                only_fields(
                    row,
                    &["block_id", "illustration", "page", "column", "x", "y"],
                    "illustration row",
                )?;
                non_empty_string(row.get("block_id"), "illustration id")?;
                non_negative_i32(row.get("x"), "x")?;
                non_negative_i32(row.get("y"), "y")?;
                validate_figure(figure)?;
                continue;
            }
            if let Some(width) = row.get("measure") {
                positive_i32(Some(width), "measure")?;
            }
            if let Some(before) = row.get("interlinear_before") {
                positive_i32(Some(before), "interlinear_before")?;
            }
            only_fields(
                row,
                &[
                    "block_id",
                    "line",
                    "page",
                    "column",
                    "x",
                    "y",
                    "footnote",
                    "sidenote",
                    "endnote",
                    "parallel_note",
                    "measure",
                    "interlinear_before",
                ],
                "document line",
            )?;
            non_negative_i32(row.get("x"), "x")?;
            non_negative_i32(row.get("y"), "y")?;
        } else {
            only_fields(row, &["block_id", "line"], "document line")?;
        }
        non_empty_string(row.get("block_id"), "block id")?;
        validate_line(required(row, "line")?)?;
    }
    Ok(())
}"#;

fn document_outcome(model: &Definitions, production: &str) -> Result<(), Error> {
    for operator in ["!=", "=="] {
        if model
            .primitives(production, &DOCUMENT_RESPONSE.replace("HEADING", operator))
            .is_ok()
        {
            return model.check(&DOCUMENT_REFUSAL.replace("HEADING", operator));
        }
    }
    Err(Error::Unsupported("document refusal range"))
}

const DOCUMENT_REFUSAL: &str = r#"def refusalClass : Option JsonDatum → RefusalClass
  | some (.text chars) =>
    match String.ofList chars with
    | "input.break-inside-construct" => .construct
    | "compose.transition-limit" | "compose.construct-limit" | "compose.tab-stop-limit" | "layout.heading-does-not-fit" => .heading
    | "layout.footnote-does-not-fit" | "layout.sidenote-does-not-fit"
    | "layout.line-does-not-fit" => .passage
    | "layout.illustration-does-not-fit" | "layout.table-does-not-fit"
    | "layout.label-does-not-fit" => .object
    | _ => .unknown
  | _ => .unknown

def refusalSpan (kind : RefusalClass) (a b : Int) : Bool :=
  match kind with
  | .construct => decide (a ≤ b)
  | .heading => a == 0
  | .passage => decide (a < b)
  | .object => a == 0 && b == 0
  | .unknown => false

def rustPartialHeading (start : Int) : Bool :=
  start HEADING 0

def rustRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  decide (0 ≤ a) && decide (0 ≤ b) &&
    match kind with
    | .object => !decide ((a,b) ≠ (0,0))
    | .passage => !decide (a ≥ b)
    | .heading => !rustPartialHeading a
    | .construct => !decide (a > b)
    | _ => false

def haskellWholeHeading (start : Int) : Bool :=
  start == 0

def haskellRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  match kind with
  | .object => decide ((a,b) = (0,0))
  | .heading => decide (0 ≤ a) && decide (a ≤ b) && haskellWholeHeading a
  | _ => decide (0 ≤ a) && decide (a ≤ b) && refusalSpan kind a b

def ocamlWholeHeading (start : Int) : Bool :=
  start == 0

def ocamlRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  decide (a ≥ 0) &&
    match kind with
    | .heading => ocamlWholeHeading a && decide (b ≥ 0)
    | _ => refusalSpan kind a b

def racketWholeHeading (start : Int) : Bool :=
  start == 0

def racketRefusalBounds (kind : RefusalClass) (a b : Int) : Bool :=
  decide (0 ≤ a) && decide (0 ≤ b) &&
    match kind with
    | .object => 0 == a && a == b
    | .heading => racketWholeHeading a
    | _ => refusalSpan kind a b

def refusalBounds (reader : SavedReader) (kind : RefusalClass) (a b : Int) : Bool :=
  match reader with
  | .rust => rustRefusalBounds kind a b
  | .haskell => haskellRefusalBounds kind a b
  | .ocaml => ocamlRefusalBounds kind a b
  | .racket => racketRefusalBounds kind a b
  | .spec => decide (0 ≤ a) && decide (0 ≤ b) && refusalSpan kind a b

def refusalEndpoints (reader : SavedReader) (kind : RefusalClass) : SavedCheck
  | .array [.number a,.number b] => refusalBounds reader kind a b
  | _ => false

def refusalDetail (reader : SavedReader) : SavedCheck
  | .object fields =>
    let kind := refusalClass (memberValue "code" fields)
    savedRecord reader [("block_id",hasRuleText),("code",hasRuleText),
      ("range",refusalEndpoints reader kind)] (.object fields)
  | _ => false

def savedDocumentRefusal (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("refusal",refusalDetail reader)]"#;

const DOCUMENT_RESPONSE: &str = r#"pub(crate) fn validate_document_response(value: &Value) -> Result<(), ValidationError> {
    let response = object(value, "document response")?;
    if let Some(refusal) = response.get("refusal") {
        only_fields(response, &["refusal"], "document refusal")?;
        let mut body = object(refusal, "refusal")?.clone();
        non_empty_string(body.remove("block_id").as_ref(), "block id")?;
        if matches!(
            body.get("code").and_then(Value::as_str),
            Some(
                "layout.illustration-does-not-fit"
                    | "layout.table-does-not-fit"
                    | "layout.label-does-not-fit"
            )
        ) {
            only_fields(&body, &["code", "range"], "illustration refusal")?;
            if offset_pair(required(&body, "range")?, "illustration range")? != (0, 0) {
                return Err("the item has no text range".into());
            }
            return Ok(());
        }
        if body
            .get("code")
            .and_then(Value::as_str)
            .is_some_and(|code| {
                matches!(
                    code,
                    "layout.footnote-does-not-fit"
                        | "layout.sidenote-does-not-fit"
                        | "layout.line-does-not-fit"
                )
            })
        {
            only_fields(&body, &["code", "range"], "footnote refusal")?;
            range(required(&body, "range")?, "footnote range")?;
            return Ok(());
        }
        if matches!(
            body.get("code").and_then(Value::as_str),
            Some(
                "compose.construct-limit"
                    | "compose.tab-stop-limit"
                    | "compose.transition-limit"
                    | "layout.heading-does-not-fit"
            )
        ) {
            only_fields(&body, &["code", "range"], "paragraph refusal")?;
            let (start, _) = offset_pair(required(&body, "range")?, "paragraph range")?;
            if start HEADING 0 {
                return Err("partial paragraph refusal".into());
            }
            return Ok(());
        }
        return validate_response(&serde_json::json!({"refusal":body}));
    }
    only_fields(
        response,
        &["grid", "lines", "spreads", "diagnostics"],
        "document response",
    )?;
    let grid = required(response, "grid")?;
    if !grid.is_null() {
        let grid = object(grid, "grid")?;
        only_fields(grid, &["width", "height", "line_extent"], "grid")?;
        for key in ["width", "height", "line_extent"] {
            positive_i32(grid.get(key), key)?;
        }
    }
    validate_document_rows(response, !grid.is_null())?;
    for item in array(required(response, "diagnostics")?, "diagnostics")? {
        let note = object(item, "document diagnostic")?;
        only_fields(note, &["block_id", "diagnostic"], "document diagnostic")?;
        non_empty_string(note.get("block_id"), "block id")?;
        validate_diagnostic(required(note, "diagnostic")?)?;
    }
    Ok(())
}"#;

fn paragraph_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    for (function, domain) in [
        ("non_negative_i32", ".extent"),
        ("i32_value", ".coordinate"),
    ] {
        if model
            .primitives(production, &LINE_CHECKS.replace("WIDTH", function))
            .is_ok()
        {
            return model.check(&PARAGRAPH_RESULT.replace("WIDTH", domain));
        }
    }
    Err(Error::Unsupported("recorded line validation"))
}

const LINE_CHECKS: &str = r#"fn validate_line(value: &Value) -> Result<(), ValidationError> {
    let line = object(value, "line")?;
    only_fields(
        line,
        &[
            "range",
            "inline_origin",
            "block_origin",
            "inline_extent",
            "block_extent",
            "clusters",
            "attachments",
            "trims",
        ],
        "line",
    )?;
    range(required(line, "range")?, "line range")?;
    i32_value(line.get("inline_origin"), "line inline_origin")?;
    i32_value(line.get("block_origin"), "line block_origin")?;
    WIDTH(line.get("inline_extent"), "line inline_extent")?;
    non_negative_i32(line.get("block_extent"), "line block_extent")?;
    for placement in array(required(line, "clusters")?, "line clusters")? {
        validate_placement(placement)?;
    }
    for attachment in array(required(line, "attachments")?, "line attachments")? {
        validate_attachment(attachment)?;
    }
    for trim in array(required(line, "trims")?, "line trims")? {
        validate_trim(trim)?;
    }
    Ok(())
}

/// One conditional space a line took out of a caller's advance (§3.1.2, ADR 0017).
///
/// Every field is checked the way every other integer that crosses this protocol is: the amount is a non-negative `i32` in the caller's own units, and the side is one of the two §3.1.2 states.
/// `rule` is the sentence the amount rests on, which `xtask conform`'s own `check_trims` holds to §3.1.2 or a Table 1 cell of that amount with that referent.
fn validate_trim(value: &Value) -> Result<(), ValidationError> {
    let trim = object(value, "trim")?;
    only_fields(trim, &["cluster", "amount", "side", "rule"], "trim")?;
    offset(trim.get("cluster"), "trim cluster")?;
    non_negative_i32(trim.get("amount"), "trim amount")?;
    let side = string(trim.get("side"), "trim side")?;
    if side != "before" && side != "after" {
        return Err(format!("unknown trim side {side:?}").into());
    }
    let rule = string(trim.get("rule"), "trim rule")?;
    if rule.is_empty() {
        return Err("trim rule is empty".into());
    }
    Ok(())
}

fn validate_placement(value: &Value) -> Result<(), ValidationError> {
    let placement = object(value, "cluster placement")?;
    only_fields(
        placement,
        &[
            "origin",
            "range",
            "inline",
            "block",
            "advance",
            "size",
            "frame",
            "writing_mode",
            "transform",
        ],
        "cluster placement",
    )?;
    let origin = object(required(placement, "origin")?, "placement origin")?;
    if origin.len() != 1 || !(origin.contains_key("cluster") || origin.contains_key("construct")) {
        return Err("placement origin needs exactly one cluster or construct ordinal".into());
    }
    let ordinal = origin.get("cluster").or_else(|| origin.get("construct"));
    offset(ordinal, "placement origin ordinal")?;
    range(required(placement, "range")?, "placement range")?;
    i32_value(placement.get("inline"), "placement inline")?;
    i32_value(placement.get("block"), "placement block")?;
    non_negative_i32(placement.get("advance"), "placement advance")?;
    validate_size(required(placement, "size")?)?;
    frame(placement.get("frame"))?;
    writing_mode(placement.get("writing_mode"))?;
    transform(placement.get("transform"))?;
    Ok(())
}

fn transform(value: Option<&Value>) -> Result<&str, ValidationError> {
    enum_string(
        value,
        "transform",
        &["identity", "rotate-clockwise", "tate-chu-yoko"],
    )
}"#;

const PARAGRAPH_RESULT: &str = r#"def savedNames (checks : List (String × SavedCheck)) : List (List Char) :=
  checks.map fun check => check.1.toList

def savedMembers (checks : List (String × SavedCheck)) (fields : List (List Char × JsonDatum)) : Bool :=
  checks.all fun entry => ((memberValue entry.1 fields).map entry.2).getD false

def countedRecord (checks : List (String × SavedCheck)) : SavedCheck
  | .object fields => decide (fields.length = checks.length) && savedMembers checks fields
  | _ => false

def allowedRecord (checks : List (String × SavedCheck)) : SavedCheck
  | .object fields =>
    decide (fields.map Prod.fst).Nodup &&
    fields.all (fun field => (savedNames checks).contains field.1) && savedMembers checks fields
  | _ => false

def savedRecord (reader : SavedReader) (checks : List (String × SavedCheck)) : SavedCheck :=
  match reader with
  | .rust => allowedRecord checks
  | _ => countedRecord checks

def savedOrder (kind : SavedRange) (a b : Int) : Bool :=
  match kind with
  | .run => decide (a < b)
  | .point => decide (a = b)
  | .refusal => decide (a ≤ b)
  | .whole => decide (a = 0 ∧ 0 ≤ b)

def savedBounds (reader : SavedReader) (kind : SavedRange) (a b : Int) : Bool :=
  match reader with
  | .rust =>
    decide (0 ≤ a) && decide (0 ≤ b) &&
    match kind with
    | .run => !decide (a ≥ b)
    | .point => !decide (a ≠ b)
    | .refusal => !decide (a > b)
    | .whole => !decide (a > b) && !decide (a ≠ 0)
  | .haskell => decide (0 ≤ a) && decide (a ≤ b) && savedOrder kind a b
  | .ocaml => decide (a ≥ 0) && savedOrder kind a b
  | .racket | .spec => decide (0 ≤ a) && decide (0 ≤ b) && savedOrder kind a b

def savedRange (reader : SavedReader) (kind : SavedRange) : SavedCheck
  | .array [.number a,.number b] => savedBounds reader kind a b
  | _ => false

def measureMinimum : SavedMeasure → Int
  | .coordinate => -2147483648
  | .extent => 0
  | .dimension => 1

def savedMeasure (reader : SavedReader) (kind : SavedMeasure) : SavedCheck
  | .number z =>
    match reader with
    | .rust =>
      decide (-2147483648 ≤ z ∧ z ≤ 2147483647) &&
      match kind with
      | .coordinate => true
      | .extent => !decide (z < 0)
      | .dimension => !decide (z ≤ 0)
    | .ocaml => decide (z ≥ measureMinimum kind) && decide (z ≤ 2147483647)
    | _ => decide (measureMinimum kind ≤ z) && decide (z ≤ 2147483647)
  | _ => false

def savedItems (check : SavedCheck) : SavedCheck
  | .array items => items.all check
  | _ => false

def savedChoice (choices : List String) : SavedCheck
  | .text chars => choices.contains (String.ofList chars)
  | _ => false

def savedOrdinal : SavedCheck
  | .number z => decide (0 ≤ z)
  | _ => false

def savedScalar : SavedCheck
  | .text [_] => true
  | _ => false

def ocamlComplete (width size : Nat) : Bool :=
  width == size

def ocamlSingle : List Char → Option Char
  | [] => none
  | head :: rest =>
    if ocamlComplete head.utf8Size (String.ofList (head :: rest)).utf8ByteSize then some head else none

def ocamlMark : SavedCheck
  | .text chars => (ocamlSingle chars).isSome
  | _ => false

def savedNull : SavedCheck
  | .null => true
  | _ => false

def savedSize (reader : SavedReader) : SavedCheck :=
  savedRecord (match reader with | .haskell => .rust | other => other)
    [("inline",savedMeasure reader .dimension),("block",savedMeasure reader .dimension)]

def savedFrame : SavedReader → SavedCheck
  | .racket => savedChoice ["full-em","half-em","proportional"]
  | _ => savedChoice ["full-em","proportional","half-em"]

def savedPlacement (reader : SavedReader) : List (String × SavedCheck) :=
  [("inline",savedMeasure reader .coordinate),("block",savedMeasure reader .coordinate),
   ("advance",savedMeasure reader .extent),("size",savedSize reader),
   ("writing_mode",savedChoice ["horizontal-tb","vertical-rl"]),
   ("transform",savedChoice ["identity","rotate-clockwise","tate-chu-yoko"])]

def rustOrigin : SavedCheck
  | .object fields =>
    let cluster := memberValue "cluster" fields
    let construct := memberValue "construct" fields
    !(decide (fields.length ≠ 1) || !(cluster.isSome || construct.isSome)) &&
      (((cluster.orElse fun _ => construct).map savedOrdinal).getD false)
  | _ => false

def savedOrigin (reader : SavedReader) : SavedCheck :=
  match reader with
  | .rust => rustOrigin
  | _ => fun value => countedRecord [("cluster",savedOrdinal)] value ||
           countedRecord [("construct",savedOrdinal)] value

def savedCluster (reader : SavedReader) : SavedCheck :=
  savedRecord reader
    ([("origin",savedOrigin reader),("range",savedRange reader .run),("frame",savedFrame reader)] ++
      savedPlacement reader)

def savedSymbol (reader : SavedReader) (shaped : Bool) : SavedCheck :=
  match reader with
  | .rust => if shaped then savedNull else savedScalar
  | .ocaml => if shaped then savedNull else ocamlMark
  | _ => fun value => savedNull value || savedScalar value

def savedAttachment (reader : SavedReader) (value : JsonDatum) : Bool :=
  match value with
  | .object fields =>
    let shaped := ((memberValue "symbol" fields).map savedNull).getD false
    savedRecord reader
      ([("construct",savedOrdinal),("symbol",savedSymbol reader shaped),
        ("range",savedRange reader (if shaped then .run else .point))] ++ savedPlacement reader) value
  | _ => false

def savedTrim (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("cluster",savedOrdinal),("amount",savedMeasure reader .extent),
    ("side",savedChoice ["before","after"]),("rule",hasRuleText)]

def haskellInlineExtent : SavedMeasure :=
  .extent

def ocamlInlineExtent : SavedMeasure :=
  .extent

def racketInlineExtent : SavedMeasure :=
  .extent

def savedWidth : SavedReader → SavedCheck
  | .rust => savedMeasure .rust WIDTH
  | .haskell => savedMeasure .haskell haskellInlineExtent
  | .ocaml => savedMeasure .ocaml ocamlInlineExtent
  | .racket => savedMeasure .racket racketInlineExtent
  | reader => savedMeasure reader .extent

def savedLine (reader : SavedReader) : SavedCheck :=
  savedRecord reader
    [("range",savedRange reader .run),("inline_origin",savedMeasure reader .coordinate),
     ("block_origin",savedMeasure reader .coordinate),("inline_extent",savedWidth reader),
     ("block_extent",savedMeasure reader .extent),("clusters",savedItems (savedCluster reader)),
     ("attachments",savedItems (savedAttachment reader)),("trims",savedItems (savedTrim reader))]

def savedDiagnostic (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("code",hasRuleText),("severity",savedChoice ["info","warning","error"]),
    ("range",fun value => savedNull value || savedRange reader .run value),("jlreq",hasRuleText)]

def savedRefusal (reader : SavedReader) (value : JsonDatum) : Bool :=
  savedRecord reader [("code",savedChoice ["input.break-inside-construct"]),
    ("range",savedRange reader .refusal)] value ||
  savedRecord reader [("code",savedChoice ["compose.transition-limit","compose.construct-limit","compose.tab-stop-limit"]),
    ("range",savedRange reader .whole)] value

def refusedRecord (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("refusal",savedRefusal reader)]

def composedRecord (reader : SavedReader) : SavedCheck :=
  savedRecord reader [("lines",savedItems (savedLine reader)),("diagnostics",savedItems (savedDiagnostic reader))]

def hasRefusal : SavedCheck
  | .object fields => (memberValue "refusal" fields).isSome
  | _ => false

def paragraphResult (value : JsonDatum) : Bool :=
  composedRecord .spec value || refusedRecord .spec value

def savedParagraph (reader : SavedReader) (value : JsonDatum) : Bool :=
  match reader with
  | .rust => if hasRefusal value then refusedRecord reader value else composedRecord reader value
  | .ocaml => refusedRecord reader value || composedRecord reader value
  | _ => composedRecord reader value || refusedRecord reader value"#;

fn suite_fields(model: &Definitions, production: &str) -> Result<(), Error> {
    for (guard, predicate) in [
        ("!insert(rule)", "!seen.contains label"),
        ("insert(rule)", "seen.contains label"),
    ] {
        if model
            .primitives(production, &SUITE_RULES.replace("REPEATED", guard))
            .is_ok()
        {
            return model.check(&LABELS.replace("FRESH", predicate));
        }
    }
    Err(Error::Unsupported("suite metadata validation"))
}

const LABELS: &str = "def ruleString : JsonDatum → Option String
  | .text chars => some (String.ofList chars)
  | _ => none

def collectRules : List JsonDatum → Option (List String)
  | [] => some []
  | first :: rest => do
    let name ← ruleString first
    let others ← collectRules rest
    return name :: others

def suiteRules : JsonDatum → Bool
  | .array items => (do
      let names ← collectRules items
      return !names.isEmpty && freshRules [] names).getD false
  | _ => false

def insertRules (seen : List String) : List JsonDatum → Bool
  | [] => true
  | .text chars :: rest =>
    let label := String.ofList chars
    decide (0 < label.length) && FRESH && insertRules (label :: seen) rest
  | _ :: _ => false

def incrementalRules : JsonDatum → Bool
  | .array items => !items.isEmpty && insertRules [] items
  | _ => false

def hasRuleText (item : JsonDatum) : Bool :=
  match ruleString item with
  | some name => decide (0 < name.length)
  | none => false

def countedRules : JsonDatum → Bool
  | .array items =>
    !items.isEmpty && items.all hasRuleText &&
      decide (keyCount ((items.filterMap ruleString).map String.toList) = items.length)
  | _ => false

def freshRules : List String → List String → Bool
  | _, [] => true
  | seen, label :: rest =>
    decide (0 < label.length) && FRESH && freshRules (label :: seen) rest

def suiteFault (labels : List String) (validResponse : Bool) : Option Nat :=
  if labels.isEmpty || !freshRules [] labels then some 0
  else if !validResponse then some 1
  else none";

const SUITE_RULES: &str = r#"use std::collections::BTreeSet;
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RuleError<'a> {
    InvalidName,
    Repeated(&'a str),
}
/// Paragraph refusal codes shared by the two protocol versions.
const REFUSAL_CODES: &[&str] = &[
    "input.break-inside-construct",
    "compose.construct-limit",
    "compose.tab-stop-limit",
    "compose.transition-limit",
];
pub(crate) fn unique_rules<'a>(
    rules: impl Iterator<Item = Option<&'a str>>,
    mut insert: impl FnMut(&'a str) -> bool,
) -> Result<(), RuleError<'a>> {
    for label in rules {
        let rule = label
            .filter(|rule| !rule.is_empty())
            .ok_or(RuleError::InvalidName)?;
        if REPEATED {
            return Err(RuleError::Repeated(rule));
        }
    }
    Ok(())
}

pub(crate) fn validate_rules(value: &Value) -> Result<(), ValidationError> {
    let rules = array(value, "suite rules")?;
    if rules.is_empty() {
        return Err("suite rules must not be empty".into());
    }
    let mut seen = BTreeSet::new();
    match unique_rules(rules.iter().map(Value::as_str), |rule| seen.insert(rule)) {
        Ok(()) => Ok(()),
        Err(RuleError::InvalidName) => Err("each suite rule must be a non-empty string".into()),
        Err(RuleError::Repeated(rule)) => Err(format!("suite rule {rule:?} is repeated").into()),
    }
}

/// A response body: a layout, which is its `lines` and `diagnostics`, or a `refusal` and nothing beside it.
///
/// A refusal holds one of [`REFUSAL_CODES`] and the byte range it refuses, which is empty when it names one offset.
pub(crate) fn validate_response(value: &Value) -> Result<(), ValidationError> {
    let response = object(value, "response")?;
    if let Some(body) = response.get("refusal") {
        only_fields(response, &["refusal"], "refusal response")?;
        let refusal = object(body, "refusal")?;
        only_fields(refusal, &["code", "range"], "refusal")?;
        let code = enum_string(refusal.get("code"), "refusal code", REFUSAL_CODES)?;
        let (start, end) = offset_pair(required(refusal, "range")?, "refusal range")?;
        if start > end {
            return Err("refusal range must be ordered".into());
        }
        if code != "input.break-inside-construct" && start != 0 {
            return Err("partial paragraph refusal".into());
        }
        return Ok(());
    }
    only_fields(response, &["lines", "diagnostics"], "response")?;
    for line in array(required(response, "lines")?, "lines")? {
        validate_line(line)?;
    }
    for diagnostic in array(required(response, "diagnostics")?, "diagnostics")? {
        validate_diagnostic(diagnostic)?;
    }
    Ok(())
}

fn validate_attachment(value: &Value) -> Result<(), ValidationError> {
    let attachment = object(value, "attachment")?;
    only_fields(
        attachment,
        &[
            "construct",
            "range",
            "inline",
            "block",
            "advance",
            "size",
            "writing_mode",
            "transform",
            "symbol",
        ],
        "attachment",
    )?;
    offset(attachment.get("construct"), "attachment construct ordinal")?;
    let symbol = required(attachment, "symbol")?;
    if symbol.is_null() {
        range(required(attachment, "range")?, "attachment range")?;
    } else {
        let (start, end) = offset_pair(required(attachment, "range")?, "attachment range")?;
        if start != end {
            return Err("a repeated-symbol attachment has an empty shaped range".into());
        }
        one_char(Some(symbol), "attachment symbol")?;
    }
    i32_value(attachment.get("inline"), "attachment inline")?;
    i32_value(attachment.get("block"), "attachment block")?;
    non_negative_i32(attachment.get("advance"), "attachment advance")?;
    validate_size(required(attachment, "size")?)?;
    writing_mode(attachment.get("writing_mode"))?;
    transform(attachment.get("transform"))?;
    Ok(())
}

fn validate_diagnostic(value: &Value) -> Result<(), ValidationError> {
    let diagnostic = object(value, "diagnostic")?;
    only_fields(
        diagnostic,
        &["code", "severity", "range", "jlreq"],
        "diagnostic",
    )?;
    non_empty_string(diagnostic.get("code"), "diagnostic code")?;
    enum_string(
        diagnostic.get("severity"),
        "diagnostic severity",
        &["info", "warning", "error"],
    )?;
    match diagnostic.get("range") {
        Some(range_value) if range_value.is_null() => {},
        Some(range_value) => {
            range(range_value, "diagnostic range")?;
        },
        None => return Err("diagnostic range is required (and may be null)".into()),
    }
    non_empty_string(diagnostic.get("jlreq"), "diagnostic jlreq reference")?;
    Ok(())
}

fn range(value: &Value, name: &str) -> Result<(usize, usize), ValidationError> {
    let (start, end) = offset_pair(value, name)?;
    if start >= end {
        return Err(format!("{name} must be non-empty and ordered").into());
    }
    Ok((start, end))
}"#;

const IDENTITY: &str = r#"pub(crate) const PROTOCOL: &str = "jlreq.conformance.paragraph/1";
pub(crate) const DOCUMENT_PROTOCOL: &str = "jlreq.conformance.document/1";
pub(crate) const SPEC: &str = "SPEC_REVISION";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IdentityError {
    Protocol,
    Specification,
    Identifier,
}

pub(crate) fn envelope_identity<'a>(
    protocol: Option<&'a str>,
    specification: Option<&str>,
    id: Option<&'a str>,
) -> Result<(&'a str, &'a str), IdentityError> {
    let version = protocol
        .filter(|value| matches!(*value, PROTOCOL | DOCUMENT_PROTOCOL))
        .ok_or(IdentityError::Protocol)?;
    if specification != Some(SPEC) {
        return Err(IdentityError::Specification);
    }
    let name = id
        .filter(|value| !value.is_empty())
        .ok_or(IdentityError::Identifier)?;
    Ok((version, name))
}"#;

const HEADER: &str = r#"def memberValue (name : String) : List (List Char × JsonDatum) → Option JsonDatum
  | [] => none
  | (key,value) :: rest =>
    if key = name.toList then some value else memberValue name rest

def headerName (key : List Char) : Bool :=
  ["protocol","spec","id","request","expected","rules"].contains (String.ofList key)

def projectHeader (fields : List (List Char × JsonDatum)) : EnvelopeHeader :=
  { version := memberValue "protocol" fields >>= ruleString,
    revision := memberValue "spec" fields >>= ruleString,
    identifier := memberValue "id" fields >>= ruleString,
    request := memberValue "request" fields,
    expected := memberValue "expected" fields,
    rules := memberValue "rules" fields,
    closed := fields.all (fun field => headerName field.1) }

def paragraphProtocol : String := "jlreq.conformance.paragraph/1"

def documentProtocol : String := "jlreq.conformance.document/1"

def specRevision : String := "SPEC_REVISION"

def acceptIdentity (version revision name : Option String) : Option (String × String) :=
  match version, name with
  | some v, some n =>
    if (v == paragraphProtocol || v == documentProtocol) &&
       revision == some specRevision && n.length > 0 then some (v, n)
    else none
  | _, _ => none

def headerFault (object version revision name present body closed expected rules : Bool) :
    Option Nat :=
  if !object then some 0
  else if !version then some 1
  else if !revision then some 2
  else if !name then some 3
  else if !present then some 4
  else if !body then some 5
  else if !closed then some 6
  else if expected != rules then some 7
  else none

def earliest : List Bool → Option Nat
  | [] => none
  | false :: _ => some 0
  | true :: tail => (earliest tail).map Nat.succ"#;

struct JsonProgram {
    depth: u8,
    keys_first: bool,
    limit: &'static str,
    matched: &'static str,
}

impl JsonProgram {
    fn order(&self) -> String {
        let guards = if self.keys_first {
            ".keys, .integers"
        } else {
            ".integers, .keys"
        };
        format!("def rustJson : JsonOrder :=\n  ⟨{}, {guards}⟩", self.depth)
    }
}

fn json_depth(file: &syn::File) -> Result<u8, Error> {
    let depth = file.items.iter().find_map(|item| {
        let syn::Item::Const(value) = item else {
            return None;
        };
        (value.ident == "MAX_NESTING").then_some(value)
    });
    let unsupported = Error::Unsupported("JSON nesting bound");
    let Some(value) = depth else {
        return Err(unsupported);
    };
    let syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Int(n),
        ..
    }) = value.expr.as_ref()
    else {
        return Err(unsupported);
    };
    n.base10_parse()
        .map_err(|error| Error::Syntax(error.to_string()))
}

const KEY_GUARD: &str = "    if reader.repeated {
        return Err(JsonFault::Keys);
    }";
const INTEGER_GUARD: &str = "    if reader.outside {
        return Err(JsonFault::Integer);
    }";

fn json_program(source: &str) -> Result<JsonProgram, Error> {
    let parse =
        |text: &str| syntax::parse_file(text).map_err(|error| Error::Syntax(error.to_string()));
    let production = parse(source)?;
    let depth = json_depth(&production)?;
    let reader = JSON_READER.replace("DEPTH", &depth.to_string());
    for (first, second, keys_first) in [
        (KEY_GUARD, INTEGER_GUARD, true),
        (INTEGER_GUARD, KEY_GUARD, false),
    ] {
        let guards = reader.replace("GUARDS", &format!("{first}\n{second}"));
        for (width, limit) in [("i64", "9223372036854775808"), ("i32", "2147483648")] {
            let grammar = guards.replace("INTEGER", width);
            for (flag, matched) in [("true", "rest.contains name"), ("false", "false")] {
                if production == parse(&grammar.replace("FLAG", flag))? {
                    return Ok(JsonProgram {
                        depth,
                        keys_first,
                        limit,
                        matched,
                    });
                }
            }
        }
    }
    Err(Error::Unsupported("JSON reader, numbers or key check"))
}

#[cfg(test)]
pub(super) fn json_report(source: &str) -> Result<String, Error> {
    let code = json_program(source)?;
    let sequence = if code.keys_first { "1\t2" } else { "2\t1" };
    Ok(format!("json\t{}\t{sequence}\n", code.depth))
}

fn decoded_keys(tree: &Tree, model: &Definitions) -> Result<(), Error> {
    let code = json_program(required(tree, JSON)?)?;
    model.check(JSON_READER_MODEL)?;
    model.check(DECODED_DOMAIN)?;
    model.check(JSON_CHECKS)?;
    model.check(&code.order())?;
    model.check(&NUMBERS.replace("LIMIT", code.limit))?;
    model.check(&KEYS.replace("MATCHED", code.matched))
}

const DECODED_DOMAIN: &str = r"def boundedDatum : JsonDatum → Bool
  | .text chars => decide ((String.ofList chars).utf8ByteSize ≤ 4194304)
  | .number n => decide (-9223372036854775808 ≤ n ∧ n < 9223372036854775808)
  | .object fields => (fields.map fun field => boundedDatum field.2).all id
  | .array items => (items.map boundedDatum).all id
  | _ => true

def wireDomain (value : JsonDatum) : Bool :=
  boundedDatum value && uniqueKeys value && integerValues value";

const JSON_READER_MODEL: &str = r#"def optionalDigits (retry : Bool) (input : List Char) (attempt : Option (Bool × List Char)) :
    Option (Bool × List Char) :=
  match attempt with
  | some value => some value
  | none => if retry then some (false,input) else none

def pointPrefix (retry : Bool) (input : List Char) : Option (Bool × List Char) :=
  optionalDigits retry input (fractionalPart input)

def powerDigits : List Char → List Char
  | '+' :: rest | '-' :: rest => rest
  | other => other

def powerBody : List Char → Option (Bool × List Char)
  | 'e' :: rest | 'E' :: rest => do
    let tail ← afterDigits (powerDigits rest)
    return (true,tail)
  | input => some (false,input)

def powerPrefix (retry : Bool) (input : List Char) : Option (Bool × List Char) :=
  optionalDigits retry input (powerBody input)

def numberPrefix (retry : Bool) (limit : Nat) (signed : Bool) (input : List Char) :
    Option (JsonItem × List Char) := do
  let (minus,body) := match input with
    | '-' :: rest => (true,rest)
    | _ => (false,input)
  let (whole,rest) ← integerPart body
  let (point,tail) ← pointPrefix retry rest
  let (power,suffix) ← powerPrefix retry tail
  let value := match boundedInteger limit signed minus whole point power with
    | some n => jsonLeaf (.number n)
    | none => ⟨.otherNumber,0,[],true⟩
  return (value,suffix)

def cursorToken (retry : Bool) (limit : Nat) (signed : Bool) (token : List Char) :
    Option JsonItem := do
  let (item,rest) ← numberPrefix retry limit signed token
  if rest.isEmpty then some item else none

def boundedPrefix (retry : Bool) (limit : Nat) (signed : Bool) (input : List Char) :
    Option (JsonItem × List Char) := do
  let (item,rest) ← numberPrefix retry limit signed input
  if (rest.takeWhile numberChar).isEmpty then some (item,rest) else none

def samePrefix {α : Type} (input : List Char) (full short : Option (α × List Char)) : Prop :=
  match full with
  | none => short = none
  | some (value,rest) =>
    short = some (value,rest.takeWhile numberChar) ∧
    rest.dropWhile numberChar = input.dropWhile numberChar

def scanText (convert : List Char → Option JsonItem) (limit : Nat) (input : List Char) : Option JsonItem := do
  let token ← jsonValue convert limit input
  if (jsonSpace token.rest).isEmpty then some token.value else none

def parseWith (convert : List Char → Option JsonItem) (order : JsonOrder) (answer : JsonContent) : Content := fun line input =>
  match scanText convert order.limit input with
  | none => jsonChecks order ⟨false,0,[],false⟩ line (.inl "")
  | some item =>
    jsonChecks order ⟨true,item.depth,item.scopes,item.outside⟩ line (answer line item.value)

def nativeValue (fallback : JsonDatum) : JsonDatum → JsonDatum
  | .object fields => .object (fields.map fun entry => (entry.1,nativeValue fallback entry.2))
  | .array items => .array (items.map (nativeValue fallback))
  | .otherNumber => fallback
  | value => value

def usingValue (fallback : JsonDatum) (answer : JsonContent) : JsonContent := fun line value =>
  answer line (nativeValue fallback value)

def rustTree (answer : JsonContent) : Content :=
  parseWith decimalToken rustJson (usingValue .null answer)

def ocamlTree (answer : JsonContent) : Content :=
  parseWith (cursorToken false ocamlWidth true) ocamlJson (usingValue .null answer)

def racketTree (answer : JsonContent) : Content :=
  parseWith (cursorToken false racketWidth true) racketJson (usingValue (.number 0) answer)

def ocamlWidth : Nat :=
  20

def haskellWidth : Nat :=
  19

def decimalMagnitude (digits : List Char) : Nat :=
  digits.foldl (fun n c => 10 * n + (c.toNat - 48)) 0

def boundedInteger (limit : Nat) (countSign negative : Bool) (whole : List Char)
    (fraction power : Bool) : Option Int :=
  if fraction || power then none
  else if whole.length + (if countSign && negative then 1 else 0) ≤ limit then
    let n := decimalMagnitude whole
    let z := if negative then -(n : Int) else (n : Int)
    if -9223372036854775808 ≤ z ∧ z ≤ 9223372036854775807 then some z else none
  else none

def nativeDecimal (limit : Nat) (signed : Bool) (token : List Char) : Option JsonItem := do
  let (minus,digits) := match token with
    | '-' :: rest => (true,rest)
    | _ => (false,token)
  let (whole,rest) ← integerPart digits
  let (hasPoint,rest) ← fractionalPart rest
  let hasPower ← exponentPart rest
  match boundedInteger limit signed minus whole hasPoint hasPower with
  | some n => return jsonLeaf (.number n)
  | none => return ⟨.otherNumber, 0, [], true⟩

def racketWidth : Nat :=
  20

def keyCount : List (List Char) → Nat
  | [] => 0
  | name :: rest => if name ∈ rest then keyCount rest else keyCount rest + 1

def uniqueKeys : JsonDatum → Bool
  | .object fields => decide (fields.length = keyCount (fields.map Prod.fst)) &&
      (fields.map fun p => uniqueKeys p.2).all id
  | .array items => (items.map uniqueKeys).all id
  | _ => true

def integerValues : JsonDatum → Bool
  | .object fields => (fields.map fun p => integerValues p.2).all id
  | .array items => (items.map integerValues).all id
  | .otherNumber => false
  | _ => true

def recordsGuards (limit : Nat) (item : JsonItem) : Prop :=
  item.depth ≤ limit ∧
  (uniqueKeys item.value = true ↔ item.scopes.any repeated = false) ∧
  (integerValues item.value = true ↔ item.outside = false)

def haskellTest (value : JsonDatum) : JsonTest → Option String
  | .keys => if uniqueKeys value then none else some "object key appears more than once"
  | .integers => if integerValues value then none else some "expected a protocol integer"

def haskellTree (answer : JsonContent) : Content := fun line input =>
  let fail := fun s => Sum.inl ("line " ++ toString line ++ ": " ++ s)
  match scanText (cursorToken true haskellWidth false) haskellJson.limit input with
  | none => fail "invalid JSON"
  | some item =>
    match haskellTest item.value haskellJson.first with
    | some message => fail message
    | none =>
      match haskellTest item.value haskellJson.second with
      | some message => fail message
      | none => answer line item.value

def haskellJson : JsonOrder :=
  ⟨127, .keys, .integers⟩

def ocamlJson : JsonOrder :=
  ⟨127, .keys, .integers⟩

def racketJson : JsonOrder :=
  ⟨127, .keys, .integers⟩

def jsonSpace (input : List Char) : List Char :=
  input.dropWhile fun c => [32,9,10,13].contains c.toNat

def skipJsonSpace {α : Type} (scan : JsonScan α) : JsonScan α := fun input => do
  let token ← scan (jsonSpace input)
  return ⟨token.value, token.rest, Nat.lt_of_lt_of_le token.shorter (json_space_length input)⟩

def jsonMark (mark : Char) : JsonScan Unit
  | [] => none
  | c :: tail => if c = mark then some ⟨(), tail, by simp⟩ else none

def jsonUnit : JsonScan Nat
  | a :: b :: c :: d :: rest => do
    let n ← readHex4 [a.toNat,b.toNat,c.toNat,d.toNat]
    return ⟨n,rest,by simp only [List.length_cons]; omega⟩
  | _ => none

def jsonUnicode : JsonScan Char := fun input => do
  let first ← jsonUnit input
  let hi := first.value
  if 55296 ≤ hi ∧ hi ≤ 56319 then
    let slash ← jsonMark (Char.ofNat 92) first.rest
    let u ← jsonMark 'u' slash.rest
    let second ← jsonUnit u.rest
    let lo := second.value
    if 56320 ≤ lo ∧ lo ≤ 57343 then
      let c := Char.ofNat (65536 + (hi - 55296) * 1024 + (lo - 56320))
      return ⟨c, second.rest, Nat.lt_trans second.shorter
        (Nat.lt_trans u.shorter (Nat.lt_trans slash.shorter first.shorter))⟩
    else none
  else if 56320 ≤ hi ∧ hi ≤ 57343 then none
  else return ⟨Char.ofNat hi, first.rest, first.shorter⟩

def jsonEscape : JsonScan Char
  | [] => none
  | c :: tail => do
    if c = 'u' then
      let scalar ← jsonUnicode tail
      return ⟨scalar.value, scalar.rest, Nat.lt_succ_of_lt scalar.shorter⟩
    else
      let pairs : List (Nat × Nat) :=
        [(34,34),(47,47),(92,92),(98,8),(102,12),(110,10),(114,13),(116,9)]
      let n ← pairs.lookup c.toNat
      return ⟨Char.ofNat n,tail,by simp⟩

def jsonStringBody : JsonScan (List Char)
  | [] => none
  | c :: tail => do
    if c.toNat = 34 then return ⟨[],tail,by simp⟩
    else if c.toNat < 32 then none
    else if c.toNat = 92 then
      let scalar ← jsonEscape tail
      let body ← jsonStringBody scalar.rest
      return ⟨scalar.value :: body.value,body.rest,
        Nat.lt_succ_of_lt (Nat.lt_trans body.shorter scalar.shorter)⟩
    else
      let body ← jsonStringBody tail
      return ⟨c :: body.value,body.rest,Nat.lt_succ_of_lt body.shorter⟩

def jsonString : JsonScan (List Char) := fun input => do
  let start ← jsonMark (Char.ofNat 34) input
  let token ← jsonStringBody start.rest
  return ⟨token.value, token.rest, Nat.lt_trans token.shorter start.shorter⟩

def jsonLeaf (value : JsonDatum) : JsonItem :=
  ⟨value,0,[],false⟩

def numberChar (c : Char) : Bool :=
  c.isDigit || ['-', '+', '.', 'e', 'E'].contains c

def afterDigits : List Char → Option (List Char)
  | [] => none
  | c :: rest => if c.isDigit then some (rest.dropWhile Char.isDigit) else none

def integerPart (input : List Char) : Option (List Char × List Char) :=
  match input with
  | '0' :: rest => some (['0'],rest)
  | _ => do
    let rest ← afterDigits input
    return (input.takeWhile Char.isDigit,rest)

def fractionalPart : List Char → Option (Bool × List Char)
  | '.' :: rest => do
    let tail ← afterDigits rest
    return (true,tail)
  | rest => some (false,rest)

def exponentPart : List Char → Option Bool
  | [] => some false
  | 'e' :: rest | 'E' :: rest => do
    let unsigned := match rest with
      | '+' :: tail | '-' :: tail => tail
      | other => other
    let tail ← afterDigits unsigned
    if tail.isEmpty then some true else none
  | _ => none

def decimalToken (token : List Char) : Option JsonItem := do
  let (negative,digits) := match token with
    | '-' :: rest => (true,rest)
    | _ => (false,token)
  let (whole,rest) ← integerPart digits
  let (fraction,tail) ← fractionalPart rest
  let power ← exponentPart tail
  let magnitude := whole.foldl (fun n c => 10 * n + (c.toNat - 48)) 0
  match integerToken negative magnitude fraction power with
  | some n => return jsonLeaf (.number n)
  | none => return ⟨.otherNumber,0,[],true⟩

def jsonNumber (convert : List Char → Option JsonItem) : JsonScan JsonItem
  | [] => none
  | c :: tail => do
    let num ← convert (c :: tail.takeWhile numberChar)
    return ⟨num, tail.dropWhile numberChar, Nat.lt_succ_of_le (dropped_length tail numberChar)⟩

def jsonKeyword (word : List Char) (value : JsonDatum) : JsonScan JsonItem := fun input =>
  if h : 0 < word.length ∧ word.length ≤ input.length ∧ word.isPrefixOf input then
    some ⟨jsonLeaf value,input.drop word.length,by rw [List.length_drop]; omega⟩
  else none

def jsonMembers {α : Type} (close : Char) (scan : JsonScan α) (input : List Char) :
    Option (Consumed (List α) input) := do
  let first ← skipJsonSpace scan input
  match h : jsonSpace first.rest with
  | [] => none
  | c :: tail =>
    have shorter : tail.length < input.length := by
      have size := json_space_length first.rest
      rw [h,List.length_cons] at size
      exact Nat.lt_trans size first.shorter
    if c = close then return ⟨[first.value],tail,shorter⟩
    else if c = ',' then
      let following ← jsonMembers close scan tail
      return ⟨first.value :: following.value,following.rest,Nat.lt_trans following.shorter shorter⟩
    else none

def jsonCollection {α : Type} (close : Char) (scan : JsonScan α) : JsonScan (List α) :=
  fun input =>
    match skipJsonSpace (jsonMark close) input with
    | some finish => some ⟨[],finish.rest,finish.shorter⟩
    | none => jsonMembers close scan input

def jsonField (scan : JsonScan JsonItem) : JsonScan (List Char × JsonItem) := fun input => do
  let name ← jsonString input
  let colon ← skipJsonSpace (jsonMark ':') name.rest
  let item ← scan colon.rest
  return ⟨(name.value,item.value),item.rest,
    Nat.lt_trans item.shorter (Nat.lt_trans colon.shorter name.shorter)⟩

def jsonGroup (value : JsonDatum) (names : List (List (List Char))) (items : List JsonItem) : JsonItem :=
  let extent := items.foldl (fun depth item => max depth item.depth) 0
  ⟨value,extent + 1,names ++ items.flatMap JsonItem.scopes,items.any JsonItem.outside⟩

def jsonArray (scan : JsonScan JsonItem) : JsonScan JsonItem := fun input => do
  let start ← jsonMark '[' input
  let items ← jsonCollection ']' scan start.rest
  let value := jsonGroup (.array (items.value.map JsonItem.value)) [] items.value
  return ⟨value,items.rest,Nat.lt_trans items.shorter start.shorter⟩

def jsonObject (scan : JsonScan JsonItem) : JsonScan JsonItem := fun input => do
  let start ← jsonMark '{' input
  let fields ← jsonCollection '}' (jsonField scan) start.rest
  let entries := fields.value.map fun p => (p.1,p.2.value)
  let value := jsonGroup (.object entries) [fields.value.map Prod.fst] (fields.value.map Prod.snd)
  return ⟨value,fields.rest,Nat.lt_trans fields.shorter start.shorter⟩

def jsonAtom (convert : List Char → Option JsonItem) : JsonScan JsonItem := fun input =>
  match input.head? with
  | some 'n' => jsonKeyword "null".toList .null input
  | some 't' => jsonKeyword "true".toList (.truth true) input
  | some 'f' => jsonKeyword "false".toList (.truth false) input
  | some '"' => do
    let token ← jsonString input
    return ⟨jsonLeaf (.text token.value),token.rest,token.shorter⟩
  | _ => jsonNumber convert input

def jsonValue (convert : List Char → Option JsonItem) : Nat → JsonScan JsonItem
  | 0 => skipJsonSpace (jsonAtom convert)
  | depth + 1 => skipJsonSpace fun input =>
    match input.head? with
    | some '[' => jsonArray (jsonValue convert depth) input
    | some '{' => jsonObject (jsonValue convert depth) input
    | _ => jsonAtom convert input

def jsonText (limit : Nat) (input : List Char) : Option JsonItem :=
  scanText decimalToken limit input

def parsedJson (order : JsonOrder) (answer : JsonContent) : Content :=
  parseWith decimalToken order answer

def jsonResponse (answer : JsonContent) : Content := fun line input =>
  match jsonText 127 input with
  | none => .inl ("line " ++ toString line ++ ": invalid JSON")
  | some item => jsonLine ⟨true,item.depth,item.scopes,item.outside⟩ line (answer line item.value)"#;

const JSON_CHECKS: &str = r#"def jsonTest (seen : JsonFacts) : JsonTest → Option String
  | .keys => if seen.keys.any repeated then some "object key appears more than once" else none
  | .integers => if seen.outside then some "expected a protocol integer" else none

def jsonChecks (code : JsonOrder) (seen : JsonFacts) (line : Nat)
    (next : String ⊕ String) : String ⊕ String :=
  let fail := fun s => Sum.inl ("line " ++ toString line ++ ": " ++ s)
  if seen.complete && decide (seen.depth ≤ code.limit) then
    match jsonTest seen code.first with
    | some message => fail message
    | none =>
      match jsonTest seen code.second with
      | some message => fail message
      | none => next
  else fail "invalid JSON"

def jsonLine (seen : JsonFacts) (line : Nat) (next : String ⊕ String) : String ⊕ String :=
  let status := numberStatus (seen.complete && decide (seen.depth ≤ 127)) seen.keys seen.outside
  let lead := "line " ++ toString line ++ ": "
  match status with
  | none => next
  | some 0 => .inl (lead ++ "invalid JSON")
  | some 1 => .inl (lead ++ "object key appears more than once")
  | some _ => .inl (lead ++ "expected a protocol integer")"#;

const NUMBERS: &str = "def integerToken (negative : Bool) (magnitude : Nat) (fraction power : Bool) : Option Int :=
  if fraction || power then none
  else if magnitude < LIMIT ∨ (negative ∧ magnitude = LIMIT) then
    some (if negative then -(magnitude : Int) else (magnitude : Int))
  else none

def numberStatus (complete : Bool) (objects : List (List (List Char))) (outside : Bool) : Option Nat :=
  match jsonFault complete objects with
  | some false => some 0
  | some true => some 1
  | none => if outside then some 2 else none";

const KEYS: &str = "def repeated : List (List Char) → Bool
  | [] => false
  | name :: rest => MATCHED || repeated rest

def jsonFault (complete : Bool) (objects : List (List (List Char))) : Option Bool :=
  if complete then
    if objects.any repeated then some true else none
  else some false";

const JSON_READER: &str = r#"
use std::{fmt, iter::Peekable, str::Chars};

use serde_json::{Map, Value, map::Entry};

const MAX_NESTING: u8 = DEPTH;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonFault {
    Syntax,
    Keys,
    Integer,
}

impl fmt::Display for JsonFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Syntax => "expected one complete JSON value",
            Self::Keys => "object key appears more than once",
            Self::Integer => "expected a protocol integer",
        })
    }
}

impl std::error::Error for JsonFault {}

impl From<JsonFault> for std::io::Error {
    fn from(error: JsonFault) -> Self {
        Self::new(std::io::ErrorKind::InvalidData, error)
    }
}

struct JsonReader<'a> {
    input: Peekable<Chars<'a>>,
    repeated: bool,
    outside: bool,
}

pub(crate) fn parse_json(source: &str) -> Result<Value, JsonFault> {
    let mut reader = JsonReader {
        input: source.chars().peekable(),
        repeated: false,
        outside: false,
    };
    let value = reader.read_value(MAX_NESTING)?;
    reader.space();
    if reader.input.next().is_some() {
        return Err(JsonFault::Syntax);
    }
GUARDS
    Ok(value)
}

fn after_digits(input: &[u8]) -> Option<&[u8]> {
    let mut rest = input;
    while let [b'0'..=b'9', tail @ ..] = rest {
        rest = tail;
    }
    (rest.len() < input.len()).then_some(rest)
}

pub(super) fn number_syntax(token: &[u8]) -> bool {
    let digits = match token {
        [b'-', rest @ ..] => rest,
        _ => token,
    };
    let mut rest = if let [b'0', tail @ ..] = digits {
        tail
    } else if let Some(end) = after_digits(digits) {
        end
    } else {
        return false;
    };
    if let [b'.', decimal @ ..] = rest {
        let Some(end) = after_digits(decimal) else {
            return false;
        };
        rest = end;
    }
    if let [b'e' | b'E', exponent @ ..] = rest {
        let magnitude = match exponent {
            [b'+' | b'-', tail @ ..] => tail,
            _ => exponent,
        };
        return matches!(after_digits(magnitude), Some([]));
    }
    rest.is_empty()
}

impl JsonReader<'_> {
    fn space(&mut self) {
        while let Some(_space) = self
            .input
            .next_if(|ch| matches!(ch, ' ' | '\n' | '\t' | '\r'))
        {}
    }

    fn expect(&mut self, ch: char) -> Result<(), JsonFault> {
        self.input
            .next_if_eq(&ch)
            .map(|_| ())
            .ok_or(JsonFault::Syntax)
    }

    fn literal(&mut self, rest: &[char]) -> Result<(), JsonFault> {
        rest.iter().try_for_each(|&ch| self.expect(ch))
    }

    fn read_value(&mut self, depth: u8) -> Result<Value, JsonFault> {
        self.space();
        match self.input.next().ok_or(JsonFault::Syntax)? {
            'n' => self.literal(&['u', 'l', 'l']).map(|()| Value::Null),
            't' => self.literal(&['r', 'u', 'e']).map(|()| Value::Bool(true)),
            'f' => self.literal(&['a', 'l', 's', 'e']).map(|()| Value::Bool(false)),
            '"' => self.string().map(Value::String),
            '[' => self.array(depth.checked_sub(1).ok_or(JsonFault::Syntax)?),
            '{' => self.visit_map(depth.checked_sub(1).ok_or(JsonFault::Syntax)?),
            first @ ('-' | '0'..='9') => self.read_number(first),
            _ => Err(JsonFault::Syntax),
        }
    }

    fn array(&mut self, depth: u8) -> Result<Value, JsonFault> {
        let mut values = Vec::new();
        self.space();
        if self.input.next_if_eq(&']').is_none() {
            loop {
                values.push(self.read_value(depth)?);
                self.space();
                if self.input.next_if_eq(&']').is_some() {
                    break;
                }
                self.expect(',')?;
            }
        }
        Ok(Value::Array(values))
    }

    fn visit_map(&mut self, depth: u8) -> Result<Value, JsonFault> {
        let mut object = Map::new();
        self.space();
        if self.input.next_if_eq(&'}').is_none() {
            loop {
                self.expect('"')?;
                let name = self.string()?;
                self.space();
                self.expect(':')?;
                let value = self.read_value(depth)?;
                match object.entry(name) {
                    Entry::Vacant(entry) => {
                        entry.insert(value);
                    },
                    Entry::Occupied(_) => self.repeated = FLAG,
                }
                self.space();
                if self.input.next_if_eq(&'}').is_some() {
                    break;
                }
                self.expect(',')?;
                self.space();
            }
        }
        Ok(Value::Object(object))
    }

    fn read_number(&mut self, first: char) -> Result<Value, JsonFault> {
        let mut token = String::from(first);
        while let Some(ch) = self
            .input
            .next_if(|ch| matches!(ch, '0'..='9' | '+' | '-' | '.' | 'e' | 'E'))
        {
            token.push(ch);
        }
        if !number_syntax(token.as_bytes()) {
            return Err(JsonFault::Syntax);
        }
        if let Ok(number) = token.parse::<INTEGER>() {
            Ok(Value::from(number))
        } else {
            self.outside = true;
            Ok(Value::Null)
        }
    }

    fn string(&mut self) -> Result<String, JsonFault> {
        let mut text = String::new();
        loop {
            match self.input.next().ok_or(JsonFault::Syntax)? {
                '"' => return Ok(text),
                '\\' => text.push(self.escape()?),
                '\0'..='\u{1f}' => return Err(JsonFault::Syntax),
                ch => text.push(ch),
            }
        }
    }

    fn escape(&mut self) -> Result<char, JsonFault> {
        match self.input.next().ok_or(JsonFault::Syntax)? {
            ch @ ('"' | '\\' | '/') => Ok(ch),
            'b' => Ok('\u{8}'),
            'f' => Ok('\u{c}'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'u' => self.unicode_escape(),
            _ => Err(JsonFault::Syntax),
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonFault> {
        (0..4).try_fold(0_u32, |value, _| {
            let digit = self
                .input
                .next()
                .and_then(|ch| ch.to_digit(16))
                .ok_or(JsonFault::Syntax)?;
            Ok((value << 4) | digit)
        })
    }

    fn unicode_escape(&mut self) -> Result<char, JsonFault> {
        let unit = self.hex4()?;
        if !(0xd800..=0xdbff).contains(&unit) {
            return char::from_u32(unit).ok_or(JsonFault::Syntax);
        }
        self.expect('\\')?;
        self.expect('u')?;
        let low = self.hex4()?;
        if !(0xdc00..=0xdfff).contains(&low) {
            return Err(JsonFault::Syntax);
        }
        let offset = ((unit & 0x3ff) << 10) | (low & 0x3ff);
        offset
            .checked_add(0x1_0000)
            .and_then(char::from_u32)
            .ok_or(JsonFault::Syntax)
    }
}
"#;
