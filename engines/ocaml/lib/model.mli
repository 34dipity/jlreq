(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

type frame = Full_em | Half_em | Proportional
type writing_mode = Horizontal_tb | Vertical_rl
type role =
    Text
  | Decimal_point
  | Digit_group_separator
  | Sentence_medial
  | Sentence_terminator
  | Grouped_numeral
  | Unit_symbol
  | Quantity_symbol
  | Formula
  | Warichu_bracket
type size = { inline : int; block : int; }
type cluster = {
  first : int;
  last : int;
  advance : int;
  size_override : size option;
  frame_override : frame option;
  role : role option;
}
type shaped_text = {
  source : string;
  size : size;
  frame : frame;
  clusters : cluster array;
}
val frame_name : frame -> string
val writing_mode_name : writing_mode -> string
val cluster_size : shaped_text -> cluster -> size
val cluster_frame : shaped_text -> cluster -> frame
val cluster_piece : shaped_text -> cluster -> string
val single_scalar : shaped_text -> cluster -> int option
val half_of : int -> int
val quarter_of : int -> int
val half_inline_size : shaped_text -> cluster -> int
val quarter_inline_size : shaped_text -> cluster -> int
