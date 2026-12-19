(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

exception Invalid of string
exception Break_inside_construct of int
type alignment = Start | Center | End | Justify
type break_kind = Allowed | Mandatory | Discretionary
type break_opportunity = { offset : int; kind : break_kind; }
type tab_alignment = Tab_start | Tab_center | Tab_end | Tab_character of int
type tab_stop = { position : int; tab_alignment : tab_alignment; }
type widow = No_widow | Minimum_clusters of int
type t = {
  text : Model.shaped_text;
  line_extent : int;
  on_grid : bool;
  breaks : break_opportunity array;
  constructs : Construct.t array;
  tab_stops : tab_stop array;
  first_line_indent : int;
  alignment : alignment;
  widow : widow;
  writing_mode : Model.writing_mode;
}
val is_mandatory : break_opportunity -> bool
val is_discretionary : break_opportunity -> bool
val is_line_tab : t -> int -> bool
val cluster_index_at_or_after : t -> int -> int
val is_math_token_cluster :
  Model.shaped_text -> Model.cluster -> bool
val break_blocked : t -> int -> bool
val build :
  text:Model.shaped_text ->
  line_extent:int ->
  ?breaks:break_opportunity list ->
  ?constructs:Construct.t list ->
  ?tab_stops:tab_stop list ->
  ?first_line_indent:int ->
  ?alignment:alignment ->
  ?widow:widow -> ?writing_mode:Model.writing_mode -> unit -> t
