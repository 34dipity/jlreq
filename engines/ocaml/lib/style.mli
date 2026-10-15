(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

exception Invalid of string
type exclusion = {
  owner_answer : string;
  other_question : string;
  other_answer : string;
}
type question = {
  name : string;
  permits : string list;
  profile_answers : (string * string) list;
  excludes : exclusion list;
}
val questions : question array
val count : int
type t
val of_profile : string -> t
val default : unit -> t
val answer : t -> string -> string
val check : t -> unit
val build : ?profile:string -> (string * string) list -> t
val kinsoku_level : t -> string
val reduction_table : t -> string
val line_end_punctuation : t -> string
val line_end_full_stop_comma : t -> string
val line_head_opening_bracket : t -> string
val ruby_overhang_kana : t -> string
val ruby_overhang_indent : t -> string
val ruby_alignment : t -> string
val ruby_group_distribution : t -> string
val ruby_jukugo_layout : t -> string
val iteration_mark_at_line_head : t -> string
val hanging_punctuation : t -> string
val grouped_numeral_before_western : t -> string
val sentence_medial_dividing_mark : t -> string
val inseparable_kind : t -> string
val japanese_latin_expansion_ceiling : t -> string
val expansion_order : t -> string
val adjustment_preference : t -> string
val remainder : t -> string
val unlisted_code_point : t -> string
val ambiguous_context : t -> string
val grouped_numeral_qualification : t -> string
val relaxation_mechanism : t -> string
val kinsoku_level_bit : t -> int
val reduction_matrix : t -> Tables.matrix
val self_check : unit -> unit
