(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

val units_per_em : int

exception Invalid of string

val opening_bracket : int
val closing_bracket : int
val middle_dot : int
val full_stop : int
val comma : int
val inseparable : int
val ideographic_space : int
val math_symbol : int
val math_operator : int
val ideograph : int
val warichu_opening_bracket : int
val warichu_closing_bracket : int

type remark

val remark_of_text : string -> remark
val in_ranges : Tables.range list -> int -> bool
val is_hiragana : int -> bool
val is_katakana : int -> bool
val single_has_class : int -> int -> bool
val class_of :
  piece:string ->
  frame:Model.frame ->
  role:Model.role option ->
  writing_mode:Model.writing_mode ->
  unlisted_is_ideographic:bool ->
  highest_ambiguous_class:bool -> grouped_numeral_requires_role:bool -> int
val is_pair : int -> int -> bool
val scale_spec_units : int -> int -> int
val table_one_space_components :
  before:int ->
  after:int ->
  before_size:Model.size ->
  after_size:Model.size ->
  before_solid:bool -> after_solid:bool -> int * int
val table_one_space :
  before:int ->
  after:int ->
  before_size:Model.size ->
  after_size:Model.size -> before_solid:bool -> after_solid:bool -> int
val table_one_is_blank : before:int -> after:int -> bool

type ruby_hang = No_hang | Hang_character | Hang_space of Tables.side

val table_one_ruby_hang : before:int -> after:int -> ruby_hang

type break_cell = { break_prohibited : bool; break_levels : int }

val table_two_cell : int -> int -> break_cell option

type ranged_cell = {
  ranged_limit : int option;
  ranged_two_valued : bool;
  ranged_residual : bool;
  ranged_stage : int;
}

val ranged_cell : Tables.matrix -> int -> int -> ranged_cell option
