(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

type ruby_kind = Mono | Group | Jukugo
type ruby_run = { run_base : int * int; run_annotation : int * int; }
type kind =
    Ruby of { ruby_kind : ruby_kind; annotation : Model.shaped_text;
      runs : ruby_run list;
    }
  | Tate_chu_yoko
  | Warichu
  | Formula
  | Emphasis_dots of { mark : int; }
  | Furiwake of { columns : int; line_gap : int; }
  | Jidori of { cells : int; }
  | Reference_mark of { annotation : Model.shaped_text; }
  | Script of { annotation : Model.shaped_text; }
type t = { range : int * int; kind : kind; }
val structural_class : t array -> int * int -> int option
val is_math_symbol : int -> bool
val is_math_operator : int -> bool
val is_math_token : int -> bool
