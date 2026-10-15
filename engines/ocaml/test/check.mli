(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

val ok : string -> bool -> unit
val equal_int : string -> expected:int -> actual:int -> unit
val equal_int64 : string -> expected:int64 -> actual:int64 -> unit
val equal_string : string -> expected:string -> actual:string -> unit
val equal_bool : string -> expected:bool -> actual:bool -> unit
val raises : string -> (unit -> 'a) -> unit
val returns : string -> (unit -> 'a) -> unit
val report : unit -> unit
