(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

val i64_max : int64
val i64_min : int64
val sadd : int64 -> int64 -> int64
val ssub : int64 -> int64 -> int64
val smul : int64 -> int64 -> int64
val sneg : int64 -> int64
val sabs : int64 -> int64
val div_trunc : int64 -> int64 -> int64
val rem_trunc : int64 -> int64 -> int64
val i32_min : int
val i32_max : int
val i32_min_64 : int64
val i32_max_64 : int64
val clamp_i32 : int64 -> int
val i32_add : int -> int -> int
val i32_sub : int -> int -> int
val is_i32 : int -> bool
val usub : int -> int -> int
val uadd : int -> int -> int
val cost_ceiling : int
val cadd : int -> int -> int
val cmul : int -> int -> int
