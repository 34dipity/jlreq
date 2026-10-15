(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

(** What composition produces.

    A [Layout] is lines and diagnostics, and both are geometry: every number here is a bounded [i32] in the caller's unit, and a renderer needs nothing else to draw the paragraph.

    Three conventions are worth naming.

    {b Inline and block are logical.}
    In horizontal writing inline runs left and block runs down; in vertical writing inline runs down and block runs right to left, which is why a vertical line's [block_origin] is negative.
    Nothing in this module knows which is which -- the pipeline decides, and the placement carries its own [writing_mode] so a rotated run can be drawn without the caller reconstructing the context.

    {b The diagnostic vocabulary is three codes.}
    [layout.overfull] is a line wider than the measure after every adjustment the style permits, [layout.widow] is a last line with fewer placements than the caller asked for, and [layout.frame-contradicts-advance] is a cluster whose declared frame holds a space its advance has no room for.
    Anything a caller got wrong is refused before composition and never appears here.

    {b A number is exact until it is reported.}
    Composition computes every number exactly, and each one is clamped into the [i32] range on its way here, from its own exact value and from nothing already clamped; a line is [layout.overfull] by its exact width, not by the [inline_extent] reported for it (docs/decisions/integer-contract-edges.md). *)

type placement_origin =
  | From_cluster of int  (** The ordinal of a cluster of the paragraph's text. *)
  | From_construct of int  (** The ordinal of a construct. *)

type transform =
  | Identity
  | Rotate_clockwise
  | Tate_chu_yoko

let transform_name = function
  | Identity -> "identity"
  | Rotate_clockwise -> "rotate-clockwise"
  | Tate_chu_yoko -> "tate-chu-yoko"

type placement = {
  origin : placement_origin;
  range : int * int;
  inline : int;
  block : int;
  advance : int;
      (** The advance the cluster contributes {i before} line adjustment: its own shaped advance plus the space Table 1 puts after it.
          The distance to the next placement can be smaller, because reduction is applied to the cursor and not to the advance -- a caller drawing a reduced line reads the next placement's [inline] rather than adding this. *)
  size : Model.size;
  frame : Model.frame;
  writing_mode : Model.writing_mode;
  transform : transform;
}

type attachment = {
  attachment_construct : int;
  attachment_range : int * int;
  attachment_inline : int;
  attachment_block : int;
  attachment_advance : int;
  attachment_size : Model.size;
  attachment_writing_mode : Model.writing_mode;
  attachment_transform : transform;
  attachment_symbol : int option;
      (** The repeated scalar of an emphasis run, or [None].
          The protocol requires the field and permits it to be null; absence and null are different messages there. *)
}

(** One conditional space the composer found inside a caller's advance and took out of it (§3.1.2, docs/adr/0017-normalized-line-geometry.md). *)
type trim = {
  trim_cluster : int;
  trim_amount : int;
  trim_before : bool;
  trim_rule : string;
}

type line = {
  line_range : int * int;
  inline_origin : int;
  block_origin : int;
  inline_extent : int;
  block_extent : int;
  clusters : placement list;
  attachments : attachment list;
  trims : trim list;
}

type severity =
  | Info
  | Warning
  | Error

let severity_name (severity : severity) =
  match severity with Info -> "info" | Warning -> "warning" | Error -> "error"

type diagnostic = {
  code : string;
  severity : severity;
  diagnostic_range : (int * int) option;
  jlreq : string;  (** The section the diagnostic is about. *)
}

type t = {
  lines : line list;
  diagnostics : diagnostic list;
}

let empty : t = { lines = []; diagnostics = [] }

(** A line wider than the measure, after every adjustment the style permits.

    The width is the line's exact width, which its [inline_extent] is only clamped from (docs/decisions/integer-contract-edges.md). *)
let overfull (range : int * int) : diagnostic =
  { code = "layout.overfull"; severity = Warning; diagnostic_range = Some range; jlreq = "3.8.1" }

(** A paragraph's last line holding fewer clusters than its widow minimum, over that line's own range.

    It cites §3.5.4 and nothing else, because the minimum is §3.5.4's "given number of characters" and no other section states anything about how many a last line holds (docs/decisions/widow-threshold.md, question 5). *)
let widow (range : int * int) : diagnostic =
  { code = "layout.widow"; severity = Warning; diagnostic_range = Some range; jlreq = "3.5.4" }

(** A cluster of class cl-01, cl-02, cl-05, cl-06 or cl-07 on the full-em frame whose advance is at most its half em, rounded up, over that cluster's own range.

    It cites §3.1.2, whose conditional space the frame says the advance holds and the advance has no room for; the cluster keeps its whole advance and nothing is trimmed from it (docs/decisions/frame-normalization.md, "A frame with no room for its space"). *)
let frame_contradicts_advance (range : int * int) : diagnostic =
  {
    code = "layout.frame-contradicts-advance";
    severity = Warning;
    diagnostic_range = Some range;
    jlreq = "3.1.2";
  }
