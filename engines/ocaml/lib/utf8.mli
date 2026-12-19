(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

exception Malformed of string
val lead_length : int -> int option
val is_boundary : string -> int -> bool
val decode : string -> int -> int * int
val fold :
  ('a -> offset:int -> code:int -> width:int -> 'a) -> 'a -> string -> 'a
val scalars : string -> int list
val length : string -> int
val is_valid : string -> bool
val encode : Buffer.t -> int -> unit
val of_scalar : int -> string
val single_scalar : string -> int option
