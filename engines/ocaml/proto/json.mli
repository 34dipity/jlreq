(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

type t =
  | Null
  | Bool of bool
  | Int of int64
  | String of string
  | Array of t list
  | Object of (string * t) list

exception Invalid of string

val string_value : t -> string option
val integer_value : t -> int64 option
val array_value : t -> t list option
val object_value : t -> (string * t) list option
val is_null : t -> bool
val is_space : char -> bool
val parse : ?number:int -> string -> t
val to_string : t -> string
val member : string -> t -> t option
val has : string -> t -> bool
val names : t -> string list
val member_string : string -> t -> string option
val member_object : string -> t -> t option
val canonical : t -> t
val of_int : int -> t
val empty_object : t
