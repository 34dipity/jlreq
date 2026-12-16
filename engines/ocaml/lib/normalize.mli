(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

exception Invalid of string
val check_measurements : Model.shaped_text -> unit
val check : Model.shaped_text -> unit
