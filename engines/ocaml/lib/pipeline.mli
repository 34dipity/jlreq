(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

val apportion : int64 -> int array -> int64 array -> string -> int64 array
val line_head_indent :
  Paragraph.t ->
  Style.t -> line_start:int -> line_end:int -> line_index:int -> int
val reclassified_break_class : Style.t -> int -> int option -> int
val break_is_legal : Paragraph.t -> Style.t -> int -> bool
val ruby_shares : int -> int list -> string -> int array
val phonetic_shares : int -> int list -> string -> int array

type cost = { overrun : int; rest : int }

val add_cost : cost -> cost -> cost
val cost_precedes : cost -> cost -> bool
val line_overrun : width:int64 -> measure:int64 -> int
val shortfall_parts : em:int -> width:int64 -> measure:int64 -> int
val line_badness : int -> bool -> string -> int
val discretionary_charge : int
val warichu_charge_per_cluster : int
val formula_charge_before_operator : int
val formula_charge_elsewhere : int
val widow_charge_per_cluster : int
val formula_break_penalty : Paragraph.t -> int -> int

type candidate = {
  candidate_offset : int;
  candidate_mandatory : bool;
  candidate_discretionary : bool;
}

val prepare_candidates : Paragraph.t -> candidate array
val paragraph_search_work : Paragraph.t -> Style.t -> candidate array -> int
val line_cost :
  Paragraph.t ->
  Style.t ->
  Paragraph.widow ->
  start:candidate -> finish:candidate -> line_index:int -> is_last:bool -> cost
exception Transition_limit

(** Raise [Transition_limit] if the paragraph exceeds the shared search budget. *)
val compose : Paragraph.t -> Style.t -> Layout.t

val interlinear_before : Paragraph.t -> Layout.line -> int
val body_depth : Paragraph.t -> Layout.line -> int
val page_depth : Paragraph.t -> Style.t -> start:int -> finish:int -> line_index:int -> is_last:bool -> int
val render_measures : Paragraph.t -> Style.t -> (int * int * int) array -> Layout.t
