(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

let solid_boundary (before : int) (after : int) : bool =
  (before = 27 && after = 27) || (before = 24 && after = 24)

let interior_weight (protected : bool) (weight : int) : int =
  if protected then 0 else weight

let outer_fallback (has_protected_pair : bool) (has_open_site : bool) : bool =
  has_protected_pair && not has_open_site

let annotation_transform (mode : Model.writing_mode) (frame : Model.frame) : Layout.transform =
  if mode = Model.Vertical_rl && frame = Model.Proportional then Layout.Rotate_clockwise
  else Layout.Identity

let attachment_order (left : Layout.attachment) (right : Layout.attachment) : int =
  if left.Layout.attachment_construct < right.Layout.attachment_construct then -1
  else if left.Layout.attachment_construct = right.Layout.attachment_construct then 0
  else 1
