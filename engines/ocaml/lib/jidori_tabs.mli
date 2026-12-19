(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

type exposure = Unaffected | Whole | Half of bool

val reservation : required:int -> gap:int -> exposure -> int
