(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

type placement_origin = From_cluster of int | From_construct of int
type transform = Identity | Rotate_clockwise | Tate_chu_yoko
val transform_name : transform -> string
type placement = {
  origin : placement_origin;
  range : int * int;
  inline : int;
  block : int;
  advance : int;
  size : Model.size;
  frame : Model.frame;
  writing_mode : Model.writing_mode;
  transform : transform;
}
type attachment = {
  attachment_construct : int;
  attachment_range : int * int;
  attachment_inline : int;
  attachment_block : int;
  attachment_advance : int;
  attachment_size : Model.size;
  attachment_writing_mode : Model.writing_mode;
  attachment_transform : transform;
  attachment_symbol : int option;
}
type trim = {
  trim_cluster : int;
  trim_amount : int;
  trim_before : bool;
  trim_rule : string;
}
type line = {
  line_range : int * int;
  inline_origin : int;
  block_origin : int;
  inline_extent : int;
  block_extent : int;
  clusters : placement list;
  attachments : attachment list;
  trims : trim list;
}
type severity = Info | Warning | Error
val severity_name : severity -> string
type diagnostic = {
  code : string;
  severity : severity;
  diagnostic_range : (int * int) option;
  jlreq : string;
}
type t = { lines : line list; diagnostics : diagnostic list; }
val empty : t
val overfull : int * int -> diagnostic
val widow : int * int -> diagnostic
val frame_contradicts_advance : int * int -> diagnostic
