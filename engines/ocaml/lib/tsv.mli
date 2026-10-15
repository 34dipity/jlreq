(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

exception Invalid of string
type t = { header : string array; rows : string array list; }
val unescape : string -> string
val parse : string -> t
val column : t -> string -> int
val row_count : t -> int
val field : string array -> int -> string
