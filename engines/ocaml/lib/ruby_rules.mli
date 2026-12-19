(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

val solid_boundary : int -> int -> bool
val interior_weight : bool -> int -> int
val outer_fallback : bool -> bool -> bool
val annotation_transform : Model.writing_mode -> Model.frame -> Layout.transform
val attachment_order : Layout.attachment -> Layout.attachment -> int
