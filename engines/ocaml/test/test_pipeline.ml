(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

(** {!Jlreq.Pipeline}: the cost function's boundaries, the validation boundary, line adjustment, and one paragraph composed end to end.

    The cost is checked here term by term because its source is not JLReq or [spec/] but a reading, docs/decisions/line-break-cost.md, and the checks restate that page's own figures, its worked example included.
    A conformance case that breaks in the wrong place would say only that the paragraph came out wrong; these say which term moved.
    Two paragraphs that once set a line narrower than its clusters' own advances, one whose opening bracket [pattern-3] pulled before the origin and one that opens at a Western word space before an opening bracket under Table 3, now hold the line heads docs/decisions/nothing-before-the-line-head.md states: each line is costed at the width it is set at, nothing stands before its origin, and a line that cannot fit runs past the measure where the caller's breaks leave no other.
    The page's third line head, the one em a sentence-final mark carries to a line head, is held beside them twice, before a middle dot under Table 4 and on a justified line that stays tentsuki, and pattern 3's clamp is held across first-line indents directly.

    §3.8.4's expansion ladder is checked here for a related reason.
    The built-in suite reaches it only on single-boundary lines, where the ladder's stages are indistinguishable from handing the shortfall to that boundary.
    Every check below is a line with two or three. *)

open Jlreq

let em = { Model.inline = 1000; Model.block = 1000 }

let cluster ?size ?frame ?role first last advance =
  {
    Model.first;
    Model.last;
    Model.advance;
    Model.size_override = size;
    Model.frame_override = frame;
    Model.role;
  }

let text ?(size = em) ?(frame = Model.Full_em) source clusters =
  { Model.source; Model.size; Model.frame; Model.clusters = Array.of_list clusters }


type piece = {
  at : string;  (** The cluster's own source text. *)
  advance : int;
  own_frame : Model.frame option;
  own_role : Model.role option;
  own_size : Model.size option;
}

let p ?frame ?role ?size ?(advance = 1000) at =
  { at; advance; own_frame = frame; own_role = role; own_size = size }

let kanji = "\xe2\x80\xbb"
let ideographic_space = "\xe3\x80\x80"
let katakana = "\xe3\x82\xa2"
let unit_sign = "\xe2\x84\xa7"
let celsius = "\xe2\x84\x83"
let kunoji_upper = "\xe3\x80\xb3"
let kunoji_lower = "\xe3\x80\xb5"
let em_dash = "\xe2\x80\x94"
let ellipsis = "\xe2\x80\xa6"

(** Where each line's clusters land, for a paragraph broken at one stated point.

    [break_after] is a cluster count: the request states a mandatory break there, so what precedes it is a line that is not the paragraph's last and is therefore the one §3.8.4 may open up. *)
let placed ?(paragraph_frame = Model.Full_em) ?(alignment = Paragraph.Justify)
    ?(style = Style.default ()) ~(extent : int) ~(break_after : int) (pieces : piece list) :
    int list list =
  let source = String.concat "" (List.map (fun piece -> piece.at) pieces) in
  let clusters, offsets, _ =
    List.fold_left
      (fun (clusters, offsets, start) piece ->
        let stop = start + String.length piece.at in
        ( cluster ?size:piece.own_size ?frame:piece.own_frame ?role:piece.own_role start stop
            piece.advance
          :: clusters,
          stop :: offsets,
          stop ))
      ([], [], 0) pieces
  in
  let breaks =
    match List.nth_opt (List.rev offsets) (break_after - 1) with
    | Some offset -> [ { Paragraph.offset; Paragraph.kind = Paragraph.Mandatory } ]
    | None -> []
  in
  let paragraph =
    Paragraph.build
      ~text:(text ~frame:paragraph_frame source (List.rev clusters))
      ~line_extent:extent ~breaks ~alignment ()
  in
  List.map
    (fun (line : Layout.line) ->
      List.map (fun (placement : Layout.placement) -> placement.Layout.inline)
        line.Layout.clusters)
    (Pipeline.compose paragraph style).Layout.lines

let first_line (lines : int list list) : string =
  match lines with
  | line :: _ -> String.concat " " (List.map string_of_int line)
  | [] -> "no line"

let ceiling (answer : string) : Style.t =
  Style.build [ ("adjustment.japanese_latin_expansion_ceiling", answer) ]


let opening_bracket = "\xe3\x80\x88"
let closing_bracket = "\xe3\x80\x89"
let middle_dot = "\xe3\x83\xbb"
let full_stop = "\xe3\x80\x82"
let ideographic_comma = "\xe3\x80\x81"
let hyphen = "\xe2\x80\x90"

(** U+65E5, an ideograph (cl-19). *)
let ideograph = "\xe6\x97\xa5"

(** U+FF1F FULLWIDTH QUESTION MARK, a dividing punctuation mark (cl-04). *)
let question_mark = "\xef\xbc\x9f"

(** The paragraph built from [pieces], with each named piece range covered by a tate-chu-yoko construct.

    [runs] and [breaks] are stated in {i piece} indices rather than byte offsets,
    because every check below is about which cluster went where and none of them is about UTF-8. *)
let compose_pieces ?(mode = Model.Vertical_rl) ?(style = Style.default ())
    ?(alignment = Paragraph.Start) ?(runs : (int * int) list = [])
    ?(breaks : (int * Paragraph.break_kind) list = []) ~(extent : int) (pieces : piece list) :
    Layout.t =
  let source = String.concat "" (List.map (fun piece -> piece.at) pieces) in
  let bounds = Array.make (List.length pieces + 1) 0 in
  let clusters, _ =
    List.fold_left
      (fun (clusters, start) piece ->
        let index = List.length clusters in
        let stop = start + String.length piece.at in
        bounds.(index) <- start;
        bounds.(index + 1) <- stop;
        ( cluster ?size:piece.own_size ?frame:piece.own_frame ?role:piece.own_role start stop
            piece.advance
          :: clusters,
          stop ))
      ([], 0) pieces
  in
  let constructs =
    List.map
      (fun (first, last) ->
        { Construct.range = (bounds.(first), bounds.(last)); Construct.kind = Construct.Tate_chu_yoko })
      runs
  in
  let breaks =
    List.map
      (fun (index, kind) -> { Paragraph.offset = bounds.(index); Paragraph.kind = kind })
      breaks
  in
  let paragraph =
    Paragraph.build ~text:(text source (List.rev clusters)) ~line_extent:extent ~breaks
      ~constructs ~alignment ~writing_mode:mode ()
  in
  Pipeline.compose paragraph style

(** One placement as [inline:block:advance:mode/transform] -- where it went, what it contributed, and the two fields §3.2's orientation decides. *)
let show_placement (placement : Layout.placement) : string =
  Printf.sprintf "%d:%d:%d:%s/%s" placement.Layout.inline placement.Layout.block
    placement.Layout.advance
    (Model.writing_mode_name placement.Layout.writing_mode)
    (Layout.transform_name placement.Layout.transform)

(** One line as [(inline extent/block extent) placement...]. *)
let show_line (line : Layout.line) : string =
  Printf.sprintf "(%d/%d) %s" line.Layout.inline_extent line.Layout.block_extent
    (String.concat " " (List.map show_placement line.Layout.clusters))

let lines_of (layout : Layout.t) : string =
  String.concat " | " (List.map show_line layout.Layout.lines)

let vertical ?mode ?style ?alignment ?runs ?breaks ~extent pieces : string =
  lines_of (compose_pieces ?mode ?style ?alignment ?runs ?breaks ~extent pieces)


(** Compose a line of [pieces] with one ruby construct over the base pieces from [base_first], one entry of [runs] per run of the reading: how many base pieces that run covers and how many ruby characters it carries. *)
let compose_ruby ?(mode = Model.Horizontal_tb) ?(style = Style.default ()) ?(indent = 0)
    ?(reading_em = 500) ?(breaks : int list = []) ?(extra_constructs : Construct.t list = [])
    ?(tab_stops : Paragraph.tab_stop list = []) ~(kind : Construct.ruby_kind)
    ~(base_first : int) ~(runs : (int * int) list) ~(extent : int) (pieces : piece list) :
    Layout.t =
  let source = String.concat "" (List.map (fun piece -> piece.at) pieces) in
  let bounds = Array.make (List.length pieces + 1) 0 in
  let clusters, _ =
    List.fold_left
      (fun (clusters, start) piece ->
        let index = List.length clusters in
        let stop = start + String.length piece.at in
        bounds.(index) <- start;
        bounds.(index + 1) <- stop;
        ( cluster ?size:piece.own_size ?frame:piece.own_frame ?role:piece.own_role start stop
            piece.advance
          :: clusters,
          stop ))
      ([], 0) pieces
  in
  let letters =
    [|
      "\xe3\x81\xab"; "\xe3\x81\xbb"; "\xe3\x82\x93"; "\xe3\x81\x94"; "\xe3\x81\x8b";
      "\xe3\x81\xaa"; "\xe3\x81\x98"; "\xe3\x81\xbe";
    |]
  in
  let annotations = List.fold_left (fun sum (_, count) -> sum + count) 0 runs in
  let reading =
    String.concat "" (List.init annotations (fun index -> letters.(index mod Array.length letters)))
  in
  let annotation =
    text
      ~size:{ Model.inline = reading_em; Model.block = reading_em }
      reading
      (List.init annotations (fun index -> cluster (index * 3) ((index + 1) * 3) reading_em))
  in
  let base, mark, entries =
    List.fold_left
      (fun (base, mark, out) (width, count) ->
        ( base + width,
          mark + count,
          {
            Construct.run_base = (bounds.(base), bounds.(base + width));
            Construct.run_annotation = (mark * 3, (mark + count) * 3);
          }
          :: out ))
      (base_first, 0, []) runs
  in
  ignore mark;
  let construct =
    {
      Construct.range = (bounds.(base_first), bounds.(base));
      Construct.kind = Construct.Ruby { ruby_kind = kind; annotation; runs = List.rev entries };
    }
  in
  let paragraph =
    Paragraph.build ~text:(text source (List.rev clusters)) ~line_extent:extent
      ~breaks:
        (List.map
           (fun index -> { Paragraph.offset = bounds.(index); Paragraph.kind = Paragraph.Allowed })
           breaks)
      ~constructs:(construct :: extra_constructs) ~tab_stops ~first_line_indent:indent
      ~writing_mode:mode ()
  in
  Pipeline.compose paragraph style

(** One attachment as [inline:block:advance]. *)
let show_attachment (attachment : Layout.attachment) : string =
  Printf.sprintf "%d:%d:%d" attachment.Layout.attachment_inline
    attachment.Layout.attachment_block attachment.Layout.attachment_advance

(** The reading of the first line, and where the line's own clusters went. *)
let ruby_of (layout : Layout.t) : string =
  match layout.Layout.lines with
  | [] -> "no line"
  | line :: _ ->
    Printf.sprintf "(%d/%d) [%s] [%s]" line.Layout.inline_extent line.Layout.block_extent
      (String.concat " "
         (List.map
            (fun (placement : Layout.placement) ->
              Printf.sprintf "%d+%d" placement.Layout.inline placement.Layout.advance)
            line.Layout.clusters))
      (String.concat " " (List.map show_attachment line.Layout.attachments))

let ruby ?mode ?style ?indent ?reading_em ~kind ~base_first ~runs ~extent pieces : string =
  ruby_of (compose_ruby ?mode ?style ?indent ?reading_em ~kind ~base_first ~runs ~extent pieces)


(** A construct over a half-open range of {i piece} indices, stated the way the checks below want to read it rather than the way the protocol carries it. *)
type built =
  | Emphasis of int * int * string
  | Ornament of string * int * int * int  (** kind, first, last, ruby characters. *)
  | Warichu of int * int
  | Furiwake of int * int * int * int  (** first, last, columns, line gap. *)
  | Jidori of int * int * int  (** first, last, cells. *)
  | Formula of int * int

let annotation_of (count : int) (em : int) : Model.shaped_text =
  let letters =
    [|
      "\xe3\x81\xab"; "\xe3\x81\xbb"; "\xe3\x82\x93"; "\xe3\x81\x94"; "\xe3\x81\x8b";
      "\xe3\x81\xaa";
    |]
  in
  text
    ~size:{ Model.inline = em; Model.block = em }
    (String.concat "" (List.init count (fun index -> letters.(index mod Array.length letters))))
    (List.init count (fun index -> cluster (index * 3) ((index + 1) * 3) em))

(** The paragraph of [pieces] carrying [constructs], stated in piece indices, and the byte offset each piece starts at, the source's length last; its em is [size], a thousand units unless stated. *)
let built_paragraph ?(mode = Model.Horizontal_tb) ?(alignment = Paragraph.Start)
    ?(breaks : (int * Paragraph.break_kind) list = []) ?(tab_stops : Paragraph.tab_stop list = [])
    ?(widow = Paragraph.No_widow) ?(indent = 0) ?(size = em) ~(extent : int)
    ~(constructs : built list) (pieces : piece list) : Paragraph.t * int array =
  let source = String.concat "" (List.map (fun piece -> piece.at) pieces) in
  let bounds = Array.make (List.length pieces + 1) 0 in
  let clusters, _ =
    List.fold_left
      (fun (clusters, start) piece ->
        let index = List.length clusters in
        let stop = start + String.length piece.at in
        bounds.(index) <- start;
        bounds.(index + 1) <- stop;
        ( cluster ?size:piece.own_size ?frame:piece.own_frame ?role:piece.own_role start stop
            piece.advance
          :: clusters,
          stop ))
      ([], 0) pieces
  in
  let built (item : built) : Construct.t =
    let range first last = (bounds.(first), bounds.(last)) in
    match item with
    | Emphasis (first, last, mark) ->
      {
        Construct.range = range first last;
        Construct.kind =
          Construct.Emphasis_dots { mark = fst (Utf8.decode mark 0) };
      }
    | Ornament (kind, first, last, count) ->
      let annotation = annotation_of count 500 in
      {
        Construct.range = range first last;
        Construct.kind =
          (if String.equal kind "script" then Construct.Script { annotation; position = Construct.Superscript }
           else Construct.Reference_mark { annotation });
      }
    | Warichu (first, last) ->
      { Construct.range = range first last; Construct.kind = Construct.Warichu }
    | Furiwake (first, last, columns, line_gap) ->
      {
        Construct.range = range first last;
        Construct.kind = Construct.Furiwake { columns; line_gap };
      }
    | Jidori (first, last, cells) ->
      { Construct.range = range first last; Construct.kind = Construct.Jidori { cells } }
    | Formula (first, last) ->
      { Construct.range = range first last; Construct.kind = Construct.Formula }
  in
  let paragraph =
    Paragraph.build ~text:(text ~size source (List.rev clusters)) ~line_extent:extent
      ~breaks:
        (List.map
           (fun (index, kind) -> { Paragraph.offset = bounds.(index); Paragraph.kind })
           breaks)
      ~constructs:(List.map built constructs) ~tab_stops ~first_line_indent:indent ~alignment
      ~widow ~writing_mode:mode ()
  in
  (paragraph, bounds)

(** Compose a line of [pieces] carrying [constructs], stated in piece indices. *)
let compose_built ?mode ?(style = Style.default ()) ?alignment ?breaks ?tab_stops ?widow ?indent
    ?size ~(extent : int) ~(constructs : built list) (pieces : piece list) : Layout.t =
  let paragraph, _ =
    built_paragraph ?mode ?alignment ?breaks ?tab_stops ?widow ?indent ?size ~extent ~constructs
      pieces
  in
  Pipeline.compose paragraph style

(** Whether {!Pipeline.break_is_legal} lets a line break before piece [index] of [pieces], with [constructs] over them. *)
let breaks_before ~(style : Style.t) ?(constructs : built list = []) (index : int)
    (pieces : piece list) : bool =
  let paragraph, bounds = built_paragraph ~extent:1000 ~constructs pieces in
  Pipeline.break_is_legal paragraph style bounds.(index)

(** Every line as [(inline extent/block extent) [inline:block+advance ...]
    [attachments]],
    which is the whole of what a stacked structure decides. *)
let built_of (layout : Layout.t) : string =
  String.concat " | "
    (List.map
       (fun (line : Layout.line) ->
         Printf.sprintf "(%d/%d) [%s] [%s]" line.Layout.inline_extent line.Layout.block_extent
           (String.concat " "
              (List.map
                 (fun (placement : Layout.placement) ->
                   Printf.sprintf "%d:%d+%d" placement.Layout.inline placement.Layout.block
                     placement.Layout.advance)
                 line.Layout.clusters))
           (String.concat " " (List.map show_attachment line.Layout.attachments)))
       layout.Layout.lines)

let built ?mode ?style ?alignment ?breaks ?tab_stops ?widow ?indent ~extent ~constructs pieces :
    string =
  built_of
    (compose_built ?mode ?style ?alignment ?breaks ?tab_stops ?widow ?indent ~extent ~constructs
       pieces)

(** The diagnostics a layout carries, as their codes. *)
let codes_of (layout : Layout.t) : string =
  String.concat " "
    (List.map (fun (item : Layout.diagnostic) -> item.Layout.code) layout.Layout.diagnostics)

(** The diagnostics a layout carries, each as [code severity [start,end] address], the whole of what the protocol reports about one. *)
let diagnostics_of (layout : Layout.t) : string =
  String.concat " | "
    (List.map
       (fun (item : Layout.diagnostic) ->
         Printf.sprintf "%s %s %s %s" item.Layout.code
           (Layout.severity_name item.Layout.severity)
           (match item.Layout.diagnostic_range with
            | Some (first, last) -> Printf.sprintf "[%d,%d]" first last
            | None -> "-")
           item.Layout.jlreq)
       layout.Layout.diagnostics)

(** One of §3.6.2's stops. *)
let at ?(alignment = Paragraph.Tab_start) (position : int) : Paragraph.tab_stop =
  { Paragraph.position; Paragraph.tab_alignment = alignment }

let compose_json (envelope : string) : string =
  match Jlreq_proto.Protocol.request_of_line envelope with
  | Some request -> Jlreq_proto.Json.to_string (Jlreq_proto.Protocol.answer request)
  | None -> "the line was blank"

let envelope (id : string) (request : string) : string =
  Printf.sprintf "{\"protocol\":%S,\"spec\":%S,\"id\":%S,\"request\":%s}"
    Jlreq_proto.Protocol.protocol Jlreq_proto.Protocol.spec id request

(** docs/decisions/line-break-cost.md's worked example: three ideographs of 718, 2 and 619 at 720 to the em on a measure of 720, with a break after the first and after the second, every length multiplied by [scale]. *)
let worked_paragraph ?(scale = 1) ?(widow = Paragraph.No_widow) ?(first_break = Paragraph.Allowed)
    () : Paragraph.t =
  Paragraph.build
    ~text:
      (text
         ~size:{ Model.inline = 720 * scale; Model.block = 720 * scale }
         "\xe4\xba\x9c\xe4\xbb\xa5\xe5\xae\x87"
         [ cluster 0 3 (718 * scale); cluster 3 6 (2 * scale); cluster 6 9 (619 * scale) ])
    ~line_extent:(720 * scale)
    ~breaks:
      [
        { Paragraph.offset = 3; Paragraph.kind = first_break };
        { Paragraph.offset = 6; Paragraph.kind = Paragraph.Allowed };
      ]
    ~alignment:Paragraph.Start ~widow ()

(** Each line of a composed paragraph as the byte range it holds. *)
let ranges_of (layout : Layout.t) : string =
  String.concat " | "
    (List.map
       (fun (line : Layout.line) ->
         let first, last = line.Layout.line_range in
         Printf.sprintf "%d-%d" first last)
       layout.Layout.lines)

(** One line's cost as the page writes it, [(v, r)]: the line from candidate [start] to candidate [finish] of [paragraph], the last one when [finish] is the end of the text. *)
let line_cost_of ?(style = Style.default ()) ?(widow = Paragraph.No_widow) (paragraph : Paragraph.t)
    (start : int) (finish : int) : string =
  let candidates = Pipeline.prepare_candidates paragraph in
  let cost =
    Pipeline.line_cost paragraph style widow ~start:candidates.(start) ~finish:candidates.(finish)
      ~line_index:(if start = 0 then 0 else 1)
      ~is_last:(finish + 1 = Array.length candidates)
  in
  Printf.sprintf "(%d, %d)" cost.Pipeline.overrun cost.Pipeline.rest

(** U+3005 IDEOGRAPHIC ITERATION MARK, cl-09, which §C.2 note 1 reclassifies as cl-19. *)
let ideographic_iteration_mark = "\xe3\x80\x85"

(** U+309D HIRAGANA ITERATION MARK, cl-09, which no note reclassifies. *)
let hiragana_iteration_mark = "\xe3\x82\x9d"

(** U+2116 NUMERO SIGN, a prefixed abbreviation (cl-12). *)
let numero_sign = "\xe2\x84\x96"

(** U+FF1A FULLWIDTH COLON, a middle dot (cl-05) other than U+30FB. *)
let colon = "\xef\xbc\x9a"

(** U+30FC KATAKANA-HIRAGANA PROLONGED SOUND MARK, cl-10. *)
let prolonged_sound_mark = "\xe3\x83\xbc"

(** U+FF08 FULLWIDTH LEFT PARENTHESIS: cl-01, and cl-28 where the caller declares it a warichu's bracket. *)
let left_parenthesis = "\xef\xbc\x88"

(** U+FF09 FULLWIDTH RIGHT PARENTHESIS: cl-02, and cl-29 where the caller declares it a warichu's bracket. *)
let right_parenthesis = "\xef\xbc\x89"

(** A style at [level] answering [mechanism] to [kinsoku.relaxation_mechanism] and [iteration] to [kinsoku.iteration_mark_at_line_head], with very strict's forced answer to [kinsoku.grouped_numeral_before_western]. *)
let kinsoku ~(iteration : string) (level : string) (mechanism : string) : Style.t =
  Style.build
    ([
       ("kinsoku.level", level);
       ("kinsoku.relaxation_mechanism", mechanism);
       ("kinsoku.iteration_mark_at_line_head", iteration);
     ]
    @
    if String.equal level "very-strict" then
      [ ("kinsoku.grouped_numeral_before_western", "unbreakable") ]
    else [])

(** Every combination of level, mechanism and iteration answer a request may state, very strict with [reclassify] being the one §C.3 excludes. *)
let kinsoku_combinations : (string * string * string) list =
  List.concat_map
    (fun level ->
      List.concat_map
        (fun mechanism ->
          if String.equal level "very-strict" && String.equal mechanism "reclassify" then []
          else
            List.map
              (fun iteration -> (level, mechanism, iteration))
              [ "prohibited"; "permitted"; "replaced" ])
        [ "reclassify"; "matrix" ])
    [ "very-loose"; "loose"; "strict"; "very-strict" ]

(** docs/decisions/line-break-relaxation-reach.md at the coordinates no census reaches, each boundary asked of {!Pipeline.break_is_legal} directly.

    Under [reclassify] the loose and strict lists' entry for U+3005 is §C.2 note 1 and nothing more: Table 2 is asked at cl-19 on both sides of the mark, and a boundary beside it breaks only where the character on the other side is relaxed on its own account.
    Under [matrix] both boundaries break, and at very loose the mark is relaxed as a cl-09 character whatever either question answers.
    The boundaries just inside a warichu's brackets are §C.3's common prohibitions and break at no level, whatever stands on the other side; the boundaries outside the note still break where a level relaxes the character there. *)
let relaxation_reach () =
  let mark = ideographic_iteration_mark in
  let reference = [ Ornament ("reference-mark", 1, 2, 1) ] in
  let beside =
    [
      ("before a question mark", [ p mark; p question_mark ], [], 1, false, false);
      ("before a colon", [ p mark; p colon ], [], 1, false, false);
      ("before a hiragana iteration mark", [ p mark; p hiragana_iteration_mark ], [], 1, false, false);
      ("before a reference mark", [ p mark; p ideograph ], reference, 1, false, false);
      ("before a hyphen", [ p mark; p hyphen ], [], 1, true, false);
      ("before U+30FB", [ p mark; p middle_dot ], [], 1, true, false);
      ("before an ideograph", [ p mark; p ideograph ], [], 1, true, true);
      ("after a prefixed abbreviation", [ p numero_sign; p mark ], [], 1, false, false);
      ("after an ideograph", [ p ideograph; p mark ], [], 1, true, true);
    ]
  in
  List.iter
    (fun (where, pieces, constructs, index, loose, strict) ->
      List.iter
        (fun iteration ->
          List.iter
            (fun (level, reclassified) ->
              let asked mechanism =
                breaks_before ~style:(kinsoku ~iteration level mechanism) ~constructs index pieces
              in
              Check.equal_bool
                (Printf.sprintf "U+3005 %s at %s under reclassify, %s" where level iteration)
                ~expected:reclassified ~actual:(asked "reclassify");
              Check.equal_bool
                (Printf.sprintf "U+3005 %s at %s under matrix, %s" where level iteration)
                ~expected:true ~actual:(asked "matrix"))
            [ ("loose", loose); ("strict", strict) ])
        [ "permitted"; "replaced" ];
      List.iter
        (fun (level, mechanism, iteration) ->
          if String.equal level "very-loose" then
            Check.equal_bool
              (Printf.sprintf "U+3005 %s at very-loose under %s, %s" where mechanism iteration)
              ~expected:true
              ~actual:
                (breaks_before ~style:(kinsoku ~iteration level mechanism) ~constructs index
                   pieces))
        kinsoku_combinations)
    beside;
  List.iter
    (fun (level, mechanism) ->
      Check.equal_bool
        (Printf.sprintf "U+3005 begins no line at %s under %s where the answer is prohibited" level
           mechanism)
        ~expected:false
        ~actual:
          (breaks_before ~style:(kinsoku ~iteration:"prohibited" level mechanism) 1
             [ p ideograph; p mark ]))
    [ ("loose", "reclassify"); ("loose", "matrix"); ("strict", "reclassify"); ("strict", "matrix") ];
  Check.equal_bool "and none at very strict whatever the answer" ~expected:false
    ~actual:
      (breaks_before ~style:(kinsoku ~iteration:"permitted" "very-strict" "matrix") 1
         [ p ideograph; p mark ]);
  let opening = p ~role:Model.Warichu_bracket left_parenthesis in
  let closing = p ~role:Model.Warichu_bracket right_parenthesis in
  let note inner = [ p ideograph; opening ] @ inner @ [ closing; p ideograph ] in
  let warichu = [ Warichu (1, 5) ] in
  let inside =
    [
      ("after a warichu's opening bracket, before a prolonged sound mark", note [ p prolonged_sound_mark; p ideograph ], 2);
      ("before a warichu's closing bracket, after a prolonged sound mark", note [ p ideograph; p prolonged_sound_mark ], 4);
      ("after a warichu's opening bracket, before a hyphen", note [ p hyphen; p ideograph ], 2);
      ("before a warichu's closing bracket, after a hyphen", note [ p ideograph; p hyphen ], 4);
      ("after a warichu's opening bracket, before an identical one", note [ p left_parenthesis; p ideograph ], 2);
      ("before a warichu's closing bracket, after an identical one", note [ p ideograph; p right_parenthesis ], 4);
      ("after a warichu's opening bracket, before U+3005", note [ p mark; p ideograph ], 2);
      ("before a warichu's closing bracket, after a question mark", note [ p ideograph; p question_mark ], 4);
    ]
  in
  List.iter
    (fun (where, pieces, index) ->
      List.iter
        (fun (level, mechanism, iteration) ->
          Check.equal_bool
            (Printf.sprintf "no line breaks %s at %s under %s, %s" where level mechanism iteration)
            ~expected:false
            ~actual:
              (breaks_before ~style:(kinsoku ~iteration level mechanism) ~constructs:warichu index
                 pieces))
        kinsoku_combinations)
    inside;
  let outside level index pieces =
    breaks_before ~style:(kinsoku ~iteration:"prohibited" level "reclassify") ~constructs:warichu
      index pieces
  in
  let after_numero = [ p numero_sign; opening; p ideograph; p ideograph; closing; p ideograph ] in
  let before_hyphen = [ p ideograph; opening; p ideograph; p ideograph; closing; p hyphen ] in
  Check.equal_bool "a line breaks before a warichu after a prefixed abbreviation at very-loose"
    ~expected:true ~actual:(outside "very-loose" 1 after_numero);
  Check.equal_bool "and not at loose, which does not list one" ~expected:false
    ~actual:(outside "loose" 1 after_numero);
  Check.equal_bool "a line breaks after a warichu before a hyphen at loose" ~expected:true
    ~actual:(outside "loose" 5 before_hyphen);
  Check.equal_bool "and not at strict, which does not list one" ~expected:false
    ~actual:(outside "strict" 5 before_hyphen);
  Check.equal_bool "a formula's permission does not override the common prohibition after an opening bracket"
    ~expected:false
    ~actual:(breaks_before ~style:(Style.default ()) ~constructs:[ Formula (0, 3) ] 1
               [ p left_parenthesis; p "="; p "b" ])

(** U+FF65 HALFWIDTH KATAKANA MIDDLE DOT, which the classification reads as U+30FB. *)
let halfwidth_middle_dot = "\xef\xbd\xa5"

(** U+2025 TWO DOT LEADER, cl-08. *)
let two_dot_leader = "\xe2\x80\xa5"

(** U+FF05 FULLWIDTH PERCENT SIGN, the loose list's percent sign. *)
let fullwidth_percent = "\xef\xbc\x85"

(** U+3034, the voiced upper half of the vertical kana repeat mark, cl-08. *)
let kunoji_voiced_upper = "\xe3\x80\xb4"

(** docs/decisions/line-break-relaxation-reach.md on what an entry that names a character reaches: the character in the class the entry names it in, and never a character a construct has classed.

    §C.2 note 1 reaches U+3005 only where it is cl-09, so a reference mark over it keeps it a reference mark at every level and under every answer; under [matrix] the loose and strict entry does not relax a U+3005 a construct has classed; and the middle dot, the percent sign, the two leaders and the kunojiten pair are relaxed only where they are cl-05, cl-13 and cl-08. *)
let named_entry_reach () =
  let reference_over index = [ Ornament ("reference-mark", index, index + 1, 1) ] in
  List.iter
    (fun (level, mechanism, iteration) ->
      let style = kinsoku ~iteration level mechanism in
      Check.equal_bool
        (Printf.sprintf "U+3005 under a reference mark begins no line at %s under %s, %s" level
           mechanism iteration)
        ~expected:false
        ~actual:
          (breaks_before ~style ~constructs:(reference_over 1) 1
             [ p ideograph; p ideographic_iteration_mark ]);
      Check.equal_int
        (Printf.sprintf "and note 1 leaves its class alone at %s under %s, %s" level mechanism
           iteration)
        ~expected:20
        ~actual:(Pipeline.reclassified_break_class style 20 (Some 0x3005)))
    kinsoku_combinations;
  List.iter
    (fun level ->
      let matrix = kinsoku ~iteration:"permitted" level "matrix" in
      List.iter
        (fun (where, after) ->
          let pieces = [ p ideographic_iteration_mark; p after ] in
          Check.equal_bool
            (Printf.sprintf "U+3005 %s breaks at %s under matrix" where level)
            ~expected:true ~actual:(breaks_before ~style:matrix 1 pieces);
          Check.equal_bool
            (Printf.sprintf "and not with emphasis dots over it" )
            ~expected:false
            ~actual:
              (breaks_before ~style:matrix ~constructs:[ Emphasis (0, 1, "\xef\xb9\x85") ] 1
                 pieces);
          Check.equal_bool
            (Printf.sprintf "or a script over it")
            ~expected:false
            ~actual:
              (breaks_before ~style:matrix ~constructs:[ Ornament ("script", 0, 1, 1) ] 1 pieces))
        [
          ("before a question mark", question_mark);
          ("before a colon", colon);
          ("before a hiragana iteration mark", hiragana_iteration_mark);
        ])
    [ "loose"; "strict" ];
  let loose = kinsoku ~iteration:"prohibited" "loose" "reclassify" in
  List.iter
    (fun (where, first, second) ->
      let pieces = [ p first; p second ] in
      Check.equal_bool
        (Printf.sprintf "%s breaks at loose" where)
        ~expected:true ~actual:(breaks_before ~style:loose 1 pieces);
      Check.equal_bool
        (Printf.sprintf "%s with a reference mark over the second does not" where)
        ~expected:false
        ~actual:(breaks_before ~style:loose ~constructs:(reference_over 1) 1 pieces))
    [
      ("an ideograph before U+30FB", ideograph, middle_dot);
      ("an ideograph before U+FF05", ideograph, fullwidth_percent);
      ("two U+2026", ellipsis, ellipsis);
      ("two U+2025", two_dot_leader, two_dot_leader);
    ];
  Check.equal_bool "U+FF65 is the loose list's middle dot after an ideograph" ~expected:true
    ~actual:(breaks_before ~style:loose 1 [ p ideograph; p halfwidth_middle_dot ]);
  Check.equal_bool "and before a question mark" ~expected:true
    ~actual:(breaks_before ~style:loose 1 [ p halfwidth_middle_dot; p question_mark ]);
  let very_loose = Style.build [ ("kinsoku.level", "very-loose") ] in
  List.iter
    (fun (where, first, second) ->
      let pieces = [ p first; p second ] in
      Check.equal_bool
        (Printf.sprintf "%s breaks at very-loose" where)
        ~expected:true ~actual:(breaks_before ~style:very_loose 1 pieces);
      Check.equal_bool
        (Printf.sprintf "%s with a reference mark over the second does not" where)
        ~expected:false
        ~actual:(breaks_before ~style:very_loose ~constructs:(reference_over 1) 1 pieces))
    [
      ("U+3033 before U+3035", kunoji_upper, kunoji_lower);
      ("U+3034 before U+3035", kunoji_voiced_upper, kunoji_lower);
      ("U+3035 before U+3033", kunoji_lower, kunoji_upper);
      ("U+3035 before U+3034", kunoji_lower, kunoji_voiced_upper);
    ];
  Check.equal_bool "a reference mark puts the second U+3035 outside cl-08"
    ~expected:false
    ~actual:
      (breaks_before ~style:very_loose ~constructs:(reference_over 1) 1
         [ p kunoji_lower; p kunoji_lower ])

(** Repetition outside cl-08 grants no extra break under C.3. *)
let identical_pair_reach () =
  let very_loose = Style.build [ ("kinsoku.level", "very-loose") ] in
  let loose = Style.build [ ("kinsoku.level", "loose") ] in
  List.iter
    (fun (name, role) ->
      let pair first second =
        [
          p ~frame:Model.Proportional ?role ~advance:500 first;
          p ~frame:Model.Proportional ?role ~advance:500 second;
        ]
      in
      List.iter
        (fun (where, first, second) ->
          Check.equal_bool
            (Printf.sprintf "%s stay together at very-loose, %s" where name)
            ~expected:false ~actual:(breaks_before ~style:very_loose 1 (pair first second));
          Check.equal_bool
            (Printf.sprintf "%s do not at loose, %s" where name)
            ~expected:false ~actual:(breaks_before ~style:loose 1 (pair first second)))
        [
          ("two a", "a", "a");
          ("two clusters of e and U+0301", "e\xcc\x81", "e\xcc\x81");
          ("two clusters of 1 and U+FE0F", "1\xef\xb8\x8f", "1\xef\xb8\x8f");
          ("two U+00E9", "\xc3\xa9", "\xc3\xa9");
        ];
      List.iter
        (fun (where, first, second) ->
          Check.equal_bool
            (Printf.sprintf "%s do not break at very-loose, %s" where name)
            ~expected:false ~actual:(breaks_before ~style:very_loose 1 (pair first second)))
        [
          ("U+FF21 before A", "\xef\xbc\xa1", "A");
          ("A before U+FF21", "A", "\xef\xbc\xa1");
          ("U+FF11 before 1", "\xef\xbc\x91", "1");
          ("1 before U+FF11", "1", "\xef\xbc\x91");
          ("U+00E9 before e and U+0301", "\xc3\xa9", "e\xcc\x81");
          ("E and U+0301 before U+FF25 and U+0301", "E\xcc\x81", "\xef\xbc\xa5\xcc\x81");
          ("a before b", "a", "b");
        ])
    [ ("no role", None); ("grouped-numeral", Some Model.Grouped_numeral); ("unit-symbol", Some Model.Unit_symbol) ]

(** U+672C, cl-19, the second character of 日本. *)
let hon = "\xe6\x9c\xac"

(** The paragraph of [pieces] with [constructs] and [breaks] stated in byte offsets, as {!Paragraph.build} answers it: [Some offset] where it refuses a break inside a construct at [offset], [None] where it builds the paragraph, and raising whatever else it raises. *)
let refused_at ?(mode = Model.Horizontal_tb) ?(tab_stops : Paragraph.tab_stop list = [])
    ?(breaks : (int * Paragraph.break_kind) list = []) ~(constructs : Construct.t list)
    (pieces : piece list) : int option =
  let source = String.concat "" (List.map (fun piece -> piece.at) pieces) in
  let clusters, _ =
    List.fold_left
      (fun (clusters, start) piece ->
        let stop = start + String.length piece.at in
        ( cluster ?size:piece.own_size ?frame:piece.own_frame ?role:piece.own_role start stop
            piece.advance
          :: clusters,
          stop ))
      ([], 0) pieces
  in
  match
    Paragraph.build ~text:(text source (List.rev clusters)) ~line_extent:4000
      ~breaks:(List.map (fun (offset, kind) -> { Paragraph.offset; Paragraph.kind }) breaks)
      ~constructs ~tab_stops ~writing_mode:mode ()
  with
  | _ -> None
  | exception Paragraph.Break_inside_construct offset -> Some offset

(** [Some offset] as [refused at offset] and [None] as [answered], so that a failing check says which it got. *)
let show_refusal (refusal : int option) : string =
  match refusal with Some offset -> Printf.sprintf "refused at %d" offset | None -> "answered"

(** A construct of [kind] over the bytes [range]. *)
let over (kind : Construct.kind) (range : int * int) : Construct.t =
  { Construct.range; Construct.kind }

(** A ruby of [ruby_kind] whose runs have the base ranges [bases], in source order, with one ruby character over each run. *)
let ruby_over (ruby_kind : Construct.ruby_kind) (bases : (int * int) list) : Construct.t =
  let first = match bases with (first, _) :: _ -> first | [] -> 0 in
  let last = List.fold_left (fun _ (_, last) -> last) first bases in
  {
    Construct.range = (first, last);
    Construct.kind =
      Construct.Ruby
        {
          ruby_kind;
          annotation = annotation_of (List.length bases) 500;
          runs =
            List.mapi
              (fun index base ->
                { Construct.run_base = base; run_annotation = (index * 3, (index + 1) * 3) })
              bases;
        };
  }

let construct_break_refusal () =
  let latin ?frame at = p ~frame:(Option.value frame ~default:Model.Proportional) ~advance:500 at in
  let digit at = p ~frame:Model.Half_em ~advance:500 at in
  let formula = over Construct.Formula in
  let tcy = over Construct.Tate_chu_yoko in
  let jidori cells = over (Construct.Jidori { cells }) in
  let annotation = annotation_of 1 500 in
  let expect what expected actual =
    Check.equal_string what ~expected:(show_refusal expected) ~actual:(show_refusal actual)
  in
  let invalid what build =
    Check.ok what
      (match build () with
      | _ -> false
      | exception Paragraph.Invalid _ -> true
      | exception Normalize.Invalid _ -> true)
  in
  let allowed offsets = List.map (fun offset -> (offset, Paragraph.Allowed)) offsets in
  let not_equals = latin "=\xcc\xb8" in
  List.iter
    (fun (what, pieces, offset, expected) ->
      expect what expected
        (refused_at ~breaks:(allowed [ offset ]) ~constructs:[ formula (0, 5) ] pieces))
    [
      ("a formula refuses a break before = and U+0338 set as one cluster", [ latin "a"; not_equals; latin "b" ], 1, Some 1);
      ("and one after it", [ latin "a"; not_equals; latin "b" ], 4, Some 4);
      ("but answers one before U+2260, which Appendix A lists in cl-17", [ latin "a"; latin "\xe2\x89\xa0"; latin "b" ], 1, None);
      ("and one after U+FF1D, a math symbol by its folding onto U+003D", [ latin "a"; p "\xef\xbc\x9d"; latin "b" ], 4, None);
    ];
  List.iter
    (fun (what, pieces, offset, expected) ->
      expect what expected
        (refused_at ~breaks:(allowed [ offset ]) ~constructs:[ formula (0, 4) ] pieces))
    [
      ("a formula refuses a break before a proportional b+ set as one cluster", [ latin "a"; latin "b+"; latin "c" ], 1, Some 1);
      ("and one after it", [ latin "a"; latin "b+"; latin "c" ], 3, Some 3);
    ];
  List.iter
    (fun (what, pieces, offset, expected) ->
      expect what expected
        (refused_at ~breaks:(allowed [ offset ]) ~constructs:[ formula (0, 3) ] pieces))
    [
      ("a formula answers a break before an equals sign", [ latin "a"; latin "="; latin "b" ], 1, None);
      ("and one after it", [ latin "a"; latin "="; latin "b" ], 2, None);
      ("and one before a plus sign set full-em", [ latin "a"; latin ~frame:Model.Full_em "+"; latin "b" ], 1, None);
      ("and one after a proportional plus sign", [ latin "a"; latin "+"; latin "b" ], 2, None);
      ("and refuses one between two letters", [ latin "a"; latin "b"; latin "=" ], 1, Some 1);
    ];
  expect "the least refused offset, whatever order the breaks are stated in" (Some 3)
    (refused_at ~breaks:(allowed [ 4; 2; 3 ]) ~constructs:[ formula (0, 5) ]
       [ latin "x"; latin "="; latin "a"; latin "b"; latin "c" ]);
  let run = [ p ideograph; digit "1"; digit "2"; p hon ] in
  List.iter
    (fun (mode, mode_name) ->
      List.iter
        (fun (kind, kind_name) ->
          expect
            (Printf.sprintf "a tate-chu-yoko run refuses %s break inside it in %s" kind_name
               mode_name)
            (Some 4)
            (refused_at ~mode ~breaks:[ (4, kind) ] ~constructs:[ tcy (3, 5) ] run))
        [
          (Paragraph.Allowed, "an allowed");
          (Paragraph.Mandatory, "a mandatory");
          (Paragraph.Discretionary, "a discretionary");
        ])
    [ (Model.Horizontal_tb, "horizontal-tb"); (Model.Vertical_rl, "vertical-rl") ];
  expect "and answers one at either of its own edges" None
    (refused_at ~breaks:(allowed [ 3; 5 ]) ~constructs:[ tcy (3, 5) ] run);
  expect "paragraph-head breaks are ignored before uniqueness" (Some 4)
    (refused_at
       ~breaks:
         [
           (0, Paragraph.Allowed);
           (0, Paragraph.Mandatory);
           (0, Paragraph.Discretionary);
           (4, Paragraph.Allowed);
         ]
       ~constructs:[ tcy (3, 5) ] run);
  let nihon = [ p ideograph; p hon ] in
  List.iter
    (fun (what, construct, expected) ->
      expect what expected (refused_at ~breaks:(allowed [ 3 ]) ~constructs:[ construct ] nihon))
    [
      ("a script refuses a break inside its complex", over (Construct.Script { annotation; position = Construct.Superscript }) (0, 6), Some 3);
      ("and so does a reference mark", over (Construct.Reference_mark { annotation }) (0, 6), Some 3);
      ("and a jidori", jidori 4 (0, 6), Some 3);
      ("and a group ruby", ruby_over Construct.Group [ (0, 6) ], Some 3);
      ("a jukugo ruby answers one between two of its runs", ruby_over Construct.Jukugo [ (0, 3); (3, 6) ], None);
      ("and so does a pair of mono rubies", ruby_over Construct.Mono [ (0, 3); (3, 6) ], None);
      ("an emphasis run answers one, a complex per character", over (Construct.Emphasis_dots { mark = 0x2022 }) (0, 6), None);
      ("and so does a warichu", over Construct.Warichu (0, 6), None);
      ("and a furiwake, whose split it is", over (Construct.Furiwake { columns = 2; line_gap = 0 }) (0, 6), None);
    ];
  let nihonbi = [ p ideograph; p hon; p ideograph ] in
  expect "a jukugo ruby refuses a break inside a run of two clusters" (Some 3)
    (refused_at ~breaks:(allowed [ 3 ]) ~constructs:[ ruby_over Construct.Jukugo [ (0, 6); (6, 9) ] ]
       nihonbi);
  expect "and answers one at that run's end" None
    (refused_at ~breaks:(allowed [ 6 ]) ~constructs:[ ruby_over Construct.Jukugo [ (0, 6); (6, 9) ] ]
       nihonbi);
  expect "a jidori refuses a mandatory break where the mono ruby over each character ends" (Some 3)
    (refused_at ~breaks:[ (3, Paragraph.Mandatory) ]
       ~constructs:[ jidori 4 (0, 6); ruby_over Construct.Mono [ (0, 3) ]; ruby_over Construct.Mono [ (3, 6) ] ]
       nihon);
  expect "a tate-chu-yoko run refuses one where a mono ruby over its first digit ends" (Some 4)
    (refused_at ~breaks:(allowed [ 4 ]) ~constructs:[ tcy (3, 5); ruby_over Construct.Mono [ (3, 4) ] ] run);
  expect "a formula refuses one between two runs of a jukugo ruby inside it" (Some 3)
    (refused_at ~breaks:(allowed [ 3 ])
       ~constructs:[ formula (0, 6); ruby_over Construct.Jukugo [ (0, 3); (3, 6) ] ]
       nihon);
  expect "a tate-chu-yoko run refuses one beside a math token a formula around it answers" (Some 1)
    (refused_at ~breaks:(allowed [ 1 ]) ~constructs:[ formula (0, 3); tcy (0, 3) ]
       [ digit "1"; latin "+"; digit "2" ]);
  expect "and the formula alone answers it" None
    (refused_at ~breaks:(allowed [ 1 ]) ~constructs:[ formula (0, 3) ]
       [ digit "1"; latin "+"; digit "2" ]);
  invalid "a break inside a cluster is invalid, not refused, inside a script" (fun () ->
      refused_at ~breaks:(allowed [ 1 ])
        ~constructs:[ over (Construct.Script { annotation; position = Construct.Superscript }) (0, 2) ]
        [ latin "ab" ]);
  invalid "and outside any construct" (fun () ->
      refused_at ~breaks:(allowed [ 1 ]) ~constructs:[] [ latin "ab" ]);
  invalid "an empty cluster is invalid before a break is refused" (fun () ->
      Paragraph.build
        ~text:
          (text "12"
             [ cluster ~frame:Model.Half_em 0 0 0; cluster ~frame:Model.Half_em 0 1 500; cluster ~frame:Model.Half_em 1 2 500 ])
        ~line_extent:4000 ~breaks:[ { Paragraph.offset = 1; kind = Paragraph.Allowed } ]
        ~constructs:[ tcy (0, 2) ] ());
  invalid "a break between the scalars of one Appendix A pair is invalid before refusal"
    (fun () ->
      refused_at ~breaks:(allowed [ 3; 7 ]) ~constructs:[ tcy (6, 8) ]
        [ p "ã"; p "ã"; digit "1"; digit "2" ]);
  invalid "a construct endpoint inside a cluster is invalid before a break is refused" (fun () ->
      refused_at ~breaks:(allowed [ 3 ])
        ~constructs:[ tcy (2, 4); formula (0, 1) ]
        [ latin "ab"; digit "1"; digit "2" ]);
  invalid "an empty construct is invalid before a break is refused" (fun () ->
      refused_at ~breaks:(allowed [ 4 ])
        ~constructs:[ tcy (3, 5); formula (0, 0) ] run);
  invalid "a ruby run endpoint inside a cluster is invalid before a break is refused" (fun () ->
      let malformed_ruby =
        {
          Construct.range = (0, 2);
          Construct.kind =
            Construct.Ruby
              {
                ruby_kind = Construct.Group;
                annotation;
                runs = [ { Construct.run_base = (0, 1); run_annotation = (0, 3) } ];
              };
        }
      in
      refused_at ~breaks:(allowed [ 3 ])
        ~constructs:[ tcy (2, 4); malformed_ruby ]
        [ latin "ab"; digit "1"; digit "2" ]);
  invalid "a ruby annotation run endpoint inside a cluster is invalid before a break is refused"
    (fun () ->
      let joined_annotation =
        text ~frame:Model.Proportional "ab"
          [ cluster ~frame:Model.Proportional 0 2 500 ]
      in
      let malformed_ruby =
        {
          Construct.range = (0, 2);
          Construct.kind =
            Construct.Ruby
              {
                ruby_kind = Construct.Group;
                annotation = joined_annotation;
                runs = [ { Construct.run_base = (0, 2); run_annotation = (0, 1) } ];
              };
        }
      in
      refused_at ~breaks:(allowed [ 3 ])
        ~constructs:[ tcy (2, 4); malformed_ruby ]
        [ latin "ab"; digit "1"; digit "2" ]);
  invalid "a furiwake whose splits miss its columns is invalid before a break is refused" (fun () ->
      refused_at ~breaks:(allowed [ 3 ])
        ~constructs:[ over (Construct.Furiwake { columns = 3; line_gap = 0 }) (0, 9); jidori 5 (0, 9) ]
        nihonbi);
  invalid "and so is a tab sign with no stop" (fun () ->
      refused_at ~breaks:(allowed [ 3 ]) ~constructs:[ jidori 5 (0, 7) ]
        [ p ideograph; latin "\t"; p hon ]);
  let pieces = [ latin "a"; latin "b+"; latin "c" ] in
  let paragraph, _ = built_paragraph ~extent:4000 ~constructs:[ Formula (0, 3) ] pieces in
  Check.equal_bool "no tab cut is made where a stated break would be refused" ~expected:true
    ~actual:(Paragraph.break_blocked paragraph 3);
  let paragraph, _ =
    built_paragraph ~extent:4000 ~constructs:[ Formula (0, 3) ] [ latin "a"; latin "="; latin "b" ]
  in
  Check.equal_bool "and one is where it would be answered" ~expected:false
    ~actual:(Paragraph.break_blocked paragraph 1);
  let formula_request style =
    Printf.sprintf
      "{\"source\":\"y=xx\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"proportional\",\"clusters\":[{\"range\":[0,1],\"advance\":500},{\"range\":[1,2],\"advance\":500},{\"range\":[2,3],\"advance\":500},{\"range\":[3,4],\"advance\":500}],\"line_extent\":1000,\"breaks\":[{\"offset\":3,\"kind\":\"allowed\"}],\"constructs\":[{\"kind\":\"formula\",\"range\":[0,4]}],\"style\":%s}"
      style
  in
  List.iter
    (fun (level, style) ->
      Check.equal_string
        (Printf.sprintf "the refusal is answered in band at %s" level)
        ~expected:
          "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"refused\",\"response\":{\"refusal\":{\"code\":\"input.break-inside-construct\",\"range\":[3,3]}}}"
        ~actual:(compose_json (envelope "refused" (formula_request style))))
    [
      ("very-loose", "{\"profile\":\"jlreq-2020\",\"kinsoku.level\":\"very-loose\"}");
      ("loose", "{\"profile\":\"jlreq-2020\",\"kinsoku.level\":\"loose\"}");
      ("strict", "{\"profile\":\"jlreq-2020\",\"kinsoku.level\":\"strict\"}");
      ( "very-strict",
        "{\"profile\":\"jlreq-2020\",\"kinsoku.level\":\"very-strict\",\"kinsoku.grouped_numeral_before_western\":\"unbreakable\",\"kinsoku.relaxation_mechanism\":\"matrix\"}" );
      ("very-loose under matrix", "{\"profile\":\"jlreq-2020\",\"kinsoku.level\":\"very-loose\",\"kinsoku.relaxation_mechanism\":\"matrix\"}");
    ];
  Check.raises "a style whose answers contradict each other is invalid before a break is refused"
    (fun () ->
      compose_json
        (envelope "contradicted" (formula_request "{\"profile\":\"jlreq-2020\",\"kinsoku.level\":\"very-strict\"}")));
  List.iter
    (fun (level, mechanism, iteration) ->
      let style = kinsoku ~iteration level mechanism in
      Check.returns
        (Printf.sprintf "a break between two runs of a jukugo ruby is answered at %s under %s, %s"
           level mechanism iteration)
        (fun () ->
          compose_ruby ~style ~kind:Construct.Jukugo ~base_first:0 ~runs:[ (1, 1); (1, 1) ]
            ~extent:1000 ~breaks:[ 1 ] nihon);
      Check.returns
        (Printf.sprintf "and one beside a math token in a formula at %s under %s, %s" level
           mechanism iteration)
        (fun () ->
          compose_built ~style ~extent:1000 ~breaks:[ (1, Paragraph.Allowed) ]
            ~constructs:[ Formula (0, 3) ] [ latin "a"; latin "="; latin "b" ]))
    kinsoku_combinations

(** docs/decisions/integer-contract-edges.md and frame-normalization.md's "A frame with no room for its space", at the figures the two pages state and at the block axis they reach: every number is reported clamped from its own exact value, a line is [layout.overfull] by its exact width, an amount in ems is rounded up, and a full-em cluster with no room for §3.1.2's space is reported before its line's overrun. *)
let integer_contract_edges () =
  let edge = 2_147_483_647 in
  let square side = { Model.inline = side; Model.block = side } in
  let wave_dash = "\xe3\x80\x9c" in
  let corner_open = "\xe3\x80\x8c" in
  let corner_close = "\xe3\x80\x8d" in
  let parenthesis = "\xef\xbc\x88" in
  let a = "\xe4\xba\x9c" in
  let trims_of (layout : Layout.t) : string =
    String.concat " | "
      (List.map
         (fun (line : Layout.line) ->
           String.concat " "
             (List.map
                (fun (trim : Layout.trim) ->
                  Printf.sprintf "%d%s%d" trim.Layout.trim_cluster
                    (if trim.Layout.trim_before then "<" else ">")
                    trim.Layout.trim_amount)
                line.Layout.trims))
         layout.Layout.lines)
  in
  let origins (layout : Layout.t) : string =
    String.concat " "
      (List.map
         (fun (line : Layout.line) -> string_of_int line.Layout.block_origin)
         layout.Layout.lines)
  in
  let four =
    compose_built ~extent:edge ~constructs:[]
      [ p ~advance:2_147_482_647 kanji; p kanji; p kanji; p kanji ]
  in
  Check.equal_string "each position is its exact one clamped, never a clamped one plus an advance"
    ~expected:
      "(2147483647/1000) [0:0+2147482647 2147482647:0+1000 2147483647:0+1000 2147483647:0+1000] []"
    ~actual:(built_of four);
  Check.equal_string "and the line reports the measure as its extent and is overfull"
    ~expected:"layout.overfull warning [0,12] 3.8.1" ~actual:(diagnostics_of four);
  Check.equal_string "a line one unit wider than the largest measure is overfull"
    ~expected:"layout.overfull"
    ~actual:
      (codes_of
         (compose_built ~extent:edge ~constructs:[]
            [ p wave_dash; p wave_dash; p ~advance:2_147_481_648 kanji ]));
  Check.equal_string "and one exactly as wide is not" ~expected:""
    ~actual:
      (codes_of
         (compose_built ~extent:edge ~constructs:[]
            [ p wave_dash; p wave_dash; p ~advance:2_147_481_647 kanji ]));
  let seven =
    compose_built ~size:(square 7) ~extent:16_000 ~constructs:[]
      [
        p ~advance:7 corner_open; p ~advance:7 a; p ~advance:7 corner_close;
        p ~advance:7 full_stop;
      ]
  in
  Check.equal_string
    "at an em of seven a bracket keeps a half em of four and the full stop takes four after it"
    ~expected:"(23/7) [0:0+4 4:0+7 11:0+4 15:0+8] []" ~actual:(built_of seven);
  Check.equal_string "and each bracket and the full stop trims three" ~expected:"0<3 2>3 3>3"
    ~actual:(trims_of seven);
  let odd = 858_993_457 in
  let huge =
    compose_built ~size:(square odd) ~extent:edge ~constructs:[]
      [ p ~advance:odd corner_open; p ~advance:odd a ]
  in
  Check.equal_string "at an em of 858,993,457 the bracket's body is half of it rounded up"
    ~expected:"(1288490186/858993457) [0:0+429496729 429496729:0+858993457] []"
    ~actual:(built_of huge);
  Check.equal_string "and the rest of its advance is trimmed before it" ~expected:"0<429496728"
    ~actual:(trims_of huge);
  let unit_em =
    compose_built ~size:(square 1) ~extent:1 ~constructs:[]
      [ p ~advance:1 corner_open; p ~advance:1 corner_open ]
  in
  Check.equal_string
    "two full-em brackets at an em of one unit are reported one by one, then the line's overrun"
    ~expected:
      "layout.frame-contradicts-advance warning [0,3] 3.1.2 | layout.frame-contradicts-advance warning [3,6] 3.1.2 | layout.overfull warning [0,6] 3.8.1"
    ~actual:(diagnostics_of unit_em);
  Check.equal_string "and nothing is trimmed from either" ~expected:"" ~actual:(trims_of unit_em);
  let parenthesis_at ?frame advance =
    compose_built ~extent:16_000 ~constructs:[] [ p ?frame ~advance parenthesis ]
  in
  Check.equal_string "a full-em parenthesis with an advance of 100 is reported on its own"
    ~expected:"layout.frame-contradicts-advance warning [0,3] 3.1.2"
    ~actual:(diagnostics_of (parenthesis_at 100));
  Check.equal_string "and keeps its whole advance" ~expected:"" ~actual:(trims_of (parenthesis_at 100));
  Check.equal_string "one of exactly its half em is reported too"
    ~expected:"layout.frame-contradicts-advance" ~actual:(codes_of (parenthesis_at 500));
  Check.equal_string "one a unit wider is not reported" ~expected:""
    ~actual:(codes_of (parenthesis_at 501));
  Check.equal_string "and the unit is trimmed before it" ~expected:"0<1"
    ~actual:(trims_of (parenthesis_at 501));
  Check.equal_string "a proportional parenthesis of an advance of 100 is not reported" ~expected:""
    ~actual:(codes_of (parenthesis_at ~frame:Model.Proportional 100));
  Check.equal_string "a line's reports stand before its overrun and after the line before it"
    ~expected:
      "layout.frame-contradicts-advance warning [0,3] 3.1.2 | layout.overfull warning [0,6] 3.8.1 | layout.frame-contradicts-advance warning [6,9] 3.1.2"
    ~actual:
      (diagnostics_of
         (compose_built ~extent:1_000 ~constructs:[] ~breaks:[ (2, Paragraph.Mandatory) ]
            [ p ~advance:100 parenthesis; p ~advance:2_000 kanji; p ~advance:100 parenthesis ]));
  let tall = { Model.inline = 1000; Model.block = 1_073_741_824 } in
  let note = { Model.inline = 500; Model.block = 1_073_741_823 } in
  Check.equal_string
    "a warichu taller than its line is placed from the exact block origin past the edge"
    ~expected:
      "(1000/1073741824) [0:0+1000] [] | (1000/1073741824) [0:1073741824+1000] [] | (1500/1000) [0:2147483647+1000 1000:1073742325+500 1000:2147483647+500] []"
    ~actual:
      (built ~extent:16_000
         ~breaks:[ (1, Paragraph.Mandatory); (2, Paragraph.Mandatory) ]
         ~constructs:[ Warichu (3, 5) ]
         [
           p ~size:tall kanji; p ~size:tall kanji; p kanji; p ~size:note ~advance:500 kanji;
           p ~size:note ~advance:500 kanji;
         ]);
  Check.equal_string "a line deeper than the edge moves the next one by its exact depth"
    ~expected:"0 -2147483648"
    ~actual:
      (origins
         (compose_built ~mode:Model.Vertical_rl ~extent:16_000
            ~breaks:[ (1, Paragraph.Mandatory) ]
            ~constructs:[ Emphasis (0, 1, "\xef\xb9\x85") ]
            [ p ~size:{ Model.inline = 1000; Model.block = edge } kanji; p kanji ]))

let shaped_pieces (size : Model.size) (frame : Model.frame) (pieces : piece list) : Model.shaped_text =
  let source = String.concat "" (List.map (fun piece -> piece.at) pieces) in
  let clusters, _ =
    List.fold_left
      (fun (clusters, first) piece ->
        let last = first + String.length piece.at in
        (cluster ?size:piece.own_size ?frame:piece.own_frame ?role:piece.own_role first last
           piece.advance :: clusters, last))
      ([], 0) pieces
  in
  text ~size ~frame source (List.rev clusters)

let annotated_pieces ?base_ordinals ?(extra_constructs = [])
    (mode : Model.writing_mode) (style : Style.t) (kind : string)
    (base : piece list) (reading : Model.shaped_text) : Layout.line =
  let base = shaped_pieces em Model.Full_em base in
  let whole = match base_ordinals with
    | None -> (0, String.length base.Model.source)
    | Some (first, last) ->
      (base.Model.clusters.(first).Model.first, base.Model.clusters.(last - 1).Model.last)
  in
  let construct_kind =
    match kind with
    | "ruby" -> Construct.Ruby {
        ruby_kind = Construct.Group;
        annotation = reading;
        runs = [{ Construct.run_base = whole; run_annotation = (0, String.length reading.Model.source) }];
      }
    | "phonetic" -> Construct.Ruby {
        ruby_kind = Construct.Jukugo;
        annotation = reading;
        runs = [{ Construct.run_base = whole; run_annotation = (0, String.length reading.Model.source) }];
      }
    | "script" -> Construct.Script { annotation = reading; position = Construct.Superscript }
    | "reference-mark" -> Construct.Reference_mark { annotation = reading }
    | _ -> invalid_arg "an annotation fixture needs a published kind"
  in
  let paragraph = Paragraph.build ~text:base ~line_extent:10000
      ~constructs:({ Construct.range = whole; kind = construct_kind } :: extra_constructs)
      ~writing_mode:mode () in
  match (Pipeline.compose paragraph style).Layout.lines with
  | [line] -> line
  | _ -> failwith "the annotation fixture must produce one line"

let western_ruby_solid_setting () : unit =
  let reading_frame frame pieces = shaped_pieces { Model.inline = 500; block = 500 } frame pieces in
  let letters word = List.map (fun value -> p ~advance:500 value) word in
  let base = [p "日"; p "本"] in
  let positions line = String.concat " " (List.map
      (fun attachment -> string_of_int attachment.Layout.attachment_inline) line.Layout.attachments) in
  let base_positions line = String.concat " " (List.map
      (fun placement -> string_of_int placement.Layout.inline) line.Layout.clusters) in
  List.iter (fun mode ->
      let line style bases annotation = annotated_pieces mode style "ruby" bases annotation in
      let short = reading_frame Model.Proportional (letters ["a"; "b"]) in
      Check.equal_string "short Western ruby keeps supplied advances" ~expected:"500 1000"
        ~actual:(positions (line (Style.default ()) base short));
      let flush = Style.build ["ruby.group_distribution", "flush"] in
      Check.equal_string "flush Western ruby centers when every internal pair is protected"
        ~expected:"500 1000" ~actual:(positions (line flush base short));
      let long = line (Style.default ())
          [p ~advance:500 ~frame:Model.Proportional "a"; p ~advance:500 ~frame:Model.Proportional "b"]
          (reading_frame Model.Full_em (letters ["あ"; "い"; "う"; "え"])) in
      Check.equal_string "long Japanese ruby leaves a Western base word solid"
        ~expected:"500 1000" ~actual:(base_positions long);
      Check.equal_string "long Japanese ruby is centered over the solid Western base"
        ~expected:"0 500 1000 1500" ~actual:(positions long);
      Check.equal_int "solid base reserves its reading room on the outside" ~expected:2000
        ~actual:long.Layout.inline_extent;
      Check.equal_string "mixed ruby keeps Western pairs and Japanese opportunities"
        ~expected:"375 875 2125"
        ~actual:(positions (line (Style.default ()) [p "日"; p "本"; p "語"]
          (reading_frame Model.Proportional (letters ["a"; "b"; "あ"]))));
      let mixed_base = line (Style.default ())
          [p ~advance:500 ~frame:Model.Proportional "a";
           p ~advance:500 ~frame:Model.Proportional "b"; p ~advance:500 "あ"]
          (reading_frame Model.Full_em (letters ["あ"; "い"; "う"; "え"; "お"; "か"])) in
      Check.equal_string "long readings preserve Western base pairs and Japanese expansion sites"
        ~expected:"375 875 2125" ~actual:(base_positions mixed_base);
      Check.equal_string "unit-symbol roles do not open a Western word"
        ~expected:"500 1000"
        ~actual:(positions (line (Style.default ()) base
          (reading_frame Model.Proportional [p ~advance:500 ~role:Model.Unit_symbol "c";
                                              p ~advance:500 ~role:Model.Unit_symbol "m"])));
      Check.equal_string "accented Western letters retain their supplied advances"
        ~expected:"500 1000 1500 2000"
        ~actual:(positions (line (Style.default ()) [p "日"; p "本"; p "語"]
          (reading_frame Model.Proportional (letters ["c"; "a"; "f"; "é"]))));
      List.iter (fun word ->
          let annotations = (line (Style.default ()) [p "日"; p "本"; p "語"]
              (reading_frame Model.Proportional (letters word))).Layout.attachments in
          List.iter2 (fun before after -> Check.equal_int "Western apostrophe and hyphen stay solid"
              ~expected:before.Layout.attachment_advance
              ~actual:(after.Layout.attachment_inline - before.Layout.attachment_inline))
            (List.filteri (fun index _ -> index + 1 < List.length annotations) annotations)
            (List.tl annotations)) [["a"; "'"; "b"]; ["a"; "‐"; "b"]];
      let spaced = (line (Style.default ()) [p "日"; p "本"; p "語"]
          (reading_frame Model.Proportional (letters ["a"; "b"; " "; "c"; "d"]))).Layout.attachments in
      let at index = (List.nth spaced index).Layout.attachment_inline in
      Check.equal_int "first Western word is solid" ~expected:500 ~actual:(at 1 - at 0);
      Check.equal_int "second Western word is solid" ~expected:500 ~actual:(at 4 - at 3);
      Check.ok "word space keeps its adjustment opportunities" (at 2 - at 1 > 500 && at 3 - at 2 > 500);
      Check.equal_string "Japanese proportional glyphs keep distribution opportunities"
        ~expected:"250 1250"
        ~actual:(positions (line (Style.default ()) base
          (reading_frame Model.Proportional (letters ["あ"; "い"]))));
      Check.equal_string "full metrics use ordinary classification before protecting a pair"
        ~expected:"250 1250"
        ~actual:(positions (line (Style.default ()) base
          (reading_frame Model.Full_em (letters ["a"; "b"]))));
      List.iter (fun (style, expected) ->
          Check.equal_string "half-em digit spacing follows the selected numeral or unit class"
            ~expected ~actual:(positions (line style base
              (reading_frame Model.Half_em (letters ["1"; "2"])))))
        [Style.default (), "500 1000";
         Style.build ["classification.grouped_numeral_qualification", "by-role"], "500 1000";
         Style.build ["classification.ambiguous_context", "highest-class"], "250 1250"];
      Check.equal_string "a proportional cluster override protects a word in a full-em reading"
        ~expected:"500 1000" ~actual:(positions (line (Style.default ()) base
          (reading_frame Model.Full_em [p ~advance:500 ~frame:Model.Proportional "a";
                                       p ~advance:500 ~frame:Model.Proportional "b"])));
      Check.equal_string "a full-em override keeps Japanese distribution in a proportional reading"
        ~expected:"250 1250" ~actual:(positions (line (Style.default ()) base
          (reading_frame Model.Proportional [p ~advance:500 ~frame:Model.Full_em "a";
                                             p ~advance:500 ~frame:Model.Full_em "b"])));
      let varied_size = reading_frame Model.Proportional
          [p ~advance:300 ~size:{ Model.inline = 300; block = 400 } "a";
           p ~advance:700 ~size:{ Model.inline = 700; block = 600 } "b"] in
      Check.equal_string "Western solid setting preserves each supplied advance and size override"
        ~expected:"500 800" ~actual:(positions (line (Style.default ()) base varied_size));
      List.iter (fun (policy, expected) ->
          Check.equal_string "uncaptured proportional ligatures follow the configured classification"
            ~expected ~actual:(positions (line
              (Style.build ["classification.unlisted_code_point", policy]) base
              (reading_frame Model.Proportional (letters ["ﬁ"; "ﬁ"])))))
        ["by-frame", "500 1000"; "ideographic", "250 1250"];
      List.iter (fun (remainder, expected) ->
          Check.equal_string "outer solid-reading centering retains the integer remainder policy"
            ~expected ~actual:(positions (line (Style.build ["adjustment.remainder", remainder])
              [p ~advance:1001 "日"; p "本"] short)))
        ["leading", "501 1001"; "trailing", "500 1000"];
      List.iter (fun style ->
          let word_base = [p ~advance:500 ~frame:Model.Proportional ~role:Model.Unit_symbol "c";
                           p ~advance:500 ~frame:Model.Proportional ~role:Model.Unit_symbol "m"] in
          let long = line style word_base (reading_frame Model.Full_em (letters ["あ"; "い"; "う"; "え"])) in
          Check.equal_string "long readings preserve Western base pairs independently of role and flush"
            ~expected:"500 1000" ~actual:(base_positions long)) [Style.default (); flush];
      let overhang = annotated_pieces ~base_ordinals:(1, 3) mode
          (Style.build ["ruby.overhang_kana", "any"]) "ruby"
          [p "あ"; p ~advance:500 ~frame:Model.Proportional "a";
           p ~advance:500 ~frame:Model.Proportional "b"; p "い"]
          (reading_frame Model.Full_em (letters ["あ"; "い"; "う"; "え"])) in
      Check.equal_string "solid Western bases consume permitted neighboring overhang before adding room"
        ~expected:"0 1000 1500 2000" ~actual:(base_positions overhang);
      Check.equal_string "overhanging readings retain solid placement over their actual base"
        ~expected:"500 1000 1500 2000" ~actual:(positions overhang);
      Check.equal_int "available overhang prevents unnecessary outer expansion" ~expected:3000
        ~actual:overhang.Layout.inline_extent;
      Check.equal_string "a Japanese singleton retains flush positioning"
        ~expected:"0" ~actual:(positions (line flush base
          (reading_frame Model.Full_em (letters ["あ"])))))
    [Model.Horizontal_tb; Model.Vertical_rl]

let annotation_orientation_domain () : unit =
  List.iter (fun mode -> List.iter (fun frame ->
      List.iter (fun kind ->
          let style = Style.build ["ruby.jukugo_layout", "phonetic"] in
          let pieces frame = if kind = "phonetic" then
              [p ~advance:500 ?frame "a"; p ~advance:500 ?frame "b"; p ~advance:500 ?frame "c"]
            else [p ~advance:500 ?frame "a"] in
          let reading = shaped_pieces { Model.inline = 500; block = 500 } frame
              (pieces None) in
          let line = annotated_pieces mode style kind [p "日"] reading in
          let expected = match mode, frame with
            | Model.Vertical_rl, _ when kind = "script" -> "rotate-clockwise"
            | Model.Vertical_rl, Model.Proportional -> "rotate-clockwise"
            | Model.Horizontal_tb, _ | Model.Vertical_rl, (Model.Full_em | Model.Half_em) -> "identity" in
          Check.equal_string "a vertical script turns with its base"
            ~expected ~actual:(Layout.transform_name (List.hd line.Layout.attachments).Layout.attachment_transform);
          let overridden = shaped_pieces { Model.inline = 500; block = 500 } Model.Full_em
              (pieces (Some frame)) in
          let line = annotated_pieces mode style kind [p "日"] overridden in
          Check.equal_string "annotation cluster frame overrides its shaped text default"
            ~expected ~actual:(Layout.transform_name (List.hd line.Layout.attachments).Layout.attachment_transform))
        ["ruby"; "script"; "reference-mark"; "phonetic"])
    [Model.Full_em; Model.Half_em; Model.Proportional]) [Model.Horizontal_tb; Model.Vertical_rl]

let annotation_native_geometry () : unit =
  let reading = shaped_pieces { Model.inline = 500; block = 500 } Model.Proportional
      [p ~advance:500 "a"] in
  let line = annotated_pieces Model.Vertical_rl (Style.default ()) "ruby" [p "日"] reading in
  let attachment = List.hd line.Layout.attachments in
  Check.equal_int "vertical Western ruby centers along the parent inline axis" ~expected:250
    ~actual:attachment.Layout.attachment_inline;
  Check.equal_int "vertical Western ruby occupies the reserved outer annotation band" ~expected:0
    ~actual:attachment.Layout.attachment_block;
  Check.equal_int "the vertical base moves inward by the annotation depth" ~expected:(-500)
    ~actual:(List.hd line.Layout.clusters).Layout.block;
  Check.equal_int "the line includes the annotation's block extent" ~expected:1500
    ~actual:line.Layout.block_extent;
  List.iter (fun kind ->
      let reading = shaped_pieces { Model.inline = 500; block = 500 } Model.Full_em
          [p ~advance:200 ~frame:Model.Proportional ~size:{ Model.inline = 200; block = 300 } "a";
           p ~advance:400 ~frame:Model.Full_em ~size:{ Model.inline = 400; block = 600 } "b";
           p ~advance:300 ~frame:Model.Half_em ~size:{ Model.inline = 300; block = 400 } "1"] in
      let line = annotated_pieces Model.Vertical_rl
          (Style.build ["ruby.jukugo_layout", "phonetic"]) kind [p "日"] reading in
      Check.equal_string "mixed-frame annotations resolve every individual orientation"
        ~expected:(if kind = "script" then "rotate-clockwise rotate-clockwise rotate-clockwise"
                   else "rotate-clockwise identity identity")
        ~actual:(String.concat " " (List.map (fun attachment ->
          Layout.transform_name attachment.Layout.attachment_transform) line.Layout.attachments));
      Check.equal_string "mixed-size annotations preserve every supplied size and source range"
        ~expected:"200/300@0:1 400/600@1:2 300/400@2:3"
        ~actual:(String.concat " " (List.map (fun attachment ->
          Printf.sprintf "%d/%d@%d:%d" attachment.Layout.attachment_size.Model.inline
            attachment.Layout.attachment_size.Model.block
            (fst attachment.Layout.attachment_range) (snd attachment.Layout.attachment_range)) line.Layout.attachments));
      let line = annotated_pieces
          ~extra_constructs:[{ Construct.range = (0, 2); kind = Construct.Tate_chu_yoko }]
          Model.Vertical_rl (Style.default ()) kind [p ~advance:500 "1"; p ~advance:500 "2"]
          (shaped_pieces { Model.inline = 500; block = 500 } Model.Proportional [p ~advance:500 "a"]) in
      Check.equal_string "a script on a horizontal base stays upright"
        ~expected:(if kind = "script" then "identity" else "rotate-clockwise")
        ~actual:(Layout.transform_name (List.hd line.Layout.attachments).Layout.attachment_transform);
      Check.equal_bool "tate-chu-yoko does not replace the annotation's parent writing mode"
        ~expected:true ~actual:((List.hd line.Layout.attachments).Layout.attachment_writing_mode = Model.Vertical_rl))
    ["ruby"; "script"; "reference-mark"; "phonetic"]

let annotation_declaration_order () : unit =
  let base = shaped_pieces em Model.Full_em (List.init 8 (fun _ -> p "日")) in
  let reading = shaped_pieces { Model.inline = 500; block = 500 } Model.Full_em
      [p ~advance:500 "に"; p ~advance:500 "ほ"] in
  let declarations = [
    { Construct.range = (0, 6); kind = Construct.Ruby {
        ruby_kind = Construct.Group; annotation = reading;
        runs = [{ Construct.run_base = (0, 6); run_annotation = (0, 6) }]; } };
    { Construct.range = (6, 12); kind = Construct.Emphasis_dots { mark = 0x2022 } };
    { Construct.range = (12, 18); kind = Construct.Script { annotation = reading; position = Construct.Superscript } };
    { Construct.range = (18, 24); kind = Construct.Reference_mark { annotation = reading } };
  ] in
  List.iter (fun mode ->
    let compose constructs =
      let paragraph = Paragraph.build ~text:base ~line_extent:20000 ~constructs
          ~writing_mode:mode () in
      match (Pipeline.compose paragraph (Style.default ())).Layout.lines with
      | [line] -> line.Layout.attachments
      | _ -> failwith "mixed annotations must remain on one line"
    in
    let baseline = compose declarations in
    List.iter (fun order ->
      let actual = compose (List.map (List.nth declarations) order) in
      Check.equal_string "mixed annotations follow original declaration ordinals including zero"
        ~expected:"0 0 1 1 2 2 3 3"
        ~actual:(String.concat " " (List.map (fun attachment ->
          string_of_int attachment.Layout.attachment_construct) actual));
      List.iteri (fun ordinal original ->
        let expected = List.filter (fun attachment ->
          attachment.Layout.attachment_construct = original) baseline
          |> List.map (fun attachment ->
            { attachment with Layout.attachment_construct = ordinal }) in
        let observed = List.filter (fun attachment ->
          attachment.Layout.attachment_construct = ordinal) actual in
        Check.equal_bool "ordering preserves every placement field and within-construct sequence"
          ~expected:true ~actual:(observed = expected)) order)
      [[0; 1; 2; 3]; [1; 0; 3; 2]; [3; 2; 1; 0]; [2; 1; 0; 3]])
    [Model.Horizontal_tb; Model.Vertical_rl]

let grouped_signs () =
  List.iter
    (fun sign ->
      List.iter
        (fun level ->
          List.iter
            (fun table ->
              let style = Style.build [ ("kinsoku.level", level); ("adjustment.reduction_table", table) ] in
              List.iter
                (fun (alignment, extent, adjusted) ->
                  let expected =
                    if level = "strict" || sign = celsius then 500
                    else if table = "table-5" then 750
                    else adjusted
                  in
                  let digit = p ~advance:500 ~frame:Model.Half_em ~role:Model.Grouped_numeral "1" in
                  Check.equal_string (Printf.sprintf "1%s at %s %s %d" sign level table extent)
                    ~expected:(Printf.sprintf "0 %d" expected)
                    ~actual:(first_line (placed ~style ~extent ~alignment ~break_after:2
                                          [ digit; p sign; p ideograph ])))
                [ (Paragraph.Start, 2000, 750); (Paragraph.Justify, 1600, 625); (Paragraph.Justify, 2000, 1000) ])
            [ "table-3"; "table-4"; "table-5" ])
        [ "strict"; "loose"; "very-loose" ])
    [ "%"; fullwidth_percent; celsius ]

let expansion_classes () =
  List.iter
    (fun (level, mechanism, iteration) ->
      let style = kinsoku ~iteration level mechanism in
      List.iter
        (fun mark ->
          let permitted =
            level <> "very-strict" && mark <> hiragana_iteration_mark
            && (mark <> ideographic_iteration_mark || iteration <> "prohibited" || level = "very-loose")
          in
          let second = if permitted then 1125 else 1000 in
          let check extent a b =
            Check.equal_string
              (Printf.sprintf "Expansion at %s%s for %s %s %s" a b level mechanism iteration)
              ~expected:(Printf.sprintf "0 %d %d" second (extent - 1000))
              ~actual:(first_line (placed ~style ~extent ~break_after:3
                         [ p a; p b; p ideograph; p ideograph ]))
          in
          check 3250 mark em_dash;
          check 3500 full_stop mark)
        [ ideographic_iteration_mark; prolonged_sound_mark; "ぁ"; "ァ"; hiragana_iteration_mark ])
    kinsoku_combinations

(** A regular search charges each inspected slot, even when its break is forbidden. *)
let regular_search_charges () =
  let work extent forced pieces =
    let breaks =
      List.init 5 (fun i ->
          let point = i + 1 in
          (point, if point = forced then Paragraph.Mandatory else Paragraph.Allowed))
    in
    let paragraph, _ = built_paragraph ~extent ~breaks ~constructs:[] pieces in
    Pipeline.paragraph_search_work paragraph (Style.default ()) (Pipeline.prepare_candidates paragraph)
  in
  let plain = List.init 6 (fun _ -> p ideograph) in
  let blocked = List.mapi (fun i item -> if i = 3 then p closing_bracket else item) plain in
  Check.equal_int "a fitting partition charges every start" ~expected:21 ~actual:(work 6000 0 plain);
  Check.equal_int "a forbidden end still contributes to later searches"
    ~expected:18 ~actual:(work 6000 0 blocked);
  Check.equal_int "a required break separates the candidate lists"
    ~expected:12 ~actual:(work 6000 3 plain);
  Check.equal_int "a tied floor does not stop the search"
    ~expected:15 ~actual:(work 1000 0 plain);
  Check.equal_int "the accumulated overrun delays the stopping point"
    ~expected:21 ~actual:(work 1 0 plain)

let run () =
  regular_search_charges ();
  grouped_signs ();
  expansion_classes ();
  annotation_declaration_order ();
  western_ruby_solid_setting ();
  annotation_orientation_domain ();
  annotation_native_geometry ();
  let rendered_shares shares =
    shares |> Array.to_list |> List.map Int64.to_string |> String.concat ","
  in
  let apportioned amount weights capacities remainder =
    Pipeline.apportion amount (Array.of_list weights) (Array.of_list capacities) remainder
    |> rendered_shares
  in
  Check.equal_string "a weighted level leaves an exact first share unchanged"
    ~expected:"3,2,1"
    ~actual:(apportioned 6L [ 2; 1; 1 ] [ 100L; 100L; 100L ] "leading");
  Check.equal_string "the trailing answer gives the same leftover unit to the other fractional share"
    ~expected:"3,1,2"
    ~actual:(apportioned 6L [ 2; 1; 1 ] [ 100L; 100L; 100L ] "trailing");
  Check.equal_string "a site at its limit is removed before the weighted level is settled"
    ~expected:"1,13,26"
    ~actual:(apportioned 40L [ 1; 1; 2 ] [ 1L; 100L; 100L ] "leading");
  Check.equal_string "a product wider than int64 is divided before its leading remainder is assigned"
    ~expected:"9223372032559808512,4294967295"
    ~actual:
      (apportioned Int64.max_int [ 2_147_483_647; 1 ]
         [ Int64.max_int; Int64.max_int ] "leading");
  Check.equal_string "ruby gives nothing to a weight that is not positive"
    ~expected:"0,1,0"
    ~actual:
      (Pipeline.ruby_shares 1 [ -1; 1; 1 ] "leading"
      |> Array.to_list |> List.map string_of_int |> String.concat ",");
  Check.equal_string "phonetic ruby keeps its positional remainder even beside an integral share"
    ~expected:"2,0,0"
    ~actual:
      (Pipeline.phonetic_shares 2 [ 2; 1; 1 ] "leading"
      |> Array.to_list |> List.map string_of_int |> String.concat ",");
  Check.equal_string "phonetic ruby divides products wider than int64 before narrowing"
    ~expected:"2147483647,2147483647,2147483647"
    ~actual:
      (Pipeline.phonetic_shares (3 * 2_147_483_647)
         [ 2_147_483_647; 2_147_483_647; 2_147_483_647 ] "trailing"
      |> Array.to_list |> List.map string_of_int |> String.concat ",");
  let parts ?(em = 1000) ?(measure = 1000) width =
    Pipeline.shortfall_parts ~em ~width:(Int64.of_int width) ~measure:(Int64.of_int measure)
  in
  Check.equal_int "a line that fits exactly falls short by nothing" ~expected:0 ~actual:(parts 1000);
  Check.equal_int "and so does a line past the measure" ~expected:0 ~actual:(parts 1001);
  Check.equal_int "at 720 to the em a shortfall's count in parts is the shortfall itself"
    ~expected:2 ~actual:(parts ~em:720 ~measure:720 718);
  Check.equal_int "a tenth of an em short is 72 parts" ~expected:72 ~actual:(parts 900);
  Check.equal_int "99 short at 1,000 to the em is 71.28 parts and counts 71" ~expected:71
    ~actual:(parts 901);
  Check.equal_int "11,499 short counts 8,279" ~expected:8_279 ~actual:(parts ~measure:12_000 501);
  Check.equal_int "11,500 short is 8,280 exactly" ~expected:8_280 ~actual:(parts ~measure:12_000 500);
  Check.equal_int "half a part rounds up" ~expected:1 ~actual:(parts ~em:1440 ~measure:1440 1439);
  Check.equal_int "and a part and a half rounds up to two" ~expected:2
    ~actual:(parts ~em:1440 ~measure:1440 1437);
  Check.equal_int "a thousand ems short is 720,000 parts" ~expected:720_000
    ~actual:(parts ~measure:1_000_000 0);
  Check.equal_int "and more than a thousand ems short counts as a thousand" ~expected:720_000
    ~actual:(parts ~measure:2_000_000 0);
  Check.equal_int "the cap is a thousand of the paragraph's own ems, whatever its unit"
    ~expected:720_000 ~actual:(parts ~em:1 ~measure:2_000 0);
  Check.equal_int "the count reads the shortfall against the em, not the unit it is stated in"
    ~expected:(parts 900) ~actual:(parts ~em:64_000 ~measure:64_000 57_600);

  let badness ?(is_last = false) ?(preference = "least-adjustment") parts =
    Pipeline.line_badness parts is_last preference
  in
  Check.equal_int "a line that falls short by nothing costs nothing" ~expected:0
    ~actual:(badness 0);
  Check.equal_int "a line that is not the last costs a hundred times its square" ~expected:400
    ~actual:(badness 2);
  Check.equal_int "two hundred times under even-texture" ~expected:800
    ~actual:(badness ~preference:"even-texture" 2);
  Check.equal_int "the last line's square counts once" ~expected:9_801
    ~actual:(badness ~is_last:true 99);
  Check.equal_int "under either preference" ~expected:9_801
    ~actual:(badness ~is_last:true ~preference:"even-texture" 99);
  Check.equal_int "the largest badness, a thousand ems short under even-texture, is exact"
    ~expected:103_680_000_000_000
    ~actual:(badness ~preference:"even-texture" 720_000);

  let overrun width = Pipeline.line_overrun ~width ~measure:720L in
  Check.equal_int "a line that fits runs nothing past the measure" ~expected:0
    ~actual:(overrun 720L);
  Check.equal_int "nor does a short one" ~expected:0 ~actual:(overrun 2L);
  Check.equal_int "an overrun is counted in the paragraph's own unit, exactly" ~expected:619
    ~actual:(overrun 1_339L);
  Check.equal_int "and is neither squared nor capped below the ceiling"
    ~expected:((3 * 2_147_483_647) - 720)
    ~actual:(overrun (Int64.of_int (3 * 2_147_483_647)));
  Check.equal_int "an overrun past the ceiling stops at it" ~expected:Num.cost_ceiling
    ~actual:(overrun Int64.max_int);

  let cost overrun rest = { Pipeline.overrun; Pipeline.rest } in
  Check.ok "a smaller overrun wins however large the rest"
    (Pipeline.cost_precedes (cost 0 Num.cost_ceiling) (cost 1 0));
  Check.ok "between equal overruns the smaller rest wins"
    (Pipeline.cost_precedes (cost 5 1) (cost 5 2));
  Check.equal_bool "an equal cost does not precede, so the earlier start keeps a tie"
    ~expected:false ~actual:(Pipeline.cost_precedes (cost 5 2) (cost 5 2));
  Check.ok "two costs add component by component, each stopping at the ceiling"
    (Pipeline.add_cost (cost Num.cost_ceiling 1) (cost 1 Num.cost_ceiling)
    = cost Num.cost_ceiling Num.cost_ceiling);

  Check.equal_int "a discretionary break costs 5,184,000" ~expected:5_184_000
    ~actual:Pipeline.discretionary_charge;
  Check.ok "which is more than a line 227 parts short costs and less than one 228 short"
    (badness 227 < Pipeline.discretionary_charge && Pipeline.discretionary_charge < badness 228);
  Check.equal_int "a cluster of warichu imbalance costs what a line one em short does"
    ~expected:(badness 720) ~actual:Pipeline.warichu_charge_per_cluster;
  Check.equal_int "a formula break before an operator costs what a line ten ems short does"
    ~expected:(badness 7_200) ~actual:Pipeline.formula_charge_before_operator;
  Check.equal_int "and one before neither of §3.7.4's classes twice that" ~expected:10_368_000_000
    ~actual:Pipeline.formula_charge_elsewhere;
  Check.equal_int "a last line costs 51,840,000,000 for each cluster short of the widow minimum"
    ~expected:51_840_000_000 ~actual:Pipeline.widow_charge_per_cluster;

  let overlaid =
    Paragraph.build
      ~text:
        (text ~frame:Model.Proportional "a+=\xcc\xb8c"
           [ cluster 0 1 500; cluster 1 2 500; cluster 2 5 500; cluster 5 6 500 ])
      ~line_extent:8000
      ~constructs:[ { Construct.range = (0, 6); Construct.kind = Construct.Formula } ]
      ~alignment:Paragraph.Start ()
  in
  Check.equal_int "a formula break before a math operator's cluster is the second priority"
    ~expected:Pipeline.formula_charge_before_operator
    ~actual:(Pipeline.formula_break_penalty overlaid 1);
  Check.equal_int "and one before a cluster of = and U+0338 is before neither class, as the cluster is set"
    ~expected:Pipeline.formula_charge_elsewhere
    ~actual:(Pipeline.formula_break_penalty overlaid 2);

  let example = worked_paragraph () in
  let even = Style.build [ ("adjustment.preference", "even-texture") ] in
  Check.equal_string "the worked example's line a" ~expected:"(0, 400)"
    ~actual:(line_cost_of example 0 1);
  Check.equal_string "its line a b fills the measure" ~expected:"(0, 0)"
    ~actual:(line_cost_of example 0 2);
  Check.equal_string "its line b" ~expected:"(0, 51552400)" ~actual:(line_cost_of example 1 2);
  Check.equal_string "its one line runs 619 past the measure and costs nothing else"
    ~expected:"(619, 0)" ~actual:(line_cost_of example 0 3);
  Check.equal_string "its last line b c" ~expected:"(0, 9801)" ~actual:(line_cost_of example 1 3);
  Check.equal_string "its last line c" ~expected:"(0, 10201)" ~actual:(line_cost_of example 2 3);
  Check.equal_string "its line a under even-texture" ~expected:"(0, 800)"
    ~actual:(line_cost_of ~style:even example 0 1);
  Check.equal_string "its line b under even-texture" ~expected:"(0, 103104800)"
    ~actual:(line_cost_of ~style:even example 1 2);
  Check.equal_string "its last line c with a minimum of two, in the second search"
    ~expected:"(0, 51840010201)"
    ~actual:(line_cost_of ~widow:(Paragraph.Minimum_clusters 2) example 2 3);
  Check.equal_string "its line a with the break after it declared discretionary"
    ~expected:"(0, 5184400)"
    ~actual:(line_cost_of (worked_paragraph ~first_break:Paragraph.Discretionary ()) 0 1);
  List.iter
    (fun scale ->
      let at what = Printf.sprintf "%s, at %d to the em" what (720 * scale) in
      let compose ?(style = Style.default ()) paragraph =
        ranges_of (Pipeline.compose paragraph style)
      in
      Check.equal_string (at "the worked example's tie goes to the last line that starts earliest")
        ~expected:"0-3 | 3-9" ~actual:(compose (worked_paragraph ~scale ()));
      Check.equal_string (at "even-texture weighs the first line's shortfall double")
        ~expected:"0-6 | 6-9" ~actual:(compose ~style:even (worked_paragraph ~scale ()));
      Check.equal_string (at "a discretionary break after the first cluster moves the break")
        ~expected:"0-6 | 6-9"
        ~actual:(compose (worked_paragraph ~scale ~first_break:Paragraph.Discretionary ()));
      Check.equal_string (at "a widow minimum of two is bought by shortening the line before it")
        ~expected:"0-3 | 3-9"
        ~actual:
          (compose ~style:even
             (worked_paragraph ~scale ~widow:(Paragraph.Minimum_clusters 2) ())))
    [ 1; 25 ];

  let stopless =
    Paragraph.build
      ~text:
        (text "\xe4\xba\x9c\t\xe4\xbb\xa5"
           [ cluster 0 3 1000; cluster ~frame:Model.Proportional 3 4 500; cluster 4 7 1000 ])
      ~line_extent:3000 ~tab_stops:[ at 500 ] ~alignment:Paragraph.Start ()
  in
  Check.equal_string "a line that keeps a tab sign with no stop left runs the whole ceiling past the measure"
    ~expected:(Printf.sprintf "(%d, 0)" Num.cost_ceiling)
    ~actual:(line_cost_of stopless 0 2);
  Check.equal_string "so the paragraph sends the sign to the next line, where its stop is ahead of it"
    ~expected:"0-3 | 3-7" ~actual:(ranges_of (Pipeline.compose stopless (Style.default ())));

  let pulled =
    Paragraph.build
      ~text:
        (text "\xe3\x80\x8c\xe4\xba\x9c\xe4\xbb\xa5\xe5\xae\x87"
           [
             cluster ~frame:Model.Proportional 0 3 100;
             cluster 3 6 100;
             cluster 6 9 1100;
             cluster 9 12 100;
           ])
      ~line_extent:1000
      ~breaks:
        [
          { Paragraph.offset = 6; Paragraph.kind = Paragraph.Allowed };
          { Paragraph.offset = 9; Paragraph.kind = Paragraph.Allowed };
        ]
      ~alignment:Paragraph.Start ()
  in
  let pattern_3 = Style.build [ ("spacing.line_head_opening_bracket", "pattern-3") ] in
  Check.equal_string "pattern-3 with no first-line indent sets the first line's bracket at the origin, so 「亜 is 200 wide, 576 parts short"
    ~expected:"(0, 33177600)" ~actual:(line_cost_of ~style:pattern_3 pulled 0 1);
  Check.equal_string "以 alone runs 100 past the measure" ~expected:"(100, 0)"
    ~actual:(line_cost_of ~style:pattern_3 pulled 1 2);
  Check.equal_string "the last line after it is 900 short" ~expected:"(0, 419904)"
    ~actual:(line_cost_of ~style:pattern_3 pulled 2 3);
  Check.equal_string "a line from the break after the second cluster runs 200 past the measure"
    ~expected:"(200, 0)" ~actual:(line_cost_of ~style:pattern_3 pulled 1 3);
  Check.equal_string "and the paragraph on one line is the 1,400 its clusters advance, 400 past the measure"
    ~expected:"(400, 0)" ~actual:(line_cost_of ~style:pattern_3 pulled 0 3);
  Check.equal_string "so 以 takes a line of its own, the least any arrangement runs past the measure"
    ~expected:"0-6 | 6-9 | 9-12" ~actual:(ranges_of (Pipeline.compose pulled pattern_3));
  Check.equal_string "with the bracket at the origin and nothing before it"
    ~expected:"0 100"
    ~actual:
      (match (Pipeline.compose pulled pattern_3).Layout.lines with
      | line :: _ ->
        String.concat " "
          (List.map
             (fun (placement : Layout.placement) -> string_of_int placement.Layout.inline)
             line.Layout.clusters)
      | [] -> "no line");

  let spaced =
    Paragraph.build
      ~text:
        (text "A \xe3\x80\x8c\xe4\xba\x9c\xe4\xbb\xa5\xe5\xae\x87"
           [
             cluster ~frame:Model.Proportional 0 1 500;
             cluster ~frame:Model.Proportional 1 2 250;
             cluster ~frame:Model.Proportional 2 5 100;
             cluster 5 8 100;
             cluster 8 11 1100;
             cluster 11 14 100;
           ])
      ~line_extent:1000
      ~breaks:
        [
          { Paragraph.offset = 1; Paragraph.kind = Paragraph.Mandatory };
          { Paragraph.offset = 8; Paragraph.kind = Paragraph.Allowed };
          { Paragraph.offset = 11; Paragraph.kind = Paragraph.Allowed };
        ]
      ~alignment:Paragraph.Start ()
  in
  let table_3 = Style.build [ ("adjustment.reduction_table", "table-3") ] in
  Check.equal_string "a line that opens at a Western word space before an opening bracket gives back nothing after the space under Table 3, so it is the 1,400 its clusters advance"
    ~expected:"(400, 0)" ~actual:(line_cost_of ~style:table_3 spaced 1 4);
  Check.equal_string "and the same line without its last cluster runs 300 past the measure" ~expected:"(300, 0)"
    ~actual:(line_cost_of ~style:table_3 spaced 1 3);
  Check.equal_string "the same line without its last two clusters is 200 wide, 576 parts short"
    ~expected:"(0, 33177600)" ~actual:(line_cost_of ~style:table_3 spaced 1 2);
  Check.equal_string "the last line is 900 short" ~expected:"(0, 419904)"
    ~actual:(line_cost_of ~style:table_3 spaced 3 4);
  Check.equal_string "a line from the break after the bracket's neighbor runs 200 past the measure"
    ~expected:"(200, 0)" ~actual:(line_cost_of ~style:table_3 spaced 2 4);
  Check.equal_string "so the paragraph breaks wherever the caller allowed, and 以 alone runs past the measure"
    ~expected:"0-1 | 1-8 | 8-11 | 11-14" ~actual:(ranges_of (Pipeline.compose spaced table_3));

  let second_line (layout : Layout.t) : string =
    match layout.Layout.lines with
    | _ :: line :: _ -> built_of { layout with Layout.lines = [ line ] }
    | _ -> "no second line"
  in
  let bracketed =
    compose_built ~style:table_3 ~alignment:Paragraph.Justify ~breaks:[ (1, Paragraph.Mandatory) ]
      ~extent:2400 ~constructs:[]
      [
        p ~frame:Model.Proportional ~advance:500 "A";
        p ~frame:Model.Proportional ~advance:250 " ";
        p opening_bracket;
        p katakana;
        p katakana;
      ]
  in
  Check.equal_string "a bracket after a line-head word space stands at the origin under Table 3, and the line is as wide as it is"
    ~expected:"(2500/1000) [0:1000+0 0:1000+500 500:1000+1000 1500:1000+1000] []"
    ~actual:(second_line bracketed);
  Check.equal_string "and layout.overfull says so" ~expected:"layout.overfull warning [1,11] 3.8.1"
    ~actual:(diagnostics_of bracketed);

  let table_4 = Style.build [ ("adjustment.reduction_table", "table-4") ] in
  let dotted =
    compose_built ~style:table_4 ~alignment:Paragraph.Justify ~breaks:[ (2, Paragraph.Mandatory) ]
      ~extent:2600 ~constructs:[]
      [
        p ideograph;
        p ~role:Model.Sentence_terminator question_mark;
        p ideographic_space;
        p middle_dot;
        p ideograph;
        p ideograph;
      ]
  in
  Check.equal_string "a middle dot after a line-head one em stands at the origin under Table 4, and the quarter em after it gives back what the line needs"
    ~expected:"(2600/1000) [0:1000+0 0:1000+750 600:1000+1000 1600:1000+1000] []"
    ~actual:(second_line dotted);
  Check.equal_string "so the line fits and nothing is reported" ~expected:""
    ~actual:(diagnostics_of dotted);

  let tentsuki =
    compose_built ~alignment:Paragraph.Justify
      ~breaks:
        [ (3, Paragraph.Allowed); (6, Paragraph.Allowed); (7, Paragraph.Mandatory) ]
      ~extent:3900 ~constructs:[]
      [
        p ideograph;
        p ideograph;
        p ~role:Model.Sentence_terminator question_mark;
        p ideographic_space;
        p ideograph;
        p ideograph;
        p ideograph;
        p ideograph;
      ]
  in
  Check.equal_string "a line that opens at a sentence-final one em is costed at the width it is set at"
    ~expected:"0-9 | 9-21 | 21-24" ~actual:(ranges_of tentsuki);
  Check.equal_string "and a justified one opens nothing after the em, so it stays tentsuki"
    ~expected:"(3900/1000) [0:1000+0 0:1000+1000 1450:1000+1000 2900:1000+1000] []"
    ~actual:(second_line tentsuki);

  let note_size = { Model.inline = 500; Model.block = 500 } in
  let after_warichu =
    compose_built ~alignment:Paragraph.Start
      ~breaks:[ (1, Paragraph.Allowed); (2, Paragraph.Mandatory) ] ~extent:5000
      ~constructs:[ Warichu (0, 2) ]
      [
        p ~size:note_size ~advance:500 "A";
        p ~role:Model.Sentence_terminator ~size:note_size ~advance:500 question_mark;
        p ideographic_space;
        p ideograph;
      ]
  in
  Check.equal_string "a sentence terminator inside a warichu does not collapse an ideographic space on the outer line"
    ~expected:"(2000/1000) [0:1000+1000 1000:1000+1000] []"
    ~actual:(second_line after_warichu);

  let head_indent ?(bracket_size = em) (indent : int) : int =
    let paragraph =
      Paragraph.build
        ~text:
          (text "\xe3\x80\x88\xe6\x97\xa5"
             [ cluster ~size:bracket_size 0 3 bracket_size.Model.inline; cluster 3 6 1000 ])
        ~line_extent:4000 ~first_line_indent:indent ()
    in
    Pipeline.line_head_indent paragraph pattern_3 ~line_start:0 ~line_end:2 ~line_index:0
  in
  List.iter
    (fun (indent, expected) ->
      Check.equal_int
        (Printf.sprintf "pattern-3 under a first-line indent of %d sets the first line's bracket at max(0, %d - 500)" indent indent)
        ~expected ~actual:(head_indent indent))
    [ (0, 0); (250, 0); (499, 0); (500, 0); (501, 1); (1000, 500) ];
  Check.equal_int "the half em is the bracket's own, rounded up: 501 of an em of 1,001" ~expected:0
    ~actual:(head_indent ~bracket_size:{ Model.inline = 1001; Model.block = 1001 } 501);
  Check.equal_int "and an indent one past it keeps one" ~expected:1
    ~actual:(head_indent ~bracket_size:{ Model.inline = 1001; Model.block = 1001 } 502);
  let spaced_bracket =
    Paragraph.build
      ~text:
        (text " \xe3\x80\x88"
           [ cluster ~frame:Model.Proportional 0 1 250; cluster 1 4 1000 ])
      ~line_extent:4000 ()
  in
  let pattern_2 = Style.build [ ("spacing.line_head_opening_bracket", "pattern-2") ] in
  Check.equal_int "a collapsed word space does not hide the line-head bracket" ~expected:500
    ~actual:
      (Pipeline.line_head_indent spaced_bracket pattern_2 ~line_start:0 ~line_end:2 ~line_index:1);
  Check.equal_int "the bracket beyond the line is ignored" ~expected:0
    ~actual:
      (Pipeline.line_head_indent spaced_bracket pattern_2 ~line_start:0 ~line_end:1 ~line_index:1);
  Check.equal_string "an opening bracket and two ideographs under pattern-3 with a first-line indent of 250 set the bracket at the origin"
    ~expected:"(2500/1000) [0:0+500 500:0+1000 1500:0+1000] []"
    ~actual:
      (built ~style:pattern_3 ~indent:250 ~extent:4000 ~constructs:[]
         [ p opening_bracket; p ideograph; p ideograph ]);

  let two = text "\xe6\x97\xa5\xe6\x9c\xac" [ cluster 0 3 1000; cluster 3 6 1000 ] in
  Check.returns "a well formed paragraph" (fun () ->
      Paragraph.build ~text:two ~line_extent:1000 ());
  Check.raises "clusters that leave a byte uncovered" (fun () ->
      Paragraph.build ~text:(text "\xe6\x97\xa5\xe6\x9c\xac" [ cluster 0 3 1000 ])
        ~line_extent:1000 ());
  Check.raises "a cluster boundary inside a scalar" (fun () ->
      Paragraph.build
        ~text:(text "\xe6\x97\xa5\xe6\x9c\xac" [ cluster 0 2 1000; cluster 2 6 1000 ])
        ~line_extent:1000 ());
  Check.raises "a negative advance" (fun () ->
      Paragraph.build ~text:(text "A" [ cluster 0 1 (-1) ]) ~line_extent:1000 ());
  Check.raises "a size of nothing" (fun () ->
      Paragraph.build ~text:(text ~size:{ Model.inline = 0; Model.block = 1000 } "A"
                               [ cluster 0 1 1000 ])
        ~line_extent:1000 ());
  Check.raises "a measure of nothing" (fun () -> Paragraph.build ~text:two ~line_extent:0 ());
  Check.raises "a negative first-line indent" (fun () ->
      Paragraph.build ~text:two ~line_extent:1000 ~first_line_indent:(-1) ());
  Check.raises "a first-line indent as wide as the measure" (fun () ->
      Paragraph.build ~text:two ~line_extent:1000 ~first_line_indent:1000 ());
  Check.raises "a break inside a scalar" (fun () ->
      Paragraph.build ~text:two ~line_extent:1000
        ~breaks:[ { Paragraph.offset = 1; Paragraph.kind = Paragraph.Allowed } ]
        ());
  Check.raises "two breaks at one offset" (fun () ->
      Paragraph.build ~text:two ~line_extent:1000
        ~breaks:
          [
            { Paragraph.offset = 3; Paragraph.kind = Paragraph.Allowed };
            { Paragraph.offset = 3; Paragraph.kind = Paragraph.Mandatory };
          ]
        ());
  Check.raises "a full-em cluster holding two ideographs" (fun () ->
      Paragraph.build ~text:(text "\xe6\x97\xa5\xe6\x9c\xac" [ cluster 0 6 1000 ])
        ~line_extent:1000 ());
  Check.returns "a proportional cluster holding a ligature" (fun () ->
      Paragraph.build
        ~text:(text ~frame:Model.Proportional "fi" [ cluster 0 2 800 ])
        ~line_extent:1000 ());

  let paragraph =
    Paragraph.build ~text:two ~line_extent:1000
      ~breaks:[ { Paragraph.offset = 3; Paragraph.kind = Paragraph.Allowed } ]
      ()
  in
  Check.equal_int "the terminal break is added" ~expected:2
    ~actual:(Array.length paragraph.Paragraph.breaks);
  Check.ok "and it is mandatory"
    (Paragraph.is_mandatory paragraph.Paragraph.breaks.(1));

  let layout = Pipeline.compose paragraph (Style.default ()) in
  Check.equal_int "two lines" ~expected:2 ~actual:(List.length layout.Layout.lines);
  Check.equal_int "no diagnostics" ~expected:0 ~actual:(List.length layout.Layout.diagnostics);
  (match layout.Layout.lines with
  | [ first; second ] ->
    Check.equal_int "the first line starts at the origin" ~expected:0
      ~actual:first.Layout.inline_origin;
    Check.equal_int "and is one em wide" ~expected:1000 ~actual:first.Layout.inline_extent;
    Check.equal_int "the second line is one em down" ~expected:1000
      ~actual:second.Layout.block_origin;
    Check.equal_int "and holds one placement" ~expected:1
      ~actual:(List.length second.Layout.clusters)
  | _ -> Check.ok "two lines" false);

  Check.equal_string "quick-start/two-lines"
    ~expected:
      "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"quick-start/two-lines\",\"response\":{\"lines\":[{\"range\":[0,3],\"inline_origin\":0,\"block_origin\":0,\"inline_extent\":1000,\"block_extent\":1000,\"clusters\":[{\"origin\":{\"cluster\":0},\"range\":[0,3],\"inline\":0,\"block\":0,\"advance\":1000,\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"writing_mode\":\"horizontal-tb\",\"transform\":\"identity\"}],\"attachments\":[],\"trims\":[]},{\"range\":[3,6],\"inline_origin\":0,\"block_origin\":1000,\"inline_extent\":1000,\"block_extent\":1000,\"clusters\":[{\"origin\":{\"cluster\":1},\"range\":[3,6],\"inline\":0,\"block\":1000,\"advance\":1000,\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"writing_mode\":\"horizontal-tb\",\"transform\":\"identity\"}],\"attachments\":[],\"trims\":[]}],\"diagnostics\":[]}}"
    ~actual:
      (compose_json
         (envelope "quick-start/two-lines"
            "{\"source\":\"\xe6\x97\xa5\xe6\x9c\xac\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":1000},{\"range\":[3,6],\"advance\":1000}],\"line_extent\":1000,\"breaks\":[{\"offset\":3,\"kind\":\"allowed\"}],\"writing_mode\":\"horizontal-tb\",\"style\":\"jlreq-2020\"}"));

  Check.equal_string "3.5.3/end-alignment-shifts-origin-without-changing-extent"
    ~expected:
      "{\"protocol\":\"jlreq.conformance.paragraph/1\",\"spec\":\"jlreq-2020-08-11+unicode-17.0.0\",\"id\":\"end\",\"response\":{\"lines\":[{\"range\":[0,6],\"inline_origin\":3000,\"block_origin\":0,\"inline_extent\":2000,\"block_extent\":1000,\"clusters\":[{\"origin\":{\"cluster\":0},\"range\":[0,3],\"inline\":3000,\"block\":0,\"advance\":1000,\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"writing_mode\":\"horizontal-tb\",\"transform\":\"identity\"},{\"origin\":{\"cluster\":1},\"range\":[3,6],\"inline\":4000,\"block\":0,\"advance\":1000,\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"writing_mode\":\"horizontal-tb\",\"transform\":\"identity\"}],\"attachments\":[],\"trims\":[]}],\"diagnostics\":[]}}"
    ~actual:
      (compose_json
         (envelope "end"
            "{\"source\":\"\xe6\x97\xa5\xe6\x9c\xac\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,3],\"advance\":1000},{\"range\":[3,6],\"advance\":1000}],\"line_extent\":5000,\"alignment\":\"end\",\"style\":\"jlreq-2020\"}"));

  let tail = p "x" in
  let three_kanji = [ p kanji; p kanji; p kanji; tail ] in

  Check.equal_string "two third-stage boundaries share what fits under their ceilings"
    ~expected:"0 1250 2500"
    ~actual:(first_line (placed ~extent:3500 ~break_after:3 three_kanji));
  Check.equal_string "and a wider line takes each of them exactly to its quarter em"
    ~expected:"0 1300 2600"
    ~actual:(first_line (placed ~extent:3600 ~break_after:3 three_kanji));
  Check.equal_string "and past them the fourth step re-levels the same boundaries"
    ~expected:"0 1600 3200"
    ~actual:(first_line (placed ~extent:4200 ~break_after:3 three_kanji));
  Check.equal_string "two residual boundaries split the shortfall evenly"
    ~expected:"0 1250 2500"
    ~actual:
      (first_line
         (placed ~extent:3500 ~break_after:3
            [ p kanji; p ideographic_space; p kanji; tail ]));
  Check.equal_string "a third-stage boundary is filled before a residual one"
    ~expected:"0 1375 2500"
    ~actual:
      (first_line
         (placed ~extent:3500 ~break_after:3
            [ p kanji; p kanji; p ideographic_space; tail ]));
  Check.equal_string "an odd shortfall leaves its last unit at the leading boundary"
    ~expected:"0 1251 2501"
    ~actual:(first_line (placed ~extent:3501 ~break_after:3 three_kanji));
  Check.equal_string "or at the trailing one" ~expected:"0 1250 2501"
    ~actual:
      (first_line
         (placed ~extent:3501 ~break_after:3
            ~style:(Style.build [ ("adjustment.remainder", "trailing") ])
            three_kanji));
  let kanji_western =
    [ p kanji; p ~frame:Model.Proportional "A"; p kanji; p kanji; tail ]
  in
  Check.equal_string "a half em is the default ceiling" ~expected:"0 1450 2900 3900"
    ~actual:(first_line (placed ~extent:4900 ~break_after:4 kanji_western));
  Check.equal_string "a third of an em is the alternative" ~expected:"0 1334 2668 3900"
    ~actual:
      (first_line
         (placed ~extent:4900 ~break_after:4 ~style:(ceiling "third-em") kanji_western));
  Check.equal_string "and a fixed quarter em opens nothing there at all"
    ~expected:"0 1250 2500 3900"
    ~actual:(first_line (placed ~extent:4900 ~break_after:4 ~style:(ceiling "rigid") kanji_western));
  Check.equal_string "the ceiling question governs cl-19 against cl-27"
    ~expected:"0 1250 2500 3750"
    ~actual:
      (first_line
         (placed ~extent:4750 ~break_after:4 ~style:(ceiling "rigid")
            [ p kanji; p unit_sign; p kanji; p kanji; tail ]));
  Check.equal_string "and not cl-16 against cl-27" ~expected:"0 1375 2750 3750"
    ~actual:
      (first_line
         (placed ~extent:4750 ~break_after:4 ~style:(ceiling "rigid")
            [ p katakana; p unit_sign; p katakana; p kanji; tail ]));
  let inseparable left right =
    first_line
      (placed ~extent:2250 ~break_after:2 [ p left; p right; tail ])
  in
  Check.equal_string "two occurrences of one inseparable character stay solid" ~expected:"0 1000"
    ~actual:(inseparable kunoji_upper kunoji_upper);
  Check.equal_string "and so do the two halves of one repeat mark" ~expected:"0 1000"
    ~actual:(inseparable kunoji_upper kunoji_lower);
  Check.equal_string "two different kinds open a quarter em" ~expected:"0 1250"
    ~actual:(inseparable em_dash ellipsis);
  let postfixed before =
    first_line (placed ~extent:2250 ~break_after:2 [ before; p celsius; tail ])
  in
  Check.equal_string "an ordinary Western character opens a quarter em" ~expected:"0 1250"
    ~actual:(postfixed (p ~frame:Model.Proportional "Z"));
  Check.equal_string "a European numeral does not" ~expected:"0 1000"
    ~actual:(postfixed (p ~frame:Model.Proportional "1"));
  Check.equal_string "and neither does a declared quantity symbol" ~expected:"0 1000"
    ~actual:(postfixed (p ~frame:Model.Proportional ~role:Model.Quantity_symbol "Z"));
  let words =
    [
      p ~advance:500 "A"; p ~advance:333 " "; p ~advance:500 "B"; p ~advance:500 "C";
    ]
  in
  Check.equal_string "a small shortfall is taken by the word space alone" ~expected:"0 500 933"
    ~actual:
      (first_line (placed ~paragraph_frame:Model.Proportional ~extent:1433 ~break_after:3 words));
  Check.equal_string "a larger one carries on into the fourth step" ~expected:"0 750 1500"
    ~actual:
      (first_line (placed ~paragraph_frame:Model.Proportional ~extent:2000 ~break_after:3 words));
  Check.equal_string "a word space at either line edge opens nothing" ~expected:"0 0 500"
    ~actual:
      (first_line
         (placed ~paragraph_frame:Model.Proportional ~extent:2000 ~break_after:3
            [
              p ~advance:333 " "; p ~advance:500 "A"; p ~advance:333 " "; p ~advance:500 "B";
            ]));
  Check.equal_string "a line set flush at the start is left short" ~expected:"0 1000 2000"
    ~actual:
      (first_line (placed ~alignment:Paragraph.Start ~extent:4200 ~break_after:3 three_kanji));
  Check.equal_string "and the last line of a paragraph is left short too"
    ~expected:"0 1000 2000 3000"
    ~actual:(first_line (placed ~extent:5200 ~break_after:4 three_kanji));

  let digit ?(advance = 500) ?size at = p ~frame:Model.Proportional ~advance ?size at in
  Check.equal_string "vertical composition orients each cluster for itself"
    ~expected:"(2250/1000) 0:0:750:vertical-rl/rotate-clockwise 750:0:500:vertical-rl/identity 1250:0:1000:vertical-rl/identity"
    ~actual:
      (vertical ~extent:4000
         [ digit "1"; p ~frame:Model.Half_em ~advance:500 "A"; p kanji ]);
  Check.equal_string "and horizontal composition sets everything upright"
    ~expected:"(2250/1000) 0:0:750:horizontal-tb/identity 750:0:500:horizontal-tb/identity 1250:0:1000:horizontal-tb/identity"
    ~actual:
      (vertical ~mode:Model.Horizontal_tb ~extent:4000
         [ digit "1"; p ~frame:Model.Half_em ~advance:500 "A"; p kanji ]);
  Check.equal_string "a tate-chu-yoko run is centered across the line" ~expected:"(1000/1000) 0:-500:500:horizontal-tb/tate-chu-yoko 0:0:500:horizontal-tb/tate-chu-yoko"
    ~actual:(vertical ~extent:4000 ~runs:[ (0, 2) ] [ digit "1"; digit "2" ]);
  Check.equal_string "and a run wider than the em fills the line it widened"
    ~expected:"(1000/1233) 0:-933:300:horizontal-tb/tate-chu-yoko 0:-500:433:horizontal-tb/tate-chu-yoko 0:0:500:horizontal-tb/tate-chu-yoko"
    ~actual:
      (vertical ~extent:4000 ~runs:[ (0, 3) ]
         [ digit ~advance:300 "1"; digit ~advance:433 "2"; digit ~advance:500 "3" ]);
  Check.equal_string "a member's block em is what the run takes up along the line"
    ~expected:"(1400/1000) 0:-500:500:horizontal-tb/tate-chu-yoko 0:0:500:horizontal-tb/tate-chu-yoko"
    ~actual:
      (vertical ~extent:4000 ~runs:[ (0, 2) ]
         [
           digit "1";
           digit ~size:{ Model.inline = 1000; Model.block = 1400 } "2";
         ]);
  Check.equal_string "a run takes a half em after a comma and before an opening bracket"
    ~expected:"(3000/1000) 0:0:1000:vertical-rl/identity 1000:-500:500:horizontal-tb/tate-chu-yoko 1000:0:500:horizontal-tb/tate-chu-yoko 2500:0:500:vertical-rl/identity"
    ~actual:
      (vertical ~extent:6000 ~runs:[ (1, 3) ]
         [ p ideographic_comma; digit "1"; digit "2"; p opening_bracket ]);
  Check.equal_string "and is solid against an ideograph and against a middle dot"
    ~expected:"(2750/1000) 0:0:1000:vertical-rl/identity 1000:-500:500:horizontal-tb/tate-chu-yoko 1000:0:500:horizontal-tb/tate-chu-yoko 2000:0:750:vertical-rl/identity"
    ~actual:
      (vertical ~extent:6000 ~runs:[ (1, 3) ]
         [ p kanji; digit "1"; digit "2"; p middle_dot ]);
  let reduced_tcy =
    compose_pieces ~alignment:Paragraph.Justify ~extent:1400 ~runs:[ (0, 2) ]
      ~breaks:[ (3, Paragraph.Mandatory) ]
      [ digit "1"; digit "2"; p ~frame:Model.Half_em ~advance:500 middle_dot; p ideograph ]
  in
  Check.equal_string "reduction cannot take a quarter em from the natural zero before a middle dot"
    ~expected:"(1500/1000) 0:-500:500:horizontal-tb/tate-chu-yoko 0:0:500:horizontal-tb/tate-chu-yoko 1000:0:750:vertical-rl/identity | (1000/1000) 0:-1000:1000:vertical-rl/identity"
    ~actual:(lines_of reduced_tcy);
  Check.equal_string "a line that remains too wide reports the overrun instead of overlapping the run"
    ~expected:"layout.overfull" ~actual:(codes_of reduced_tcy);
  Check.equal_string "Table 6 may open the same naturally solid kind of boundary"
    ~expected:"(2500/1000) 0:-500:500:horizontal-tb/tate-chu-yoko 0:0:500:horizontal-tb/tate-chu-yoko 1500:0:1000:vertical-rl/rotate-clockwise | (1000/1000) 0:-1000:1000:vertical-rl/identity"
    ~actual:
      (vertical ~alignment:Paragraph.Justify ~extent:2500 ~runs:[ (0, 2) ]
         ~breaks:[ (3, Paragraph.Mandatory) ]
         [ digit "1"; digit "2"; p ~frame:Model.Proportional "A"; p ideograph ]);
  Check.equal_string "a half em after a closing bracket, and after a full stop"
    ~expected:"(4000/1000) 0:0:1000:vertical-rl/identity 1000:-250:500:horizontal-tb/tate-chu-yoko 2000:0:1000:vertical-rl/identity 3000:-250:500:horizontal-tb/tate-chu-yoko"
    ~actual:
      (vertical ~extent:8000 ~runs:[ (1, 2); (3, 4) ]
         [ p closing_bracket; digit "1"; p full_stop; digit "2" ]);
  Check.equal_string "the half em before an opening bracket survives a line end"
    ~expected:"(1500/1000) 0:-500:500:horizontal-tb/tate-chu-yoko 0:0:500:horizontal-tb/tate-chu-yoko | (500/1000) 0:-1000:500:vertical-rl/identity"
    ~actual:
      (vertical ~extent:2000 ~runs:[ (0, 2) ]
         ~breaks:[ (2, Paragraph.Mandatory) ]
         [ digit "1"; digit "2"; p opening_bracket ]);
  Check.equal_string "expansion opens between two runs and never inside one"
    ~expected:"(3500/1000) 0:-500:500:horizontal-tb/tate-chu-yoko 0:0:500:horizontal-tb/tate-chu-yoko 1250:-500:500:horizontal-tb/tate-chu-yoko 1250:0:500:horizontal-tb/tate-chu-yoko 2500:-500:500:horizontal-tb/tate-chu-yoko 2500:0:500:horizontal-tb/tate-chu-yoko | (1000/1000) 0:-1000:1000:vertical-rl/identity"
    ~actual:
      (vertical ~extent:3500 ~alignment:Paragraph.Justify
         ~runs:[ (0, 2); (2, 4); (4, 6) ] ~breaks:[ (6, Paragraph.Mandatory) ]
         [ digit "1"; digit "2"; digit "3"; digit "4"; digit "5"; digit "6"; p kanji ]);
  Check.raises "a break inside a tate-chu-yoko run" (fun () ->
      compose_pieces ~extent:4000 ~runs:[ (0, 2) ] ~breaks:[ (1, Paragraph.Allowed) ]
        [ digit "1"; digit "2" ]);
  Check.raises "and a mandatory one, which is no more divisible" (fun () ->
      compose_pieces ~extent:4000 ~runs:[ (0, 2) ] ~breaks:[ (1, Paragraph.Mandatory) ]
        [ digit "1"; digit "2" ]);
  Check.raises "and one in horizontal composition, where the run sets nothing"
    (fun () ->
      compose_pieces ~mode:Model.Horizontal_tb ~extent:4000 ~runs:[ (0, 2) ]
        ~breaks:[ (1, Paragraph.Allowed) ] [ digit "1"; digit "2" ]);
  Check.returns "a break at the run's own edge" (fun () ->
      compose_pieces ~extent:4000 ~runs:[ (0, 2) ] ~breaks:[ (2, Paragraph.Allowed) ]
        [ digit "1"; digit "2"; p kanji ]);
  Check.returns "and one between two runs set side by side" (fun () ->
      compose_pieces ~extent:4000 ~runs:[ (0, 2); (2, 4) ] ~breaks:[ (2, Paragraph.Allowed) ]
        [ digit "1"; digit "2"; digit "3"; digit "4" ]);
  Check.equal_string "a space the caller calls a grouped numeral is still a word space"
    ~expected:"(3000/1000) 0:0:1000:vertical-rl/identity 1000:0:1000:vertical-rl/identity 2000:0:1000:vertical-rl/identity"
    ~actual:
      (vertical ~extent:6000
         [ p kanji; p ~role:Model.Grouped_numeral " "; p kanji ]);
  Check.equal_string "and a proportional hyphen is a Western character" ~expected:"(3000/1000) 0:0:1250:vertical-rl/identity 1250:0:750:vertical-rl/rotate-clockwise 2000:0:1000:vertical-rl/identity"
    ~actual:(vertical ~extent:6000 [ p kanji; digit hyphen; p kanji ]);
  let iteration_mark = "\xe3\x83\xbd" in
  let prolonged = "\xe3\x83\xbc" in
  let base = "\xe6\x97\xa5" in
  let hiragana = "\xe3\x81\x82" in
  let flush = Style.build [ ("ruby.group_distribution", "flush") ] in
  let phonetic = Style.build [ ("ruby.jukugo_layout", "phonetic") ] in
  let mono_over neighbor =
    ruby ~kind:Construct.Mono ~base_first:1 ~runs:[ (1, 3) ] ~extent:16000
      [ p neighbor; p base; p kanji ]
  in

  Check.equal_string "a reading is set over a kana neighbor"
    ~expected:"(3250/1500) [0+1000 1000+1250 2250+1000] [750:0:500 1250:0:500 1750:0:500]"
    ~actual:(mono_over iteration_mark);
  Check.equal_string "and not over one that is written in neither kana"
    ~expected:"(3500/1500) [0+1250 1250+1250 2500+1000] [1000:0:500 1500:0:500 2000:0:500]"
    ~actual:(mono_over prolonged);
  Check.equal_string "a group run over one base character is centered on it"
    ~expected:"(3000/1500) [0+1000 1000+1000 2000+1000] [750:0:500 1250:0:500 1750:0:500]"
    ~actual:
      (ruby ~kind:Construct.Group ~base_first:1 ~runs:[ (1, 3) ] ~extent:16000
         [ p hiragana; p base; p hiragana ]);
  Check.equal_string "whatever the document answers for group ruby"
    ~expected:"(3000/1500) [0+1000 1000+1000 2000+1000] [750:0:500 1250:0:500 1750:0:500]"
    ~actual:
      (ruby ~style:flush ~kind:Construct.Group ~base_first:1 ~runs:[ (1, 3) ] ~extent:16000
         [ p hiragana; p base; p hiragana ]);
  Check.equal_string "a group run over two opens them apart instead"
    ~expected:"(5000/1500) [0+1250 1250+1500 2750+1250 4000+1000] [1000:0:500 1500:0:500 2000:0:500 2500:0:500 3000:0:500 3500:0:500]"
    ~actual:
      (ruby ~kind:Construct.Group ~base_first:1 ~runs:[ (2, 6) ] ~extent:16000
         [ p hiragana; p base; p base; p hiragana ]);
  Check.equal_string "an odd centering and an odd pair of shares part company"
    ~expected:"(3665/1333) [0+1333 1333+1332 2665+1000] [1001:0:333 1334:0:333 1667:0:333 2000:0:333 2333:0:333]"
    ~actual:
      (ruby ~reading_em:333 ~kind:Construct.Mono ~base_first:1 ~runs:[ (1, 5) ] ~extent:16000
         [ p kanji; p base; p kanji ]);
  Check.equal_string "§F.3's total is the least one the compound fits at"
    ~expected:"(5350/1400) [0+1075 1075+1075 2150+1100 3250+1100 4350+1000] [1075:0:400 1475:0:400 1875:0:400 2275:0:400 2750:0:400 3150:0:400 3550:0:400 3950:0:400]"
    ~actual:
      (ruby ~style:phonetic ~reading_em:400 ~kind:Construct.Jukugo ~base_first:1
         ~runs:[ (1, 3); (1, 1); (1, 4) ] ~extent:16000
         [ p kanji; p base; p base; p base; p kanji ]);
  Check.raises "a break inside one base character group" (fun () ->
      compose_ruby ~kind:Construct.Group ~base_first:1 ~runs:[ (2, 3) ] ~extent:1000
        ~breaks:[ 2 ] [ p hiragana; p base; p base; p hiragana ]);
  Check.returns "and one between two runs of a jukugo compound" (fun () ->
      compose_ruby ~kind:Construct.Jukugo ~base_first:1 ~runs:[ (1, 2); (1, 2) ] ~extent:1000
        ~breaks:[ 2 ] [ p hiragana; p base; p base; p hiragana ]);
  Check.raises "a mono-ruby run over two base characters" (fun () ->
      compose_ruby ~kind:Construct.Mono ~base_first:1 ~runs:[ (2, 3) ] ~extent:16000
        [ p hiragana; p base; p base; p hiragana ]);
  Check.returns "and a jukugo run over two of them" (fun () ->
      compose_ruby ~kind:Construct.Jukugo ~base_first:1 ~runs:[ (2, 3); (1, 2) ] ~extent:16000
        [ p hiragana; p base; p base; p base; p hiragana ]);
  Check.raises "a group ruby stating two runs" (fun () ->
      compose_ruby ~kind:Construct.Group ~base_first:1 ~runs:[ (1, 2); (1, 2) ] ~extent:16000
        [ p hiragana; p base; p base; p hiragana ]);
  Check.returns "and one stating a single run over both base characters" (fun () ->
      compose_ruby ~kind:Construct.Group ~base_first:1 ~runs:[ (2, 4) ] ~extent:16000
        [ p hiragana; p base; p base; p hiragana ]);
  let dot = "\xe2\x80\xa2" in
  let sesame = "\xef\xb9\x85" in
  let note at = p ~size:{ Model.inline = 500; Model.block = 500 } ~advance:500 at in
  let bracket at = p ~role:Model.Warichu_bracket at in

  Check.equal_string "an emphasis mark is half its own base character and centered on it"
    ~expected:"(1600/1500) [0:500+1000 1000:500+600] [250:0:0 1150:200:0]"
    ~actual:
      (built ~extent:2000 ~constructs:[ Emphasis (0, 2, dot) ]
         [ p base; p ~size:{ Model.inline = 600; Model.block = 600 } ~advance:600 base ]);
  Check.equal_string "and sits on the other side of the line in vertical composition"
    ~expected:"(1600/1500) [0:-500+1000 1000:-500+600] [250:0:0 1150:-200:0]"
    ~actual:
      (built ~mode:Model.Vertical_rl ~extent:2000 ~constructs:[ Emphasis (0, 2, sesame) ]
         [ p base; p ~size:{ Model.inline = 600; Model.block = 600 } ~advance:600 base ]);

  Check.equal_string "the center is the advance on the line and not the em box"
    ~expected:"(3500/1500) [0:500+1250 1250:500+1250 2500:500+1000] [1625:0:0]"
    ~actual:(built ~extent:6000 ~constructs:[ Emphasis (1, 2, dot) ] [ p base; p base; p base ]);
  Check.equal_string "expansion opens inside an emphasis run, one complex per character"
    ~expected:
      "(3500/1500) [0:500+1000 1250:500+1000 2500:500+1000] [250:0:0 1500:0:0 2750:0:0] | (2000/1000) [0:1500+1000 1000:1500+1000] []"
    ~actual:
      (built ~alignment:Paragraph.Justify ~extent:3500 ~breaks:[ (3, Paragraph.Mandatory) ]
         ~constructs:[ Emphasis (0, 3, dot) ]
         [ p base; p base; p base; p base; p base ]);
  Check.equal_string "and never inside one superscript's complex"
    ~expected:
      "(3000/1500) [0:500+1000 1000:500+1000 2000:500+1000] [1250:0:500] | (2000/1000) [0:1500+1000 1000:1500+1000] []"
    ~actual:
      (built ~alignment:Paragraph.Justify ~extent:3500 ~breaks:[ (3, Paragraph.Mandatory) ]
         ~constructs:[ Ornament ("script", 0, 3, 1) ]
         [ p base; p base; p base; p base; p base ]);
  Check.equal_string "a superscript is centered on its complex, and hangs over it when longer"
    ~expected:"(1000/1500) [0:500+1000] [-250:0:500 250:0:500 750:0:500]"
    ~actual:(built ~extent:4000 ~constructs:[ Ornament ("script", 0, 1, 3) ] [ p base ]);
  Check.equal_string "and a reference mark is set the same way"
    ~expected:"(2000/1500) [0:500+1000 1000:500+1000] [750:0:500]"
    ~actual:
      (built ~extent:4000 ~constructs:[ Ornament ("reference-mark", 0, 2, 1) ]
         [ p base; p base ]);
  Check.equal_string "the katatsuki answer selects nothing there"
    ~expected:"(2000/1500) [0:500+1000 1000:500+1000] [750:0:500]"
    ~actual:
      (built ~style:(Style.build [ ("ruby.alignment", "katatsuki") ]) ~extent:4000
         ~constructs:[ Ornament ("script", 0, 2, 1) ] [ p base; p base ]);
  Check.raises "a break inside one superscript's complex" (fun () ->
      compose_built ~extent:1000 ~breaks:[ (1, Paragraph.Allowed) ]
        ~constructs:[ Ornament ("script", 0, 2, 1) ] [ p base; p base ]);
  Check.raises "and one inside a reference mark" (fun () ->
      compose_built ~extent:1000 ~breaks:[ (1, Paragraph.Allowed) ]
        ~constructs:[ Ornament ("reference-mark", 0, 2, 1) ] [ p base; p base ]);
  Check.returns "and one inside an emphasis run, which is one complex per character"
    (fun () ->
      compose_built ~extent:1000 ~breaks:[ (1, Paragraph.Allowed) ]
        ~constructs:[ Emphasis (0, 2, dot) ] [ p base; p base ]);
  List.iter
    (fun constructs ->
      Check.equal_string "a nested note preserves both outer sublines"
        ~expected:"(1000/1000) [0:0+500 500:0+500 0:500+500 500:500+500] []"
        ~actual:(built ~extent:4000 ~constructs [ note base; note base; note base; note base ]))
    [
      [ Warichu (0, 4); Warichu (1, 3) ];
      [ Warichu (1, 3); Warichu (0, 4) ];
      [ Warichu (0, 4); Warichu (0, 4) ];
    ];
  Check.equal_string "a warichu divides into two balanced sublines between its brackets"
    ~expected:
      "(2000/1000) [0:0+500 500:0+500 1000:0+500 500:500+500 1000:500+500 1500:0+500] []"
    ~actual:
      (built ~extent:3000 ~constructs:[ Warichu (0, 6) ]
         ~breaks:[ (2, Paragraph.Allowed); (3, Paragraph.Allowed); (4, Paragraph.Allowed) ]
         [
           bracket opening_bracket; note base; note base; note base; note base;
           bracket closing_bracket;
         ]);
  Check.equal_string "and stacks them the other way in vertical composition"
    ~expected:
      "(2000/1000) [0:0+500 500:0+500 1000:0+500 500:-500+500 1000:-500+500 1500:0+500] []"
    ~actual:
      (built ~mode:Model.Vertical_rl ~extent:3000 ~constructs:[ Warichu (0, 6) ]
         ~breaks:[ (2, Paragraph.Allowed); (3, Paragraph.Allowed); (4, Paragraph.Allowed) ]
         [
           bracket opening_bracket; note base; note base; note base; note base;
           bracket closing_bracket;
         ]);
  Check.equal_string "the note divides where the caller offered a break"
    ~expected:"(1500/1000) [0:0+500 500:0+500 1000:0+500 0:500+500] []"
    ~actual:
      (built ~extent:4000 ~constructs:[ Warichu (0, 4) ] ~breaks:[ (3, Paragraph.Allowed) ]
         [ note base; note base; note base; note base ]);
  Check.equal_string "and at the balance point where the caller offered none"
    ~expected:"(1000/1000) [0:0+500 500:0+500 0:500+500 500:500+500] []"
    ~actual:
      (built ~extent:4000 ~constructs:[ Warichu (0, 4) ]
         [ note base; note base; note base; note base ]);

  Check.equal_string "of two stated positions the one that does not lengthen the second wins"
    ~expected:"(2000/1000) [0:0+500 500:0+500 1000:0+500 1500:0+500 0:500+500 500:500+500] []"
    ~actual:
      (built ~extent:4000 ~constructs:[ Warichu (0, 6) ]
         ~breaks:[ (2, Paragraph.Allowed); (4, Paragraph.Allowed) ]
         [ note base; note base; note base; note base; note base; note base ]);
  Check.equal_string "and the only stated position is taken even where it does lengthen it"
    ~expected:"(1500/1000) [0:0+500 0:500+500 500:500+500 1000:500+500] []"
    ~actual:
      (built ~extent:4000 ~constructs:[ Warichu (0, 4) ] ~breaks:[ (1, Paragraph.Allowed) ]
         [ note base; note base; note base; note base ]);
  Check.equal_string "a Western word space vanishes at either edge of a subline"
    ~expected:"(250/1000) [0:0+0 0:0+250 250:0+0 0:500+250 250:500+0] []"
    ~actual:
      (built ~extent:1000 ~constructs:[ Warichu (0, 5) ] ~breaks:[ (3, Paragraph.Allowed) ]
         [
           p ~frame:Model.Proportional ~size:{ Model.inline = 500; Model.block = 500 }
             ~advance:167 " ";
           p ~frame:Model.Proportional ~size:{ Model.inline = 500; Model.block = 500 }
             ~advance:250 "A";
           p ~frame:Model.Proportional ~size:{ Model.inline = 500; Model.block = 500 }
             ~advance:167 " ";
           p ~frame:Model.Proportional ~size:{ Model.inline = 500; Model.block = 500 }
             ~advance:250 "B";
           p ~frame:Model.Proportional ~size:{ Model.inline = 500; Model.block = 500 }
             ~advance:167 " ";
         ]);
  Check.equal_string "a furiwake sets its declared columns, centered across the line"
    ~expected:"(2000/2200) [0:0+1000 0:1200+1000 1000:1200+1000] []"
    ~actual:
      (built ~extent:3000 ~constructs:[ Furiwake (0, 3, 2, 200) ]
         ~breaks:[ (1, Paragraph.Mandatory) ] [ p base; p base; p base ]);
  Check.equal_string "and centers them the other way in vertical composition"
    ~expected:"(2000/2200) [0:0+1000 0:-1200+1000 1000:-1200+1000] []"
    ~actual:
      (built ~mode:Model.Vertical_rl ~extent:3000 ~constructs:[ Furiwake (0, 3, 2, 200) ]
         ~breaks:[ (1, Paragraph.Mandatory) ] [ p base; p base; p base ]);
  Check.raises "a furiwake that states more splits than it has columns" (fun () ->
      compose_built ~extent:3000 ~constructs:[ Furiwake (0, 3, 2, 200) ]
        ~breaks:[ (1, Paragraph.Mandatory); (2, Paragraph.Mandatory) ]
        [ p base; p base; p base ]);
  Check.raises "and one that states fewer" (fun () ->
      compose_built ~extent:3000 ~constructs:[ Furiwake (0, 3, 3, 200) ]
        ~breaks:[ (1, Paragraph.Mandatory) ] [ p base; p base; p base ]);
  Check.equal_string "a jidori spreads its text over the cells it was given"
    ~expected:"(4000/1000) [0:0+3000 3000:0+1000] []"
    ~actual:(built ~extent:4000 ~constructs:[ Jidori (0, 2, 4) ] [ p base; p base ]);
  Check.equal_string "and pads behind a run with no boundary it may open"
    ~expected:"(3000/1000) [0:0+3000] []"
    ~actual:(built ~extent:4000 ~constructs:[ Jidori (0, 1, 3) ] [ p base ]);
  List.iter
    (fun raw ->
      Check.equal_string "jidori reserves spare room without moving an absolute tab target"
        ~expected:"(6000/1000) [0:0+1000 1000:0+2000 3000:0+3000] []"
        ~actual:
          (built ~extent:7000 ~constructs:[ Jidori (0, 3, 6) ] ~tab_stops:[ at 3000 ]
             [ p "a"; p ~advance:raw "\t"; p "b" ]))
    [ 0; 10; 1000; 9000 ];
  List.iter
    (fun mode ->
      List.iter
        (fun (alignment, expected) ->
          Check.equal_string "jidori aligns an internal target independently of its trailing room"
            ~expected
            ~actual:
              (built ~mode ~extent:8000 ~constructs:[ Jidori (0, 3, 6) ]
                 ~tab_stops:[ at ~alignment 3000 ] [ p "a"; p ~advance:10 "\t"; p "b" ]))
        [
          (Paragraph.Tab_start, "(6000/1000) [0:0+1000 1000:0+2000 3000:0+3000] []");
          (Paragraph.Tab_end, "(6000/1000) [0:0+1000 1000:0+1000 2000:0+4000] []");
          (Paragraph.Tab_center, "(6000/1000) [0:0+1000 1000:0+1500 2500:0+3500] []");
          (Paragraph.Tab_character (Char.code 'b'), "(6000/1000) [0:0+1000 1000:0+2000 3000:0+3000] []");
        ])
    [ Model.Horizontal_tb; Model.Vertical_rl ];
  Check.equal_string "a naturally wider tabbed jidori stays unreduced"
    ~expected:"(6500/1000) [0:0+1000 1000:0+4500 5500:0+1000] []"
    ~actual:
      (built ~extent:8000 ~constructs:[ Jidori (0, 3, 6) ] ~tab_stops:[ at 5500 ]
         [ p "a"; p ~advance:9000 "\t"; p "b" ]);
  Check.equal_string "a jidori ending at its tab keeps its room before an outside target"
    ~expected:"(7000/1000) [0:0+1000 1000:0+5000 6000:0+1000] []"
    ~actual:
      (built ~extent:8000 ~constructs:[ Jidori (0, 2, 6) ] ~tab_stops:[ at 3000 ]
         [ p "a"; p ~advance:10 "\t"; p "b" ]);
  Check.equal_string "zero spare room keeps the natural tab placement"
    ~expected:"(4000/1000) [0:0+1000 1000:0+2000 3000:0+1000] []"
    ~actual:
      (built ~extent:8000 ~constructs:[ Jidori (0, 3, 1) ] ~tab_stops:[ at 3000 ]
         [ p "a"; p ~advance:10 "\t"; p "b" ]);
  Check.equal_string "a later jidori measures natural room at the cursor the earlier run produced"
    ~expected:"(8000/1000) [0:0+3000 3000:0+1000 4000:0+1000 5000:0+1000 6000:0+2000] []"
    ~actual:
      (built ~extent:10000 ~constructs:[ Jidori (2, 5, 4); Jidori (0, 2, 4) ]
         ~tab_stops:[ at 6000 ] [ p base; p base; p "c"; p ~advance:10 "\t"; p "d" ]);
  Check.equal_string "a later ordinary jidori contributes its adjusted field to the earlier tab alignment"
    ~expected:"(11000/1000) [0:0+1000 1000:0+0 1000:0+6000 7000:0+3000 10000:0+1000] []"
    ~actual:
      (built ~extent:15000 ~constructs:[ Jidori (0, 3, 7); Jidori (3, 5, 4) ]
         ~tab_stops:[ at ~alignment:Paragraph.Tab_end 10000 ]
         [ p base; p ~advance:10 "\t"; p base; p base; p base ]);
  List.iter
    (fun constructs ->
      Check.equal_string "future tabbed jidori spacing preserves both declared lengths and origins"
        ~expected:"(14000/1000) [0:0+1000 1000:0+0 1000:0+5000 6000:0+3000 9000:0+1000 10000:0+1000 11000:0+3000] []"
        ~actual:
          (built ~extent:15000 ~constructs
             ~tab_stops:[ at ~alignment:Paragraph.Tab_center 5000; at 11000 ]
             [ p base; p ~advance:10 "\t"; p base; p base; p base; p ~advance:10 "\t"; p base ]))
    [ [ Jidori (0, 3, 6); Jidori (3, 7, 8) ]; [ Jidori (3, 7, 8); Jidori (0, 3, 6) ] ];
  Check.equal_string "future spacing does not shrink an earlier naturally wider jidori"
    ~expected:"(12500/1000) [0:0+1000 1000:0+2000 3000:0+1500 4500:0+1500 6000:0+1000 7000:0+4000 11000:0+1500] []"
    ~actual:
      (built ~extent:15000 ~constructs:[ Jidori (0, 3, 4); Jidori (3, 7, 8) ]
         ~tab_stops:[ at ~alignment:Paragraph.Tab_center 5000; at 11000 ]
         [ p base; p ~advance:10 "\t"; p base; p base; p base; p ~advance:10 "\t"; p base ]);
  Check.equal_string "a preceding plain tab reads the actual prepared jidori prefix"
    ~expected:"(11250/1000) [0:0+1000 1000:0+3250 4250:0+1000 5250:0+1500 6750:0+1000 7750:0+2250 10000:0+1250] []"
    ~actual:
      (built ~extent:20000 ~constructs:[ Jidori (3, 7, 6) ]
         ~tab_stops:[ at ~alignment:Paragraph.Tab_center 6000; at 10000 ]
         [ p "a"; p ~advance:10 "\t"; p "b"; p base; p base; p ~advance:10 "\t"; p "c" ]);
  List.iter
    (fun mode ->
      List.iter
        (fun cells ->
          let layout =
            compose_built ~mode ~extent:20000
              ~constructs:[ Jidori (0, 3, 6); Jidori (3, 7, cells) ]
              ~tab_stops:[ at ~alignment:Paragraph.Tab_center 5000; at 11000 ]
              [ p base; p ~advance:10 "\t"; p base; p base; p base; p ~advance:10 "\t"; p base ]
          in
          match layout.Layout.lines with
          | [ line ] ->
            (match line.Layout.clusters with
            | _ :: _ :: _ :: next :: _ ->
              Check.equal_int "future shares retain the origin used to measure their natural run"
                ~expected:6000 ~actual:next.Layout.inline
            | _ -> Check.equal_int "both jidori runs retain all seven clusters" ~expected:7
                     ~actual:(List.length line.Layout.clusters));
            Check.equal_bool "future prefix growth preserves every captured run floor"
              ~expected:true ~actual:(line.Layout.inline_extent >= 6000 + max 6000 (cells * em.Model.inline))
          | _ -> Check.equal_int "both jidori runs stay on one line" ~expected:1
                   ~actual:(List.length layout.Layout.lines))
        [ 1; 3; 6; 7; 8; 9 ])
    [ Model.Horizontal_tb; Model.Vertical_rl ];
  Check.equal_string "an off-line tab nested inside jidori retains its shaped width"
    ~expected:"(2010/1000) [0:0+1000 1000:0+10 1010:0+1000] []"
    ~actual:
      (built ~extent:8000 ~constructs:[ Jidori (0, 3, 1); Warichu (1, 2) ]
         [ p "a"; p ~advance:10 "\t"; p "b" ]);
  let ruby_tabbed =
    compose_ruby ~kind:Construct.Mono ~base_first:0 ~runs:[ (1, 6) ] ~extent:10000
      ~extra_constructs:[ { Construct.range = (0, 3); kind = Construct.Jidori { cells = 6 } } ]
      ~tab_stops:[ at 5000 ] [ p "a"; p ~advance:10 "\t"; p "b" ]
  in
  (match ruby_tabbed.Layout.lines with
  | [ { Layout.clusters = [ first; _; last ]; inline_extent; _ } ] ->
    Check.equal_int "a jidori tab includes forced ruby spacing in its actual cursor"
      ~expected:5000 ~actual:last.Layout.inline;
    Check.equal_bool "ruby spacing is part of the natural jidori extent exactly once"
      ~expected:true ~actual:(inline_extent >= first.Layout.inline + 6000)
  | _ -> Check.equal_int "the ruby-decorated jidori keeps one line" ~expected:1
           ~actual:(List.length ruby_tabbed.Layout.lines));
  let ruby_after_tab =
    compose_ruby ~kind:Construct.Mono ~base_first:2 ~runs:[ (1, 6) ] ~extent:10000
      ~extra_constructs:[ { Construct.range = (0, 3); kind = Construct.Jidori { cells = 6 } } ]
      ~tab_stops:[ at ~alignment:Paragraph.Tab_end 3000 ]
      [ p "a"; p ~advance:10 "\t"; p "b" ]
  in
  (match ruby_after_tab.Layout.lines with
  | [ { Layout.clusters = [ _; _; last ]; _ } ] ->
    Check.equal_int "an unattainable tab target keeps forced space before its ruby base"
      ~expected:2000 ~actual:last.Layout.inline
  | _ -> Check.equal_int "the ruby target stays on one line" ~expected:1
           ~actual:(List.length ruby_after_tab.Layout.lines));
  List.iter
    (fun mode ->
      let layout =
        compose_built ~mode ~extent:8000 ~constructs:[ Jidori (0, 3, 6); Warichu (1, 2) ]
          [ p "a"; p ~advance:10 "\t"; p "b" ]
      in
      match layout.Layout.lines with
      | [ line ] ->
        Check.equal_int "an off-line tab does not take room away from the nested jidori"
          ~expected:6000 ~actual:line.Layout.inline_extent
      | _ -> Check.equal_int "the nested jidori stays on one line" ~expected:1
               ~actual:(List.length layout.Layout.lines))
    [ Model.Horizontal_tb; Model.Vertical_rl ];
  List.iter
    (fun (required, gap, exposure, expected) ->
      Check.equal_int "the tail reservation respects the exposed alignment and integer parity"
        ~expected ~actual:(Jidori_tabs.reservation ~required ~gap exposure))
    [
      (0, 0, Jidori_tabs.Whole, 0);
      (2, 3, Jidori_tabs.Half true, 0);
      (3, 2, Jidori_tabs.Unaffected, 1);
      (3, 2, Jidori_tabs.Whole, 3);
      (3, 2, Jidori_tabs.Half false, 2);
      (3, 2, Jidori_tabs.Half true, 3);
      (Num.i32_max, 1, Jidori_tabs.Half true, Num.i32_max);
    ];
  Check.equal_string "jidori measures its absolute tab from a prefixed indented cursor"
    ~expected:"(7500/1000) [500:0+1000 1500:0+1000 2500:0+2500 5000:0+2500] []"
    ~actual:
      (built ~extent:10000 ~indent:500 ~constructs:[ Jidori (1, 4, 6) ] ~tab_stops:[ at 5000 ]
         [ p "x"; p "a"; p ~advance:10 "\t"; p "b" ]);
  Check.equal_string "each tab resolves from the adjusted cursor and the last character reserves room"
    ~expected:"(8000/1000) [0:0+1000 1000:0+2000 3000:0+1000 4000:0+1000 5000:0+3000] []"
    ~actual:
      (built ~extent:10000 ~constructs:[ Jidori (0, 5, 8) ] ~tab_stops:[ at 3000; at 5000 ]
         [ p "a"; p ~advance:10 "\t"; p "b"; p ~advance:9000 "\t"; p "c" ]);
  Check.equal_string "spare room at an ordinary boundary absorbed by a tab remains after the run"
    ~expected:"(8000/1000) [0:0+2000 2000:0+1000 3000:0+3000 6000:0+2000] []"
    ~actual:
      (built ~extent:10000 ~constructs:[ Jidori (0, 4, 8) ] ~tab_stops:[ at 6000 ]
         [ p base; p base; p ~advance:10 "\t"; p base ]);
  List.iter
    (fun (alignment, expected) ->
      Check.equal_string "an outside target includes the jidori's reserved tail in its alignment"
        ~expected
        ~actual:
          (built ~extent:10000 ~constructs:[ Jidori (0, 3, 6) ]
             ~tab_stops:[ at ~alignment 5000 ]
             [ p "a"; p ~advance:10 "\t"; p ~advance:500 "b"; p ~advance:500 "c" ]))
    [
      (Paragraph.Tab_start, "(6500/1000) [0:0+1000 1000:0+4000 5000:0+1000 6000:0+500] []");
      (Paragraph.Tab_end, "(6500/1000) [0:0+1000 1000:0+0 1000:0+5000 6000:0+500] []");
      (Paragraph.Tab_center, "(6500/1000) [0:0+1000 1000:0+2500 3500:0+2500 6000:0+500] []");
      (Paragraph.Tab_character (Char.code 'c'), "(6500/1000) [0:0+1000 1000:0+0 1000:0+5000 6000:0+500] []");
    ];
  Check.equal_string "a boundary no line may break at takes none of the surplus"
    ~expected:"(6000/1000) [0:0+2000 2000:0+1000 3000:0+2000 5000:0+1000] []"
    ~actual:
      (built ~extent:9000 ~constructs:[ Jidori (0, 4, 6) ]
         [ p base; p em_dash; p em_dash; p base ]);
  Check.equal_string "and the convention level decides which boundaries they are"
    ~expected:"(6000/1000) [0:0+1667 1667:0+1667 3334:0+1666 5000:0+1000] []"
    ~actual:
      (built ~style:(Style.of_profile "newspaper-2020") ~extent:9000
         ~constructs:[ Jidori (0, 4, 6) ] [ p base; p em_dash; p em_dash; p base ]);
  Check.raises "a break inside a jidori" (fun () ->
      compose_built ~extent:1000 ~breaks:[ (1, Paragraph.Allowed) ]
        ~constructs:[ Jidori (0, 2, 4) ] [ p base; p base ]);
  let latin at = p ~frame:Model.Proportional ~advance:500 at in
  let equals = latin "=" in
  Check.equal_string
    "an independent formula sets a math symbol beside a math operator solid"
    ~expected:"(3250/1000) [0:0+750 750:0+1000 1750:0+1000 2750:0+500] []"
    ~actual:
      (built ~extent:5000 ~constructs:[ Formula (0, 4) ]
         [ latin "a"; equals; latin "+"; latin "b" ]);
  Check.returns "§3.7.4 answers a break before an equals sign inside a formula" (fun () ->
      compose_built ~extent:4500 ~breaks:[ (1, Paragraph.Allowed) ]
        ~constructs:[ Formula (0, 3) ] [ latin "a"; equals; latin "b" ]);
  Check.returns "and one after it" (fun () ->
      compose_built ~extent:4500 ~breaks:[ (2, Paragraph.Allowed) ]
        ~constructs:[ Formula (0, 3) ] [ latin "a"; equals; latin "b" ]);
  Check.raises "and refuses one between two characters that are neither, its two classes being the whole of where a formula may break" (fun () ->
      compose_built ~extent:4500 ~breaks:[ (1, Paragraph.Allowed) ]
        ~constructs:[ Formula (0, 3) ] [ latin "a"; latin "b"; equals ]);
  let tab = p ~frame:Model.Proportional ~advance:500 "\t" in
  let letter at = p ~frame:Model.Proportional ~advance:500 at in
  Check.equal_string "a tab sign moves the text after it to its stop"
    ~expected:"(2500/1000) [0:0+500 500:0+1500 2000:0+500] []"
    ~actual:
      (built ~extent:4000 ~constructs:[] ~tab_stops:[ at 2000 ]
         [ letter "A"; tab; letter "B" ]);
  Check.equal_string "neither boundary touching a tab sign is opened during justification"
    ~expected:
      "(2500/1000) [0:0+500 500:0+1500 2000:0+500] [] | (1000/1000) [0:1000+1000] []"
    ~actual:
      (built ~extent:3000 ~alignment:Paragraph.Justify
         ~breaks:[ (3, Paragraph.Mandatory) ] ~constructs:[] ~tab_stops:[ at 2000 ]
         [
           p ~frame:Model.Half_em ~advance:500 ideographic_comma;
           tab;
           p ~frame:Model.Half_em ~advance:500 opening_bracket;
           p ideograph;
         ]);
  Check.equal_string "a stop the line has passed sends the sign to the next line"
    ~expected:"(1000/1000) [0:0+500 500:0+500] [] | (1500/1000) [0:1000+1000 1000:1000+500] []"
    ~actual:
      (built ~extent:2500 ~constructs:[] ~tab_stops:[ at 1000 ]
         [ letter "A"; letter "A"; tab; letter "B" ]);
  Check.equal_string "and does so even where the line would then end on an opening bracket"
    ~expected:"(1500/1000) [0:0+1000 1000:0+500] [] | (1500/1000) [0:1000+1000 1000:1000+500] []"
    ~actual:
      (built ~extent:2500 ~constructs:[] ~tab_stops:[ at 1000 ]
         [ letter "A"; p opening_bracket; tab; letter "B" ]);
  Check.equal_string "a sign at the line head keeps a stopless stop's line and takes one em"
    ~expected:"(3500/1000) [2000:0+1000 3000:0+500] []"
    ~actual:
      (built ~extent:3000 ~indent:2000 ~constructs:[] ~tab_stops:[ at 1000 ] [ tab; letter "A" ]);
  Check.equal_string "the stops start again at the head of every line"
    ~expected:
      "(1500/1000) [0:0+500 500:0+500 1000:0+500] [] | (1500/1000) [0:1000+1000 1000:1000+500] []"
    ~actual:
      (built ~extent:3000 ~constructs:[] ~tab_stops:[ at 1000; at 1200 ]
         [ letter "A"; tab; letter "B"; tab; letter "C" ]);
  Check.equal_string "and the stops are taken in the order they stand in, not the order stated"
    ~expected:
      "(1500/1000) [0:0+500 500:0+500 1000:0+500] [] | (1500/1000) [0:1000+1000 1000:1000+500] []"
    ~actual:
      (built ~extent:3000 ~constructs:[] ~tab_stops:[ at 1200; at 1000 ]
         [ letter "A"; tab; letter "B"; tab; letter "C" ]);
  Check.equal_string "a sign inside a construct does not end the line, and takes one em"
    ~expected:"(2500/1000) [0:0+500 500:0+500 1000:0+1000 2000:0+500] []"
    ~actual:
      (built ~extent:2500 ~constructs:[ Jidori (0, 4, 2) ] ~tab_stops:[ at 500 ]
         [ letter "A"; letter "A"; tab; letter "B" ]);
  Check.equal_string "and a construct that ends at the sign leaves the cut available"
    ~expected:"(2000/1000) [0:0+500 500:0+1500] [] | (1500/1000) [0:1000+1000 1000:1000+500] []"
    ~actual:
      (built ~extent:2500 ~constructs:[ Jidori (0, 2, 2) ] ~tab_stops:[ at 1000 ]
         [ letter "A"; letter "A"; tab; letter "B" ]);
  let emphasis_tab =
    compose_built ~extent:3000 ~constructs:[ Emphasis (0, 3, dot) ]
      ~tab_stops:[ at 500 ] [ p opening_bracket; p "\t"; p opening_bracket ]
  in
  Check.equal_int "an exhausted tab may cut between two emphasis complexes" ~expected:2
    ~actual:(List.length emphasis_tab.Layout.lines);
  Check.equal_string "a sign inside a warichu keeps the advance it was shaped with"
    ~expected:"(1000/1000) [0:-500+500 500:-500+500 0:500+500] []"
    ~actual:
      (built ~extent:4000 ~constructs:[ Warichu (0, 3) ] ~breaks:[ (2, Paragraph.Allowed) ]
         ~tab_stops:[] [ letter "A"; tab; letter "B" ]);
  Check.equal_string "and the stop past the block is measured from the block's own width"
    ~expected:"(1700/1000) [0:-500+500 500:-500+500 0:500+500 1000:0+200 1200:0+500] []"
    ~actual:
      (built ~extent:4000 ~constructs:[ Warichu (0, 3) ] ~breaks:[ (2, Paragraph.Allowed) ]
         ~tab_stops:[ at 1200 ] [ letter "A"; tab; letter "B"; tab; letter "C" ]);
  Check.raises "a line with more tab signs than the request states stops" (fun () ->
      compose_built ~extent:3000 ~constructs:[] ~tab_stops:[ at 1000 ]
        [ letter "A"; tab; letter "B"; tab; letter "C" ]);
  Check.returns "and the same two signs with a mandatory break between them" (fun () ->
      compose_built ~extent:3000 ~constructs:[] ~tab_stops:[ at 1000 ]
        ~breaks:[ (2, Paragraph.Mandatory) ]
        [ letter "A"; tab; letter "B"; tab; letter "C" ]);
  Check.returns "and more stops than signs" (fun () ->
      compose_built ~extent:3000 ~constructs:[] ~tab_stops:[ at 1000; at 1200 ]
        [ letter "A"; tab; letter "B" ]);
  Check.raises "a stop at the measure" (fun () ->
      compose_built ~extent:2000 ~constructs:[] ~tab_stops:[ at 2000 ]
        [ letter "A"; tab; letter "B" ]);
  Check.raises "and one past it, with no sign to reach it" (fun () ->
      compose_built ~extent:2000 ~constructs:[] ~tab_stops:[ at 2500 ] [ letter "A" ]);
  let five = [ p base; p base; p base; p base; p base ] in
  let every = List.map (fun index -> (index, Paragraph.Allowed)) [ 1; 2; 3; 4 ] in
  Check.equal_string "an unconstrained paragraph fills its first line"
    ~expected:
      "(4000/1000) [0:0+1000 1000:0+1000 2000:0+1000 3000:0+1000] [] | (1000/1000) [0:1000+1000] []"
    ~actual:(built ~alignment:Paragraph.Justify ~extent:4000 ~constructs:[] ~breaks:every five);
  Check.equal_string "a widow minimum of two moves the break and the line opens back out"
    ~expected:
      "(4000/1000) [0:0+1000 1500:0+1000 3000:0+1000] [] | (2000/1000) [0:1000+1000 1000:1000+1000] []"
    ~actual:
      (built ~alignment:Paragraph.Justify ~extent:4000 ~constructs:[] ~breaks:every
         ~widow:(Paragraph.Minimum_clusters 2) five);
  Check.equal_string "a flush line keeps the break and not the measure"
    ~expected:
      "(3000/1000) [0:0+1000 1000:0+1000 2000:0+1000] [] | (2000/1000) [0:1000+1000 1000:1000+1000] []"
    ~actual:
      (built ~alignment:Paragraph.Start ~extent:4000 ~constructs:[] ~breaks:every
         ~widow:(Paragraph.Minimum_clusters 2) five);
  Check.equal_string "a paragraph that cannot avoid a widow reports one"
    ~expected:"layout.widow"
    ~actual:
      (codes_of
         (compose_built ~extent:4000 ~constructs:[] ~breaks:[ (4, Paragraph.Mandatory) ]
            ~widow:(Paragraph.Minimum_clusters 2) five));
  Check.equal_string "the report is a warning over the last line, and it cites §3.5.4"
    ~expected:"layout.widow warning [12,15] 3.5.4"
    ~actual:
      (diagnostics_of
         (compose_built ~extent:4000 ~constructs:[] ~breaks:[ (4, Paragraph.Mandatory) ]
            ~widow:(Paragraph.Minimum_clusters 2) five));
  Check.equal_string "and one that avoids it reports nothing" ~expected:""
    ~actual:
      (codes_of
         (compose_built ~extent:4000 ~constructs:[] ~breaks:every
            ~widow:(Paragraph.Minimum_clusters 2) five));
  Check.raises "an unknown request field" (fun () ->
      compose_json
        (envelope "x"
           "{\"source\":\"A\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,1],\"advance\":1000}],\"line_extent\":1000,\"leading\":1000}"));
  Check.raises "an unknown cluster role" (fun () ->
      compose_json
        (envelope "x"
           "{\"source\":\"A\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,1],\"advance\":1000,\"role\":\"headword\"}],\"line_extent\":1000}"));
  Check.raises "an unknown style setting" (fun () ->
      compose_json
        (envelope "x"
           "{\"source\":\"A\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,1],\"advance\":1000}],\"line_extent\":1000,\"style\":{\"profile\":\"jlreq-2020\",\"spacing.leading\":\"loose\"}}"));
  Check.returns "and a request with every optional field left out" (fun () ->
      compose_json
        (envelope "x"
           "{\"source\":\"A\",\"size\":{\"inline\":1000,\"block\":1000},\"frame\":\"full-em\",\"clusters\":[{\"range\":[0,1],\"advance\":1000}],\"line_extent\":1000}"));
  relaxation_reach ();
  named_entry_reach ();
  identical_pair_reach ();
  construct_break_refusal ();
  integer_contract_edges ()
