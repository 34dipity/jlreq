(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

exception Invalid of string
val unit_per_em : int
val max_amount : int
type klass = int
val is_class : klass -> bool
val has_adjacency : klass -> bool
val is_axis_class : klass -> bool
val klass_of_label : string -> klass
val row_label : klass -> string
val column_label : klass -> string
val amount_of_token : string -> int
type side = Before | After
type term = { term_amount : int; term_side : side; term_hang : bool; }
type cell =
    Blank
  | Prohibited
  | No_break of int list
  | Ruby_hang
  | Residual
  | Spacing of term list
  | Rigid of { amount : int; stage : int option; }
  | Movable of { amount : int; limit : int; two_valued : bool; stage : int; }
val split_on : string -> string -> string list
val cell_of_token : string -> cell
type matrix = {
  number : int;
  row_axis : klass array;
  column_axis : klass array;
  cells : (int, cell) Hashtbl.t;
  notes : (int, string) Hashtbl.t;
}
val matrix_of_tsv : int -> string -> matrix
val cell : matrix -> klass -> klass -> cell
val states : matrix -> klass -> klass -> bool
val note : matrix -> klass -> klass -> string option
val table1 : matrix
val table2 : matrix
val table3 : matrix
val table4 : matrix
val table5 : matrix
val table6 : matrix
type listing = {
  listing_class : klass;
  listing_key : int array;
  listing_key_text : string;
  remark_en : string;
  remark_ja : string;
}
val appendix_a : listing list
val appendix_a_listing : (string, listing) Hashtbl.t
val appendix_a_keys : (string, unit) Hashtbl.t
val appendix_a_remarks : (string * string) list
type fold = { fold_source : int; fold_target : int; fold_frame : string; }
val folding : fold list
val folding_map : (int, fold) Hashtbl.t
type range = { first : int; last : int; }
val ideographs : range list
type script_range = {
  script : string;
  script_first : int;
  script_last : int;
}
val scripts : script_range list
type class_entry = {
  entry_class : klass;
  name_en : string;
  name_ja : string;
  enumeration : string;
}
val classes : class_entry list
val questions : Tsv.t
val expect : string -> int -> int -> unit
val self_check : unit -> unit
