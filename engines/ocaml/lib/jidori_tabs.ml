(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

type exposure = Unaffected | Whole | Half of bool

let reservation ~(required : int) ~(gap : int) (exposure : exposure) : int =
  if required <= gap then 0
  else
    match exposure with
    | Unaffected -> required - gap
    | Whole -> required
    | Half odd -> min required ((2 * (required - gap)) + if odd then 1 else 0)
