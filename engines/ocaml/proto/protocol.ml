(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

(** The conformance protocol: envelope, request, response.

    Every message the runner sends and every message the engine sends back names the protocol it speaks and the revision of the specification it implements.
    A mismatch on either is an input error and not a conformance difference: the runner exits 2 on it, and so does the engine.

    {v {"protocol":"jlreq.conformance.paragraph/1",
    "spec":"jlreq-2020-08-11+unicode-17.0.0",
    "id":"quick-start/two-lines",
    "request":{...}}
    v}

    The response repeats [protocol], [spec] and [id] and replaces [request] with [response].
    The runner associates unique ids in any order, so a dropped, duplicate, or unknown answer is a protocol error rather than a wrong answer, and every request gets exactly one line back.

    The suite files on disk carry two more fields beside [request]: [rules], which is the coverage gate's provenance, and [expected].
    The runner strips both before sending.
    Direct input may also include a complete case.
    The engine checks the recorded response and computes the answer from [request].

    {1 Closed at both ends}

    The schema is [additionalProperties: false] everywhere, and so is this reader.
    A field the engine does not understand may be the one carrying the meaning of the request, and answering it as though the field were absent produces a plausible wrong answer instead of an error.
    Every object below lists the names it accepts and refuses everything else.

    A parsed request is a complete one.
    Milestones that have not arrived yet change what the pipeline {i does} with a construct, never whether this layer reads it:
    an engine that cannot yet set ruby still has to know where the ruby was. *)

open Jlreq

(** The paragraph and document protocols. *)
let protocol = "jlreq.conformance.paragraph/1"
let document_protocol = "jlreq.conformance.document/1"

(** The revision of JLReq, with the Unicode version its derived tables were built from.
    This is a specification identifier and not a version of this engine. *)
let spec = "jlreq-2020-08-11+unicode-17.0.0"

exception Invalid of string

(** Raised on an envelope or a request this engine will not answer. *)

let fail format = Printf.ksprintf (fun message -> raise (Invalid message)) format

type request = {
  id : string;  (** The case identifier, echoed verbatim in the response. *)
  body : Json.t;  (** The [request] object, unexamined at this layer. *)
  number : int;
  version : string;  (** The protocol name to repeat in the response. *)
}

(** Validate recorded data without using its geometry to answer a request. *)
module Expected = struct
  let record fields json =
    match Json.object_value json with
    | None -> false
    | Some values ->
        List.length fields = List.length values
        && List.for_all
             (fun (key, check) -> Option.fold ~none:false ~some:check (List.assoc_opt key values))
             fields

  let items check value =
    Option.fold ~none:false ~some:(List.for_all check) (Json.array_value value)

  let string check value = Option.fold ~none:false ~some:check (Json.string_value value)
  let text = string (fun name -> String.length name > 0)

  let rules value =
    match Json.array_value value with
    | Some (_ :: _ as labels) ->
        List.for_all text labels
        && List.length (List.sort_uniq compare labels) = List.length labels
    | _ -> false

  let choice names = string (fun name -> List.mem name names)

  let offsets check value =
    match Json.array_value value with
    | Some [ first; last ] ->
        (match (Json.integer_value first, Json.integer_value last) with
        | Some start, Some stop -> start >= 0L && check start stop
        | _ -> false)
    | _ -> false

  let number check value = Option.fold ~none:false ~some:check (Json.integer_value value)
  let ordinal = number (fun n -> n >= 0L)
  let scalar = string (fun str -> Option.is_some (Utf8.single_scalar str))

  let units low = number (fun n -> n >= low && n <= 2147483647L)
  let signed = units (-2147483648L)
  let length = units 0L
  let positive = units 1L
  let size = record [ ("inline", positive); ("block", positive) ]

  let placement =
    [ ("inline", signed); ("block", signed); ("advance", length); ("size", size);
      ("writing_mode", choice [ "horizontal-tb"; "vertical-rl" ]);
      ("transform", choice [ "identity"; "rotate-clockwise"; "tate-chu-yoko" ]) ]

  let origin value =
    record [ ("cluster", ordinal) ] value || record [ ("construct", ordinal) ] value

  let cluster =
    record
      (("origin", origin) :: ("range", offsets ( < ))
       :: ("frame", choice [ "full-em"; "proportional"; "half-em" ]) :: placement)

  let attachment value =
    let range, symbol =
      match Json.member "symbol" value with
      | Some mark when Json.is_null mark -> (offsets ( < ), Json.is_null)
      | _ -> (offsets ( = ), scalar)
    in
    record (("construct", ordinal) :: ("symbol", symbol) :: ("range", range) :: placement) value

  let trim =
    record [ ("cluster", ordinal); ("amount", length);
             ("side", choice [ "before"; "after" ]); ("rule", text) ]

  let line =
    record
      [ ("range", offsets ( < )); ("inline_origin", signed); ("block_origin", signed);
        ("inline_extent", length); ("block_extent", length); ("clusters", items cluster);
        ("attachments", items attachment); ("trims", items trim) ]

  let diagnostic =
    record
      [ ("code", text); ("severity", choice [ "info"; "warning"; "error" ]);
        ("range", fun field -> Json.is_null field || offsets ( < ) field); ("jlreq", text) ]

  let paragraph value =
    let refusal =
      record [ ("code", choice [ "input.break-inside-construct" ]); ("range", offsets ( <= )) ]
    in
    let limited =
      record [ ("code", choice [ "compose.construct-limit"; "compose.tab-stop-limit"; "compose.transition-limit" ]);
               ("range", offsets (fun first last -> first = 0L && last >= 0L)) ]
    in
    record [ ("refusal", refusal) ] value
    || record [ ("refusal", limited) ] value
    || record [ ("lines", items line); ("diagnostics", items diagnostic) ] value
  exception Bad_record

  let require condition = if not condition then raise Bad_record
  let get = function Some value -> value | None -> raise Bad_record
  let field obj name = get (Json.member name obj)
  let values obj name = get (Json.array_value (field obj name))
  let name obj key = get (Json.member_string key obj)
  let raw obj key = get (Json.integer_value (field obj key))
  let count obj total = require (List.length (Json.names obj) = total)
  let pair obj key =
    match values obj key with
    | [ a; b ] -> (get (Json.integer_value a), get (Json.integer_value b))
    | _ -> raise Bad_record

  let refusal item =
    count item 3;
    require (text (field item "block_id"));
    let first, last = pair item "range" in
    require (first >= 0L);
    match name item "code" with
    | "input.break-inside-construct" -> first <= last
    | "compose.transition-limit" | "compose.construct-limit" | "compose.tab-stop-limit" | "layout.heading-does-not-fit" -> first = 0L && last >= 0L
    | "layout.footnote-does-not-fit" | "layout.sidenote-does-not-fit" | "layout.line-does-not-fit" -> first < last
    | "layout.table-does-not-fit" | "layout.illustration-does-not-fit" | "layout.label-does-not-fit" -> first = 0L && last = 0L
    | _ -> false

  let mark = record [ ("block_id", text); ("offset", ordinal) ]

  let picture =
    record [ ("anchor", mark); ("size", size);
             ("placement", choice [ "after-reference"; "column-foot"; "next-column";
                                    "inline-start"; "inline-end" ]) ]

  let continuation value =
    Json.is_null value || offsets (fun _ other -> other >= 0L) value

  let fragment item =
    let flag value = value = Json.Bool true || value = Json.Bool false in
    let more = not (Json.is_null (field item "previous")) in
    let last = Json.is_null (field item "next") in
    record
      [ ("anchor", mark); ("size", size); ("previous", continuation); ("next", continuation);
        ("rows", offsets (fun a b -> a < b && (a > 0L) = more));
        ("caption", fun v -> flag v && (not more || v = Json.Bool false));
        ("header", flag); ("leading_rule", ( = ) (Json.Bool true));
        ("trailing_rule", fun v -> flag v && (not last || v = Json.Bool true)) ] item

  let separator side row data rule =
    record [ ("x", length); ("y", length); ("length", positive); ("thickness", positive) ] rule
    && if side then
      raw rule "x" >= Int64.add (raw row "x") (raw data "block_extent")
      && Int64.add (raw rule "x") (raw rule "thickness") <= 2147483647L
    else Int64.add (raw rule "y") (raw rule "thickness") <= raw row "y"

  module Keys = Set.Make (String)
  module Marks = Set.Make (struct
    type t = string * int64
    let compare = compare
  end)

  module Pending = Set.Make (struct
    type t = int64 * Marks.elt
    let compare = compare
  end)

  type part = { key : string; anchor : Marks.elt; last : int64; at : Json.t; after : Json.t; side : bool }

  let closed_part = Option.fold ~none:true ~some:(fun part -> Json.is_null part.after)

  let record_row (marks, body, ids, margin, ending, parallel, pending as state) row =
    let key = name row "block_id" in
    let here = Json.Array [ field row "page"; field row "column" ] in
    require (String.length key > 0 && length (field row "x") && length (field row "y"));
    match (Json.member "table" row, Json.member "illustration" row) with
    | Some table, _ -> count row 6; require (fragment table); state
    | _, Some image -> count row 6; require (picture image); state
    | None, None ->
        let data = field row "line" in
        require (line data);
        let optional_length field_name = match Json.member field_name row with
          | Some value -> require (positive value); 1
          | None -> 0
        in
        let width = optional_length "measure" in
        let extra = width + optional_length "interlinear_before" in
        let elsewhere = Option.fold ~none:true ~some:(fun p -> p.at <> here) in
        let is_endnote = Json.has "endnote" row and side = Json.has "sidenote" row in
        let band = Json.has "parallel_note" row in
        let page = raw row "page" in
        require (band || elsewhere parallel);
        let prior = if band then parallel else if is_endnote then ending else margin in
        let moved = elsewhere prior in
        let kind = if band then "parallel_note" else if is_endnote then "endnote" else if side then "sidenote" else "footnote" in
        (match Json.member kind row with
        | None ->
            count row (6 + extra);
            require (elsewhere margin && closed_part ending && not (Keys.mem key ids));
            let add set cluster = Marks.add (key, fst (pair cluster "range")) set in
            let clear set cluster = Pending.remove (page, (key, fst (pair cluster "range"))) set in
            (List.fold_left add marks (values data "clusters"), Keys.add key body, ids, margin, None,
             parallel, List.fold_left clear pending (values data "clusters"))
        | Some note ->
            count row (7 + extra);
            count note (if is_endnote || band then 3 else 4);
            let target = field note "anchor" in
            let before = field note "previous" and after = field note "next" in
            let first, last = pair data "range" in
            require (mark target && continuation before && continuation after);
            let anchor = (name target "block_id", raw target "offset") in
            (if band then require (width = 1 && positive (field data "block_extent"))
             else if is_endnote then require (width = 1 && elsewhere margin)
             else
               let rule = field note "rule" in
               require (Option.fold ~none:true ~some:(fun p -> Bool.equal p.side side) margin);
               if side then
                 require (positive (field data "block_extent") &&
                          Int64.add (raw row "x") (raw data "block_extent") <= 2147483647L);
               require (if moved then separator side row data rule else Json.is_null rule));
            let remaining = match prior with
            | Some p when String.equal p.key key ->
                require (p.anchor = anchor && p.last = first
                         && p.after = (if moved then here else Json.Null)
                         && before = (if moved then p.at else Json.Null));
                pending
            | _ ->
                require (closed_part prior
                         && first = 0L && Json.is_null before
                         && not (Keys.mem key body || Keys.mem key ids));
                if Marks.mem anchor marks then pending else (
                  require (band && Int64.rem page 2L = 0L);
                  Pending.add (Int64.add page 1L, anchor) pending) in
            let piece = Some { key; anchor; last; at = here; after; side } in
            (marks, body, Keys.add key ids, (if is_endnote || band then margin else piece),
             (if is_endnote then piece else ending), (if band then piece else parallel), remaining))

  let partition spreads rows =
    let column n (previous, cursor, rest) item =
      count item 2;
      let a, b = pair item "lines" in
      let index = raw item "index" in
      require (index > previous && a = cursor && a < b);
      let rec consume at tail =
        if at = b then tail
        else match tail with
          | [] -> raise Bad_record
          | row :: remaining ->
              require (raw row "page" = n && raw row "column" = index);
              consume (Int64.succ at) remaining
      in
      (index, b, consume a rest)
    in
    let page index (n, previous, cursor, rest) leaf =
      let labels = List.filter_map (fun key -> Json.member key leaf) ["running_head";"page_number"] in
      count leaf (3 + List.length labels);
      require (List.is_empty labels || not (List.is_empty (values leaf "columns")));
      let valid = record [("text",text);("size",size);("writing_mode",choice ["horizontal-tb";"vertical-rl"]);
        ("x",signed);("y",signed)] in
      require (List.for_all valid labels);
      let side = name leaf "side" in
      require (raw leaf "number" = n && index = Int64.div n 2L &&
               (side = "left" || side = "right") && side <> previous);
      let _, pos, remaining = List.fold_left (column n) (-1L, cursor, rest) (values leaf "columns") in
      (Int64.succ n, side, pos, remaining)
    in
    let spread (index, state) group =
      count group 2;
      let pages = values group "pages" in
      require (raw group "index" = index && pages <> []);
      (Int64.succ index, List.fold_left (page index) state pages)
    in
    let _, (_, _, _, rest) = List.fold_left spread (0L, (1L, "", 0L, rows)) spreads in
    require (rest = [])

  let document matches_grid value =
    try
      match Json.member "refusal" value with
      | Some refused -> count value 1; refusal refused
      | None ->
          count value 4;
          let grid = field value "grid" and rows = values value "lines" in
          let spreads = values value "spreads" in
          let message = record [ ("block_id", text); ("diagnostic", diagnostic) ] in
          require (matches_grid grid rows && items message (field value "diagnostics"));
          if Json.is_null grid then
            spreads = [] && List.for_all (record [ ("block_id", text); ("line", line) ]) rows
          else (
            require (record [ ("width", positive); ("height", positive); ("line_extent", positive) ] grid);
            partition spreads rows;
            let _, _, _, margin, ending, parallel, pending =
              List.fold_left record_row (Marks.empty, Keys.empty, Keys.empty, None, None, None, Pending.empty) rows
            in
            closed_part margin && closed_part ending && closed_part parallel && Pending.is_empty pending)
    with Bad_record -> false
end

(** Refuse any field of [value] this engine does not read. *)
let closed (what : string) (value : Json.t) (accepted : string list) : unit =
  List.iter
    (fun name ->
      if not (List.mem name accepted) then
        fail "a %s states `%s`, which protocol v1 does not carry" what name)
    (Json.names value)

let object_field (what : string) (value : Json.t) (name : string) : Json.t option =
  match Json.member name value with
  | Some found when Json.is_null found -> fail "%s's %s is null" what name
  | found -> found

let required (what : string) (value : Json.t) (name : string) : Json.t =
  match object_field what value name with
  | Some found -> found
  | None -> fail "%s does not state %s" what name

(** A protocol number as a native [int], inside the [i32] range the schema states. *)
let integer (what : string) (value : Json.t) : int =
  match Json.integer_value value with
  | Some number ->
    let native = Num.clamp_i32 number in
    if not (Int64.equal (Int64.of_int native) number) then
      fail "%s is %Ld, outside the protocol's 32 bit range" what number;
    native
  | None -> fail "%s is not an integer" what

let integer_field (what : string) (value : Json.t) (name : string) : int =
  integer (Printf.sprintf "%s's %s" what name) (required what value name)

let string_field (what : string) (value : Json.t) (name : string) : string =
  match Json.string_value (required what value name) with
  | Some found -> found
  | None -> fail "%s's %s is not a string" what name

let array_field (what : string) (value : Json.t) (name : string) : Json.t list =
  match Json.array_value (required what value name) with
  | Some items -> items
  | None -> fail "%s's %s is not an array" what name

let optional_array (what : string) (value : Json.t) (name : string) : Json.t list =
  match object_field what value name with
  | None -> []
  | Some found -> (
    match Json.array_value found with
    | Some items -> items
    | None -> fail "%s's %s is not an array" what name)

let non_negative (what : string) (value : Json.t) : int =
  let number = integer what value in
  if number < 0 then fail "%s is %d, and may not be negative" what number;
  number

let range_of_json (what : string) (value : Json.t) : int * int =
  match Json.array_value value with
  | Some [ first; last ] ->
    (non_negative (what ^ "'s start") first, non_negative (what ^ "'s end") last)
  | Some _ -> fail "%s is not a pair of offsets" what
  | None -> fail "%s is not a range" what

let range_field (what : string) (value : Json.t) (name : string) : int * int =
  range_of_json (Printf.sprintf "%s's %s" what name) (required what value name)

let one_scalar (what : string) (text : string) : int =
  match Utf8.single_scalar text with
  | Some scalar -> scalar
  | None -> fail "%s is not one Unicode scalar" what

let size_of_json (what : string) (value : Json.t) : Model.size =
  closed (what ^ " size") value [ "inline"; "block" ];
  {
    Model.inline = integer_field what value "inline";
    Model.block = integer_field what value "block";
  }

let frame_of_string (what : string) = function
  | "full-em" -> Model.Full_em
  | "half-em" -> Model.Half_em
  | "proportional" -> Model.Proportional
  | other -> fail "%s names the frame `%s`" what other

let writing_mode_of_string (what : string) = function
  | "horizontal-tb" -> Model.Horizontal_tb
  | "vertical-rl" -> Model.Vertical_rl
  | other -> fail "%s names the writing mode `%s`" what other

let role_of_string (what : string) = function
  | "text" -> Model.Text
  | "decimal-point" -> Model.Decimal_point
  | "digit-group-separator" -> Model.Digit_group_separator
  | "sentence-medial" -> Model.Sentence_medial
  | "sentence-terminator" -> Model.Sentence_terminator
  | "grouped-numeral" -> Model.Grouped_numeral
  | "unit-symbol" -> Model.Unit_symbol
  | "quantity-symbol" -> Model.Quantity_symbol
  | "formula" -> Model.Formula
  | "warichu-bracket" -> Model.Warichu_bracket
  | other -> fail "%s names the role `%s`" what other

let cluster_of_json (value : Json.t) : Model.cluster =
  closed "cluster" value [ "range"; "advance"; "size"; "frame"; "role" ];
  let first, last = range_field "cluster" value "range" in
  {
    Model.first;
    Model.last;
    Model.advance = non_negative "a cluster's advance" (required "cluster" value "advance");
    Model.size_override =
      (match object_field "cluster" value "size" with
      | Some size -> Some (size_of_json "a cluster's" size)
      | None -> None);
    Model.frame_override =
      (match object_field "cluster" value "frame" with
      | None -> None
      | Some value -> (
        match Json.string_value value with
        | Some frame -> Some (frame_of_string "a cluster" frame)
        | None -> fail "a cluster's frame is not a string"));
    Model.role =
      (match object_field "cluster" value "role" with
      | None -> None
      | Some value -> (
        match Json.string_value value with
        | Some role -> Some (role_of_string "a cluster" role)
        | None -> fail "a cluster's role is not a string"));
  }

(** The [shapedText] object: a request's own text, and a ruby, reference mark or script annotation's. *)
let shaped_text_of_json (what : string) (value : Json.t) ~(extra : string list) :
    Model.shaped_text =
  closed what value ([ "source"; "size"; "frame"; "clusters" ] @ extra);
  let text =
    {
      Model.source = string_field what value "source";
      Model.size = size_of_json what (required what value "size");
      Model.frame = frame_of_string what (string_field what value "frame");
      Model.clusters =
        Array.of_list (List.map cluster_of_json (array_field what value "clusters"));
    }
  in
  Normalize.check_measurements text;
  text

let ruby_kind_of_string = function
  | "mono" -> Construct.Mono
  | "group" -> Construct.Group
  | "jukugo" -> Construct.Jukugo
  | other -> fail "a ruby states the kind `%s`" other

let construct_of_json ~document (value : Json.t) : Construct.t =
  let kind_name = string_field "construct" value "kind" in
  let range () = range_field "construct" value "range" in
  match kind_name with
  | "ruby" ->
    closed "construct" value [ "kind"; "range"; "ruby_kind"; "annotation"; "runs" ];
    let runs =
      List.map
        (fun run ->
          closed "ruby run" run [ "base"; "annotation" ];
          {
            Construct.run_base = range_field "ruby run" run "base";
            run_annotation = range_field "ruby run" run "annotation";
          })
        (array_field "construct" value "runs")
    in
    {
      Construct.range = range ();
      Construct.kind =
        Construct.Ruby
          {
            ruby_kind = ruby_kind_of_string (string_field "construct" value "ruby_kind");
            annotation =
              shaped_text_of_json "a ruby annotation" (required "construct" value "annotation")
                ~extra:[];
            runs = runs;
          };
    }
  | "tate-chu-yoko" | "warichu" | "formula" ->
    closed "construct" value [ "kind"; "range" ];
    let kind =
      match kind_name with
      | "tate-chu-yoko" -> Construct.Tate_chu_yoko
      | "warichu" -> Construct.Warichu
      | _ -> Construct.Formula
    in
    { Construct.range = range (); Construct.kind }
  | "emphasis-dots" ->
    closed "construct" value [ "kind"; "range"; "mark" ];
    {
      Construct.range = range ();
      Construct.kind =
        Construct.Emphasis_dots
          { mark = one_scalar "an emphasis mark" (string_field "construct" value "mark") };
    }
  | "furiwake" ->
    closed "construct" value [ "kind"; "range"; "columns"; "line_gap" ];
    {
      Construct.range = range ();
      Construct.kind =
        Construct.Furiwake
          {
            columns = integer_field "construct" value "columns";
            line_gap = non_negative "a furiwake's line gap"
                (required "construct" value "line_gap");
          };
    }
  | "jidori" ->
    closed "construct" value [ "kind"; "range"; "cells" ];
    {
      Construct.range = range ();
      Construct.kind = Construct.Jidori { cells = integer_field "construct" value "cells" };
    }
  | "reference-mark" | "script" ->
    let positioned = document && String.equal kind_name "script" in
    let keys = [ "kind"; "range"; "annotation" ] in
    closed "construct" value (if positioned then "position" :: keys else keys);
    let annotation =
      shaped_text_of_json "a construct annotation" (required "construct" value "annotation")
        ~extra:[]
    in
    let kind =
      if String.equal kind_name "reference-mark" then
        Construct.Reference_mark { annotation }
      else
        let position = match object_field "construct" value "position" with
          | None -> Construct.Superscript
          | Some side ->
              match Json.string_value side with
              | Some "superscript" -> Construct.Superscript
              | Some "subscript" -> Construct.Subscript
              | _ -> fail "invalid script position"
        in
        Construct.Script { annotation; position }
    in
    { Construct.range = range (); Construct.kind }
  | other -> fail "a construct states the kind `%s`" other

let break_of_json (value : Json.t) : Paragraph.break_opportunity =
  closed "break" value [ "offset"; "kind" ];
  {
    Paragraph.offset = non_negative "a break's offset" (required "break" value "offset");
    Paragraph.kind =
      (match string_field "break" value "kind" with
      | "allowed" -> Paragraph.Allowed
      | "mandatory" -> Paragraph.Mandatory
      | "discretionary" -> Paragraph.Discretionary
      | other -> fail "a break states the kind `%s`" other);
  }

let tab_stop_of_json (value : Json.t) : Paragraph.tab_stop =
  closed "tab stop" value [ "position"; "alignment"; "character" ];
  let alignment_name = string_field "tab stop" value "alignment" in
  let character = object_field "tab stop" value "character" in
  let tab_alignment =
    match (alignment_name, character) with
    | "character", Some value -> (
      match Json.string_value value with
      | Some text -> Paragraph.Tab_character (one_scalar "a tab stop's character" text)
      | None -> fail "a character tab stop does not state its character")
    | "character", None -> fail "a character tab stop does not state its character"
    | _, Some _ -> fail "a `%s` tab stop states a character" alignment_name
    | "start", None -> Paragraph.Tab_start
    | "center", None -> Paragraph.Tab_center
    | "end", None -> Paragraph.Tab_end
    | other, None -> fail "a tab stop states the alignment `%s`" other
  in
  { Paragraph.position = integer_field "tab stop" value "position"; Paragraph.tab_alignment }

(** The [style] field: a profile name, or a profile with overrides. *)
let style_of_json (value : Json.t) : Style.t =
  match Json.string_value value with
  | Some profile -> Style.build ~profile []
  | None -> (
    match Json.object_value value with
    | None -> fail "style is neither a profile name nor a set of settings"
    | Some fields ->
      let profile =
        match List.assoc_opt "profile" fields with
        | None -> "jlreq-2020"
        | Some value -> (
          match Json.string_value value with
          | Some profile -> profile
          | None -> fail "the style's profile is not a string")
      in
      let overrides =
        List.filter_map
          (fun (name, setting) ->
            if String.equal name "profile" then None
            else
              match Json.string_value setting with
              | Some answer -> Some (name, answer)
              | None -> fail "the style setting `%s` is not a string" name)
          fields
      in
      Style.build ~profile overrides)

(** One [request] object as a paragraph and the style to set it in. *)
let paragraph_of_json ~document (body : Json.t) : Paragraph.t * Style.t =
  closed "request" body
    [
      "source"; "size"; "frame"; "clusters"; "line_extent"; "breaks"; "constructs"; "tab_stops";
      "first_line_indent"; "alignment"; "widow_minimum_clusters"; "writing_mode"; "style";
    ];
  let text = shaped_text_of_json "request" body
      ~extra:
        [
          "line_extent"; "breaks"; "constructs"; "tab_stops"; "first_line_indent"; "alignment";
          "widow_minimum_clusters"; "writing_mode"; "style";
        ]
  in
  let alignment =
    match object_field "request" body "alignment" with
    | None -> Paragraph.Justify
    | Some value -> (
      match Json.string_value value with
      | Some "start" -> Paragraph.Start
      | Some "center" -> Paragraph.Center
      | Some "end" -> Paragraph.End
      | Some "justify" -> Paragraph.Justify
      | Some other -> fail "the request states the alignment `%s`" other
      | None -> fail "the request's alignment is not a string")
  in
  let widow =
    match object_field "request" body "widow_minimum_clusters" with
    | None -> Paragraph.No_widow
    | Some value ->
      let minimum = integer "the widow minimum" value in
      if minimum < 1 || minimum > 65535 then
        fail "the widow minimum is %d clusters" minimum;
      Paragraph.Minimum_clusters minimum
  in
  let writing_mode =
    match object_field "request" body "writing_mode" with
    | None -> Model.Horizontal_tb
    | Some value -> (
      match Json.string_value value with
      | Some mode -> writing_mode_of_string "the request" mode
      | None -> fail "the request's writing mode is not a string")
  in
  let style =
    match object_field "request" body "style" with
    | None -> Style.default ()
    | Some value -> style_of_json value
  in
  let paragraph =
    Paragraph.build ~text
      ~line_extent:(integer_field "request" body "line_extent")
      ~breaks:(List.map break_of_json (optional_array "request" body "breaks"))
      ~constructs:(List.map (construct_of_json ~document) (optional_array "request" body "constructs"))
      ~tab_stops:(List.map tab_stop_of_json (optional_array "request" body "tab_stops"))
      ~first_line_indent:
        (match object_field "request" body "first_line_indent" with
        | None -> 0
        | Some value -> integer "the first line indent" value)
      ~alignment ~widow ~writing_mode ()
  in
  (paragraph, style)

let json_of_range ((first, last) : int * int) : Json.t =
  Json.Array [ Json.of_int first; Json.of_int last ]

let json_of_size (size : Model.size) : Json.t =
  Json.Object
    [ ("inline", Json.of_int size.Model.inline); ("block", Json.of_int size.Model.block) ]
let json_of_placement (placement : Layout.placement) : Json.t =
  Json.Object
    [
      ( "origin",
        match placement.Layout.origin with
        | Layout.From_cluster ordinal -> Json.Object [ ("cluster", Json.of_int ordinal) ]
        | Layout.From_construct ordinal -> Json.Object [ ("construct", Json.of_int ordinal) ] );
      ("range", json_of_range placement.Layout.range);
      ("inline", Json.of_int placement.Layout.inline);
      ("block", Json.of_int placement.Layout.block);
      ("advance", Json.of_int placement.Layout.advance);
      ("size", json_of_size placement.Layout.size);
      ("frame", Json.String (Model.frame_name placement.Layout.frame));
      ("writing_mode", Json.String (Model.writing_mode_name placement.Layout.writing_mode));
      ("transform", Json.String (Layout.transform_name placement.Layout.transform));
    ]
let json_of_attachment (attachment : Layout.attachment) : Json.t =
  Json.Object
    [
      ("construct", Json.of_int attachment.Layout.attachment_construct);
      ("range", json_of_range attachment.Layout.attachment_range);
      ("inline", Json.of_int attachment.Layout.attachment_inline);
      ("block", Json.of_int attachment.Layout.attachment_block);
      ("advance", Json.of_int attachment.Layout.attachment_advance);
      ("size", json_of_size attachment.Layout.attachment_size);
      ( "writing_mode",
        Json.String (Model.writing_mode_name attachment.Layout.attachment_writing_mode) );
      ("transform", Json.String (Layout.transform_name attachment.Layout.attachment_transform));
      ( "symbol",
        match attachment.Layout.attachment_symbol with
        | Some scalar -> Json.String (Utf8.of_scalar scalar)
        | None -> Json.Null );
    ]
let json_of_trim (trim : Layout.trim) : Json.t =
  Json.Object
    [
      ("cluster", Json.of_int trim.Layout.trim_cluster);
      ("amount", Json.of_int trim.Layout.trim_amount);
      ("side", Json.String (if trim.Layout.trim_before then "before" else "after"));
      ("rule", Json.String trim.Layout.trim_rule);
    ]
let json_of_line (line : Layout.line) : Json.t =
  Json.Object
    [
      ("range", json_of_range line.Layout.line_range);
      ("inline_origin", Json.of_int line.Layout.inline_origin);
      ("block_origin", Json.of_int line.Layout.block_origin);
      ("inline_extent", Json.of_int line.Layout.inline_extent);
      ("block_extent", Json.of_int (Num.clamp_i32 (Int64.of_int line.Layout.block_extent)));
      ("clusters", Json.Array (List.map json_of_placement line.Layout.clusters));
      ("attachments", Json.Array (List.map json_of_attachment line.Layout.attachments));
      ("trims", Json.Array (List.map json_of_trim line.Layout.trims));
    ]
let json_of_diagnostic (diagnostic : Layout.diagnostic) : Json.t =
  Json.Object
    [
      ("code", Json.String diagnostic.Layout.code);
      ("severity", Json.String (Layout.severity_name diagnostic.Layout.severity));
      ( "range",
        match diagnostic.Layout.diagnostic_range with
        | Some range -> json_of_range range
        | None -> Json.Null );
      ("jlreq", Json.String diagnostic.Layout.jlreq);
    ]

(** A layout result as the [response] object.
    Order is fixed rather than incidental: the runner compares parsed values, so field order cannot change an answer, but a stable order makes a captured stdout diffable by eye during development. *)
let response ~(lines : Json.t list) ~(diagnostics : Json.t list) : Json.t =
  Json.Object [ ("lines", Json.Array lines); ("diagnostics", Json.Array diagnostics) ]
let json_of_layout (layout : Layout.t) : Json.t =
  response
    ~lines:(List.map json_of_line layout.Layout.lines)
    ~diagnostics:(List.map json_of_diagnostic layout.Layout.diagnostics)

(** A paragraph that produced no lines and no diagnostics. *)
let empty_response : Json.t = response ~lines:[] ~diagnostics:[]

(** A builder refusal identifies a single byte offset. *)
let break_inside_construct = "input.break-inside-construct"

(** The refusal code determines whether the range names a point or an entire paragraph. *)
let refusal_response code range : Json.t =
  Json.Object
    [
      ( "refusal",
        Json.Object
          [ ("code", Json.String code); ("range", json_of_range range) ]
      );
    ]

(** The envelope carrying one answer. *)
let wrap version ~(id : string) ~(response : Json.t) : Json.t =
  Json.Object
    [
      ("protocol", Json.String version);
      ("spec", Json.String spec);
      ("id", Json.String id);
      ("response", response);
    ]

let envelope_of_response ~id ~response = wrap protocol ~id ~response

(** Compute both nonnegative products before narrowing to the response unit. *)
let grid_span body count gap =
  if body <= 0 || count <= 0 || gap < 0 then fail "invalid page dimension";
  let product size n = Int64.mul (Int64.of_int size) (Int64.of_int n) in
  let total = Int64.add (product body count) (product gap (count - 1)) in
  if Int64.compare total 2147483647L > 0 then fail "page dimension exceeds i32";
  Int64.to_int total

type label_edge = Top_outer | Top_center | Bottom_outer | Bottom_center | Fore_edge

module Leaf_set = Set.Make (Int)

type page_copy = {
  hidden_heads : Leaf_set.t;
  hidden_numbers : Leaf_set.t;
  centered_numbers : Leaf_set.t;
  head_position : label_edge;
  number_position : label_edge;
  clearance : int option;
  label_inset : bool option;
  narrow_pair : bool;
  allow_adjacent : bool;
  odd_head : (string * Model.size) option;
  even_head : (string * Model.size) option;
  page_number : Model.size option;
}

let page_copy value =
  closed "labels" value [ "odd_head"; "even_head"; "page_number"; "head_position"; "number_position"; "gap"; "inset"; "pair_spacing"; "number_clearance";
    "omit_heads_on"; "omit_numbers_on"; "bottom_center_numbers_on" ];
  let leaves name =
    let add seen v =
      let n = integer name v in
      if n <= 0 || Leaf_set.mem n seen then fail "invalid page number";
      Leaf_set.add n seen in
    List.fold_left add Leaf_set.empty (optional_array "labels" value name) in
  let size data =
    let result = size_of_json "label" data in
    if result.Model.inline <= 0 || result.Model.block <= 0 then fail "invalid label size";
    result
  in
  let title item =
    closed "running head" item [ "text"; "size" ];
    let text = string_field "running head" item "text" in
    if String.equal text "" then fail "empty running head";
    (text, size (required "running head" item "size"))
  in
  let read name parse = Option.map parse (object_field "labels" value name) in
  let odd_head = read "odd_head" title and even_head = read "even_head" title in
  let page_number = read "page_number" size in
  if Option.is_none odd_head && (Option.is_some even_head || Option.is_none page_number) then
    fail "missing running head";
  let edge item =
    match Json.string_value item with
    | Some "top-outer" -> Top_outer
    | Some "top-center" -> Top_center
    | Some "bottom-outer" -> Bottom_outer
    | Some "bottom-center" -> Bottom_center
    | Some "fore-edge" -> Fore_edge
    | _ -> fail "unknown label position" in
  let head_position = Option.value ~default:Top_outer (read "head_position" edge) in
  let number_position = Option.value ~default:Bottom_outer (read "number_position" edge) in
  let clearance = read "gap" (fun v ->
    let n = integer "gap" v in if n < 0 then fail "negative gap"; n) in
  let label_inset = read "inset" (fun v ->
    if v = Json.Bool true then true else if v = Json.Bool false then false else fail "invalid inset") in
  let narrow_pair = match read "pair_spacing" Json.string_value with
    | Some (Some "one-and-half") -> true
    | None | Some (Some "double") -> false
    | _ -> fail "invalid pair spacing" in
  let allow_adjacent = match read "number_clearance" Json.string_value with
    | Some (Some "overlap") -> true
    | None | Some (Some "adjacent") -> false
    | _ -> fail "invalid number clearance" in
  { odd_head; even_head; page_number; head_position; number_position; clearance; label_inset;
    narrow_pair; allow_adjacent; hidden_heads = leaves "omit_heads_on";
    hidden_numbers = leaves "omit_numbers_on"; centered_numbers = leaves "bottom_center_numbers_on" }

type parallel_area = Parallel_area of string * int * int * int * int * int * bool

let band_extent = function
  | None -> 0
  | Some (Parallel_area (_, _, measure, _, _, gap, _)) -> measure + gap

let parallel_area vertical em across item =
  closed "parallel_area" item
    ["edge"; "em"; "characters_per_line"; "line_gap"; "note_gap"; "clearance"; "adjustment"];
  let band_edge = string_field "parallel_area" item "edge" in
  (match vertical, band_edge with
   | true, ("head" | "foot") | false, ("right" | "fore-edge") -> ()
   | _ -> fail "parallel edge");
  let note_cell = integer_field "parallel_area" item "em" in
  let count = integer_field "parallel_area" item "characters_per_line" in
  let note_measure = grid_span note_cell count 0 in
  let gap key default =
    match object_field "parallel_area" item key with
    | None -> default
    | Some v -> non_negative key v in
  let within_note = gap "line_gap" ((note_cell + 1) / 2) in
  let between_notes = gap "note_gap" within_note in
  let body_gap = gap "clearance" (2 * em) in
  let by_spread =
    match Option.map Json.string_value (object_field "parallel_area" item "adjustment") with
    | None | Some (Some "page") -> false
    | Some (Some "spread") when vertical -> true
    | _ -> fail "parallel adjustment" in
  if note_cell >= em || across + note_measure + body_gap > 2147483647 then fail "parallel size";
  Parallel_area (band_edge, note_cell, note_measure, within_note, between_notes, body_gap, by_spread)

type page_grid = {
  band : parallel_area option;
  labels : page_copy option;
  measure : int;
  em : int;
  vertical : bool;
  columns : int;
  capacity : int;
  column_step : int;
  line_step : int;
  orphan_lines : int;
  widow_lines : int;
}

type heading_start = Auto | Column | Page | Recto | Verso

type column_span = { breadth : int; requested : int option }
type block_heading = { slots : int; move_even : bool; boundary : heading_start; across : column_span option }
type inline_title = { cut : bool; clearance : int option; spacing : (int * int) option; compact : bool }
type endnote = {
  anchor_id : string;
  anchor_byte : int64;
  cells : int option;
  indent : int;
  end_gap : int option;
}
type block_role = Heading of block_heading | Shared of inline_title | Endnote of endnote

let is_endnote = function Some (Endnote _) -> true | Some (Heading _ | Shared _) | None -> false
let is_heading = function Some (Heading _ | Shared _) -> true | Some (Endnote _) | None -> false

let spanning = function
  | Some (Heading group) -> group.across
  | Some (Shared _ | Endnote _) | None -> None

let fits_columns grid heading =
  match spanning heading with
  | None -> true
  | Some {breadth;requested} -> breadth + Option.value ~default:0 requested <= grid.columns

let span_width grid span = grid.measure + (span.breadth-1)*grid.column_step

let shared = function Some (Shared _) -> true | Some (Heading _ | Endnote _) | None -> false

let title_ranges title paragraph =
  let clusters = paragraph.Paragraph.text.Model.clusters in
  let count = Array.length clusters in
  let rows = if not title.cut || count <= 6 then 1 else if count <= 20 then 2 else 3 in
  let stride = (count + rows - 1) / rows in
  Array.init rows (fun i ->
    let first = i * stride in
    let last = min count (first + stride) - 1 in
    clusters.(first).Model.first, clusters.(last).Model.last, paragraph.Paragraph.line_extent)

let title_frame grid title paragraph slot =
  let rows = Array.length (title_ranges title paragraph) in
  let slots = if rows = 1 || (title.compact && rows = 2 && grid.capacity - slot = 2)
    then 2 else 3 in
  let em = paragraph.Paragraph.text.Model.size.Model.block in
  let inset,gap = Option.value ~default:((grid.em + 1) / 2,(em + 3) / 4) title.spacing in
  if title.cut then slots,inset,gap else 1,0,0

let advance grid (ordinal, slot) count =
  (ordinal + ((slot + count) / grid.capacity), (slot + count) mod grid.capacity)

let heading_start grid (ordinal, slot) boundary =
  let column = if slot = 0 then ordinal else ordinal + 1 in
  let page = (column + grid.columns - 1) / grid.columns in
  match boundary with
  | Auto -> (ordinal, slot)
  | Column -> (column, 0)
  | Page -> (page * grid.columns, 0)
  | Recto -> ((page + (page mod 2)) * grid.columns, 0)
  | Verso -> ((page + 1 - (page mod 2)) * grid.columns, 0)

let column_origin grid page column =
  let shift = match grid.band with
    | None -> 0
    | Some (Parallel_area (edge, _, _, _, _, _, _)) ->
      if String.equal edge "head" || (String.equal edge "fore-edge" && page mod 2 = 0)
      then band_extent grid.band else 0 in
  shift + column * grid.column_step

let position_row ?(inset = 0) grid ordinal at depth fields =
  let column = ordinal mod grid.columns and number = (ordinal / grid.columns) + 1 in
  let inline = column_origin grid number column + inset in
  let x, y =
    if grid.vertical then (((grid.capacity - 1) * grid.line_step) + grid.em - at - depth, inline)
    else (inline, at)
  in
  (ordinal, Json.Object
    (("page", Json.of_int number) :: ("column", Json.of_int column)
    :: ("x", Json.of_int x) :: ("y", Json.of_int y) :: fields))

let heading_first grid start group =
  let fits (ordinal, slot) =
    let remaining = grid.capacity - slot in
    group.slots < remaining ||
    (group.slots = remaining && not group.move_even && grid.vertical && grid.columns = 1
      && ordinal mod 2 = 1)
  in
  let initial = heading_start grid (advance grid start 0) group.boundary in
  let first =
    match group.boundary with
    | Auto when not (fits initial) -> (fst initial + 1, 0)
    | Auto | Column | Page | Recto | Verso -> initial
  in
  if fits first then Some first else None

let place_heading grid start title paragraph rows =
  let leading = grid.line_step - grid.em in
  let settings = match title with
    | Heading group ->
      let first = if Option.is_some group.across then Some start else heading_first grid start group in
      Option.map (fun position -> position,(group.slots,0,leading)) first
    | Endnote _ -> None
    | Shared shared_title -> Some (start,title_frame grid shared_title paragraph (snd start)) in
  match settings with
  | None -> None
  | Some (first,(slots,inset,gap)) ->
  if List.is_empty rows || List.exists (fun (n, _) -> n <= 0) rows then None
  else
    let reserved = slots * grid.line_step - leading + gap in
    let spare = List.fold_left (fun free (depth, _) -> free - depth - gap) reserved rows in
    if spare < 0 then None
    else
      let leading = (snd first * grid.line_step) + (spare / 2) in
      let place at (depth, fields) =
        (at + depth + gap, position_row ~inset grid (fst first) at depth fields)
      in
      let _, placed = List.fold_left_map place leading rows in
      Some placed

let balance_ending grid ((base, entered) as start) ((next, unused) as finish) rows =
  if grid.columns = 1 || start = finish then rows
  else
    let last = if unused = 0 then next - 1 else next in
    let first = max base (last - (last mod grid.columns)) in
    let prefix = if first = base then entered else 0 in
    let available = grid.columns - (first mod grid.columns) in
    let used = ((next - first) * grid.capacity) + unused in
    let height = max (prefix + 1) ((used + available - 1) / available) in
    let keep (name, _) = not (List.mem name [ "page"; "column"; "x"; "y" ]) in
    let prior = (first - base) * grid.capacity in
    let rec move acc i lines =
      if i < entered then List.rev_append acc lines
      else match lines with
        | (_, row) :: rest ->
          let fields = match Json.object_value row with
            | Some fields -> fields
            | None -> fail "expected closing line"
          in
          let ordinal,slot =
            if grid.vertical || i < prior then (base + i/grid.capacity, i mod grid.capacity)
            else (first + (i-prior)/height, (i-prior) mod height) in
          let position = position_row grid ordinal
            (slot * grid.line_step) grid.em (List.filter keep fields) in
          move (position :: acc) (i - 1) rest
        | [] -> fail "missing closing line"
    in
    move [] (prior + used - 1) rows

let grouped pairs =
  let take acc = function
    | key, value ->
      (match acc with
       | (last, values) :: rest when Int.equal key last -> (last, value :: values) :: rest
       | _ -> (key, [value]) :: acc)
  in
  List.fold_left take [] (List.rev pairs)

let document_spreads grid lines =
  let columns = grouped (List.mapi (fun index (ordinal, _) -> (ordinal, index)) lines) in
  let column (ordinal, indices) =
    let number = (ordinal / grid.columns) + 1 and index = ordinal mod grid.columns in
    let bounds = match indices with
      | [] -> fail "empty column"
      | first :: _ -> json_of_range (first, first + List.length indices)
    in
    (number, Json.Object [ ("index", Json.of_int index); ("lines", bounds) ])
  in
  let page (number, columns) =
    let side = if Bool.equal grid.vertical (number mod 2 = 1) then "left" else "right" in
    (number / 2, Json.Object
      [ ("number", Json.of_int number); ("side", Json.String side); ("columns", Json.Array columns) ])
  in
  let spread (index, pages) =
    Json.Object [ ("index", Json.of_int index); ("pages", Json.Array pages) ]
  in
  let rec include_blanks number acc = function
    | [] -> List.rev acc
    | ((next, _) :: _ as all) when number < next -> include_blanks (number + 1) ((number, []) :: acc) all
    | (next, occupied) :: rest -> include_blanks (next + 1) ((next, occupied) :: acc) rest
  in
  columns |> List.map column |> grouped |> include_blanks 1 [] |> List.map page |> grouped |> List.map spread

let measured_field reason check =
  try check ()
  with Invalid _ | Normalize.Invalid _ | Style.Invalid _ -> fail "%s" reason

let page_geometry body =
  let page = measured_field "invalid page" (fun () ->
    let page = required "document" body "page" in
    if Option.is_none (Json.object_value page) then fail "expected a page";
    closed "page" page
      [ "em"; "characters_per_line"; "lines_per_column"; "columns"; "line_gap"; "column_gap";
        "parallel_area"; "orphan_minimum_lines"; "widow_minimum_lines"; "labels" ];
    page) in
  let field minimum name =
    measured_field ("invalid page " ^ name) (fun () ->
      let value = integer_field "page" page name in
      if value < minimum then fail "invalid page field";
      value)
  in
  let em = field 1 "em" in
  let characters = field 1 "characters_per_line" in
  let capacity = field 1 "lines_per_column" in
  let columns = field 1 "columns" in
  let line_gap = field 0 "line_gap" in
  let column_gap = field 0 "column_gap" in
  let measure = grid_span em characters 0 in
  let across = grid_span measure columns column_gap in
  let block = grid_span em capacity line_gap in
  let limit name =
    measured_field ("invalid page " ^ name) (fun () ->
      match object_field "page" page name with
      | None -> 1
      | Some value ->
        let n = integer name value in
        if n < 1 || n > 65535 then fail "invalid line minimum";
        n) in
  let orphan_lines = limit "orphan_minimum_lines" in
  let widow_lines = limit "widow_minimum_lines" in
  let band = measured_field "invalid parallel note area" (fun () ->
      let vertical = String.equal (string_field "document" body "writing_mode") "vertical-rl" in
      Option.map (parallel_area vertical em across) (object_field "page" page "parallel_area")) in
  let inline = across + band_extent band in
  let labels = measured_field "invalid page labels" (fun () ->
      Option.map page_copy (object_field "page" page "labels")) in
  let width, height =
    match string_field "document" body "writing_mode" with
    | "horizontal-tb" -> (inline, block)
    | "vertical-rl" -> (block, inline)
    | other -> fail "invalid writing mode %s" other
  in
  let grid =
    Json.Object
      [ ("width", Json.of_int width); ("height", Json.of_int height);
        ("line_extent", Json.of_int measure) ]
  in
  let plan =
    {
      em;
      measure;
      vertical = String.equal (string_field "document" body "writing_mode") "vertical-rl";
      columns;
      capacity;
      column_step = measure + column_gap;
      line_step = em + line_gap;
      orphan_lines;
      widow_lines;
      band;
      labels;
    }
  in
  (measure, grid, Some plan)

let check_construct ~document source value =
  let open Construct in
  let item = construct_of_json ~document value in
  let first, last = item.range in
  if first >= last || not (Utf8.is_boundary source first && Utf8.is_boundary source last)
  then fail "invalid construct range";
  match item.kind with
  | Jidori { cells } | Furiwake { columns = cells; _ } ->
      if cells < 1 || cells > 65535 then fail "invalid cell count"
  | Ruby { runs; annotation; _ } ->
      let slice text (a, b) = a < b && Utf8.is_boundary text a && Utf8.is_boundary text b in
      List.iter (fun run ->
        let a, b = run.run_base in
        if a < first || b > last || not (slice source run.run_base && slice annotation.Model.source run.run_annotation)
        then fail "invalid ruby run range") runs
  | Tate_chu_yoko | Warichu | Formula | Emphasis_dots _ | Reference_mark _ | Script _ -> ()

let optional_fields ~document source body =
  let items name check =
    measured_field ("invalid " ^ name) (fun () ->
      List.iter check (optional_array "request" body name))
  in
  let setting name check =
    measured_field ("invalid " ^ name) (fun () ->
      Option.iter check (object_field "request" body name))
  in
  items "breaks" (fun entry ->
    let offset = (break_of_json entry).Paragraph.offset in
    if offset <= 0 || offset >= String.length source || not (Utf8.is_boundary source offset)
    then fail "expected an internal break");
  items "constructs" (check_construct ~document source);
  items "tab_stops" (fun entry ->
    if (tab_stop_of_json entry).Paragraph.position <= 0 then fail "invalid position");
  setting "first_line_indent" (fun value ->
    let indent = non_negative "indent" value in
    if indent >= integer_field "request" body "line_extent" then fail "invalid indent");
  setting "alignment" (fun value ->
    if not (Expected.choice [ "start"; "center"; "end"; "justify" ] value)
    then fail "invalid alignment");
  setting "widow_minimum_clusters" (fun value ->
    let count = integer "widow" value in
    if count < 1 || count > 65535 then fail "invalid minimum");
  Option.iter (fun value ->
    match Json.string_value value with
    | None -> fail "writing_mode must be a string"
    | Some mode -> measured_field "invalid writing_mode" (fun () ->
        ignore (writing_mode_of_string "request" mode))) (Json.member "writing_mode" body);
  setting "style" (fun value -> ignore (style_of_json value))

(** Inspect the measured fields in protocol order before normalization. *)
let measured_fields ~document body =
  let field = measured_field in
  field "unexpected request field" (fun () ->
      closed "request" body
        [ "source"; "size"; "frame"; "clusters"; "line_extent"; "breaks"; "constructs";
          "tab_stops"; "first_line_indent"; "alignment"; "widow_minimum_clusters";
          "writing_mode"; "style" ]);
  let source = field "request source must be a string" (fun () ->
      string_field "request" body "source") in
  let size = field "invalid request size" (fun () ->
      let size = required "request" body "size" in
      if Option.is_none (Json.object_value size) then fail "expected a size";
      closed "size" size [ "inline"; "block" ];
      size) in
  let positive value name reason =
    if not (Option.fold ~none:false ~some:Expected.positive (Json.member name value)) then
      fail "%s" reason
  in
  positive size "inline" "invalid size inline";
  positive size "block" "invalid size block";
  field "invalid request frame" (fun () ->
      ignore (frame_of_string "request" (string_field "request" body "frame")));
  field "invalid request clusters" (fun () ->
      let next expected item =
        let open Model in
        let cluster = cluster_of_json item in
        if cluster.first <> expected || cluster.last <= expected
           || not (Utf8.is_boundary source cluster.last)
           || Option.fold ~none:false ~some:(fun (s : Model.size) ->
                s.inline <= 0 || s.block <= 0) cluster.size_override
        then fail "invalid measured range";
        cluster.last
      in
      let last = List.fold_left next 0 (array_field "request" body "clusters") in
      if last <> String.length source then fail "incomplete coverage");
  positive body "line_extent" "invalid line_extent";
  optional_fields ~document source body

(** Check the envelope in field order before reading the paragraph or document. *)
let request_of_json ?(number = 1) (envelope : Json.t) : request =
  if Option.is_none (Json.object_value envelope) then fail "message must be an object";
  let version =
    match Json.member_string "protocol" envelope with
    | Some found when String.equal found protocol || String.equal found document_protocol -> found
    | _ -> fail "unsupported protocol"
  in
  if Json.member_string "spec" envelope <> Some spec then fail "unsupported specification";
  let id =
    match Json.member_string "id" envelope with
    | Some found when String.length found > 0 -> found
    | _ -> fail "id must be a non-empty string"
  in
  let body =
    match Json.member "request" envelope with
    | None -> fail "request is required"
    | Some found when Option.is_some (Json.object_value found) -> found
    | Some _ -> fail "request must be an object"
  in
  let names = Json.names envelope in
  List.iter
    (function
      | "protocol" | "spec" | "id" | "request" | "expected" | "rules" -> ()
      | _ -> fail "unexpected envelope field")
    names;
  if List.mem "expected" names <> List.mem "rules" names then
    fail "expected and rules must occur together";
  (match (Json.member "rules" envelope, Json.member "expected" envelope) with
  | Some labels, Some result ->
      if not (Expected.rules labels) then fail "invalid suite rules";
      let matches_grid grid rows =
        if Json.has "page" body then
          try
            let _, actual, page = page_geometry body in
            let fits layout row = Expected.raw row "column" < Int64.of_int layout.columns in
            Json.canonical grid = Json.canonical actual
            && Option.fold ~none:true ~some:(fun layout -> List.for_all (fits layout) rows) page
          with Invalid _ -> true
        else Json.is_null grid
      in
      if not (if String.equal version protocol then Expected.paragraph result
              else Expected.document matches_grid result) then
        fail "invalid expected response"
  | _ -> ());
  { id; body; number; version }


let document_field number reason read =
  try measured_field reason read with Invalid message -> fail "line %d: %s" number message

let anchor_offset anchor =
  match Json.integer_value (required "anchor" anchor "offset") with
  | Some value when Int64.compare value 0L >= 0 -> value
  | Some _ | None -> fail "invalid anchor offset"

let read_endnote value =
  closed "endnote" value ["kind";"id";"text";"anchor";"first_line_characters";"continuation_indent";"line_gap"];
  let anchor = required "endnote" value "anchor" in
  closed "anchor" anchor ["block_id";"offset"];
  let anchor_id = string_field "anchor" anchor "block_id" in
  if String.equal anchor_id "" then fail "empty endnote anchor";
  let anchor_byte = anchor_offset anchor in
  let field key = Option.map (non_negative key) (object_field "endnote" value key) in
  let cells = field "first_line_characters" in
  let indent = Option.value ~default:2 (field "continuation_indent") in
  if cells = Some 0 || (indent <> 1 && indent <> 2) then fail "invalid endnote length";
  Endnote {anchor_id;anchor_byte;cells;indent;end_gap=field "line_gap"}

let document_block number mode measure value =
  let kind = document_field number "invalid block" (fun () -> string_field "block" value "kind") in
  let reason = if String.equal kind "endnote" then "invalid endnote" else "invalid block" in
  let heading = document_field number reason (fun () ->
      match kind with
      | "endnote" -> Some (read_endnote value)
    | "paragraph" ->
      closed "paragraph" value [ "id"; "kind"; "text" ];
      None
    | "run-in-heading" | "cut-in-heading" as kind ->
      let cut = String.equal kind "cut-in-heading" in
      let common = ["id";"kind";"text";"gap"] in
      closed "heading" value (if cut then "spacing"::"compact_foot"::common else common);
      let clearance = Option.map (non_negative "gap") (object_field "heading" value "gap") in
      let spacing = Option.map (fun fields ->
        closed "spacing" fields ["indent";"line_gap"];
        non_negative "indent" (required "spacing" fields "indent"),
        non_negative "line_gap" (required "spacing" fields "line_gap"))
        (object_field "heading" value "spacing") in
      let compact = match object_field "heading" value "compact_foot" with
        | None -> false | Some flag -> if flag = Json.Bool true then true else if flag = Json.Bool false then false else fail "invalid compact_foot" in
      Some (Shared {cut;clearance;spacing;compact})
    | "heading" ->
      closed "heading" value [ "id"; "kind"; "text"; "line_span"; "column_span"; "first_column"; "even_page_end"; "break_before" ];
      let slots = integer_field "heading" value "line_span" in
      if slots <= 0 then fail "invalid line span";
      let move_even =
        if not (Json.has "even_page_end" value) then false
        else match string_field "heading" value "even_page_end" with
          | "keep" -> false
          | "move" -> true
          | _ -> fail "invalid heading option"
      in
      let boundary =
        if not (Json.has "break_before" value) then Auto
        else match string_field "heading" value "break_before" with
          | "auto" -> Auto
          | "column" -> Column
          | "page" -> Page
          | "recto" -> Recto
          | "verso" -> Verso
          | _ -> fail "invalid heading start"
      in
      let requested = Option.map (non_negative "first_column") (object_field "heading" value "first_column") in
      let across =
        if Option.is_none requested && not (Json.has "column_span" value) then None
        else
          let width = integer_field "heading" value "column_span" in
          if width < 2 then fail "invalid column span";
          Some {breadth=width;requested} in
      Some (Heading { slots; move_even; boundary; across })
    | _ -> fail "unknown block kind")
  in
  let id = document_field number "invalid block id" (fun () ->
    let key = string_field "block" value "id" in
    if String.equal key "" then fail "empty block identifier";
    key)
  in
  let fields = document_field number "invalid block text" (fun () ->
    let text = required "block" value "text" in
    if Json.has "line_extent" text || Json.has "writing_mode" text then
      fail "conflicting document settings";
    match Json.object_value text with
    | None -> fail "block text must be an object"
    | Some fields -> fields)
  in
  let request =
    Json.Object (("line_extent", Json.of_int measure) :: ("writing_mode", Json.String mode) :: fields)
  in
  (try measured_fields ~document:true request with Invalid reason -> fail "line %d: %s" number reason);
  let length = String.length (string_field "request" request "source") in
  if length = 0 && is_endnote heading then fail "line %d: invalid endnote" number;
  (id,(heading,length,request))

let build_block ~document request =
  match paragraph_of_json ~document request with
  | (paragraph, style) ->
      let range = (0, String.length paragraph.Paragraph.text.Model.source) in
      if Array.length paragraph.Paragraph.constructs > 4096 then Error ("compose.construct-limit", range)
      else if Array.length paragraph.Paragraph.tab_stops > 4096 then Error ("compose.tab-stop-limit", range)
      else Ok (paragraph, style)
  | exception Paragraph.Break_inside_construct offset -> Error (break_inside_construct, (offset, offset))

module Block_ids = Set.Make (String)

let compose_paragraph (paragraph, style) =
  match Pipeline.compose paragraph style with
  | layout -> Ok layout
  | exception Pipeline.Transition_limit ->
    Error ("compose.transition-limit", (0, String.length paragraph.Paragraph.text.Model.source))


type note_mark = { target : string; byte : int64; inset : int; source_end : int; parallel : bool }
type marked_line = { key : string; item : Layout.line; mark : note_mark; surplus : int }
module Source_offsets = Set.Make (Int64)
module By_id = Map.Make (String)

let read_note number mode measure area value =
  let parallel = Option.is_some area and side = String.equal mode "vertical-rl" in
  let kind = if parallel then "parallel" else if side then "sidenote" else "footnote" in
  let invalid = if parallel then "invalid parallel note" else if side then "invalid sidenote" else "invalid footnote" in
  let measure = match area with
    | Some (Parallel_area (_,_,width,_,_,_,_)) -> width
    | None -> measure in
  let block, target, byte, inset = document_field number invalid (fun () ->
    closed "note" value [ "kind"; "id"; "text"; "anchor" ];
    if not (String.equal (string_field "note" value "kind") kind) then fail "invalid note";
    let id = string_field "note" value "id" in
    let text = required "note" value "text" in
    let cell = integer_field "size" (required "note" text "size") "inline" in
    if cell <= 0 || Option.fold ~none:false ~some:(fun (Parallel_area (_,em,_,_,_,_,_)) -> em <> cell) area then
      fail "invalid note cell";
    let anchor = required "note" value "anchor" in
    closed "anchor" anchor [ "block_id"; "offset" ];
    let target = string_field "anchor" anchor "block_id" in
    if String.equal id "" || String.equal target "" then fail "empty identifier";
    let byte = anchor_offset anchor in
    let block = Json.Object [ ("kind", Json.String "paragraph"); ("id", Json.String id); ("text",text) ] in
    block, target, byte, measure mod cell)
  in
  let key, (_, source_end, input) = document_block number mode (max 1 (measure - inset)) block in
  if source_end = 0 then fail "line %d: %s" number invalid;
  key, { target; byte; inset; source_end; parallel }, input

type picture = {
  picture_id : string;
  paragraph_id : string;
  offset : int64;
  dimensions : Model.size;
  inside : int;
  outside : int;
  wrap : (string * int option * int) option;
}

let read_picture value =
  closed "illustration" value [ "id"; "anchor"; "size"; "weight"; "wrap" ];
  let picture_id = string_field "illustration" value "id" in
  if String.equal picture_id "" then fail "illustration id must be non-empty";
  let anchor = required "illustration" value "anchor" in
  closed "anchor" anchor [ "block_id"; "offset" ];
  let paragraph_id = string_field "anchor" anchor "block_id" in
  if String.equal paragraph_id "" then fail "empty identifier";
  let offset = anchor_offset anchor in
  let dimensions = size_of_json "illustration" (required "illustration" value "size") in
  let inside, outside = match object_field "illustration" value "weight" with
    | None -> 2, 1
    | Some pair -> range_of_json "weight" pair
  in
  if min dimensions.Model.inline dimensions.Model.block <= 0 || min inside outside <= 0
  then fail "nonpositive illustration size or weight";
  let wrap = Option.map (fun opts ->
    closed "wrap" opts ["side";"gap";"minimum_cells"];
    let side = string_field "wrap" opts "side" in
    if not (List.mem side ["inline-start";"inline-end"]) then fail "invalid illustration side";
    let spacing = Option.map (non_negative "gap") (object_field "wrap" opts "gap") in
    let least = Option.value ~default:9 (Option.map (integer "minimum_cells") (object_field "wrap" opts "minimum_cells")) in
    if least <= 0 then fail "minimum_cells must be positive";
    side,spacing,least) (object_field "illustration" value "wrap") in
  { picture_id; paragraph_id; offset; dimensions; inside; outside; wrap }

type dividable = {
  table_id : string;
  reference : string;
  mark_byte : int64;
  width : int;
  caption : int;
  header : int;
  data_rows : int list;
  space : int option;
  every : bool;
  both : bool;
}

type strip = int * int * (int * int) option * bool
type column_history = { loose : (int * int) list; fixed : (int * int) option; stops : (int * int * int) list }
type fold_plan = { left : int; limit : int; top : int; height : int; prior : int }

let clear_columns = { loose=[]; fixed=None; stops=[] }

let span_floor history column =
  List.fold_left (fun row (a,b,edge) -> if a <= column && column < b then max row edge else row) 0 history.stops

let after_reserved history column slot remaining =
  if slot = 0 || Option.is_some remaining || slot <> span_floor history column then column+1
  else
    let closer n edge = if edge > column then min n edge else n in
    List.fold_left (fun n (first,last,_) -> closer (closer n first) last) max_int history.stops

let below_heading history (column,slot,n,bands,limits,prior,keep,room,split) =
  column,max slot (span_floor history column),n,bands,limits,prior,keep,room,split

let turn_columns grid history booked group (span : column_span) (column,used) =
  let natural,row = heading_start grid (advance grid (column,used) 0) group.boundary in
  let local = natural mod grid.columns in
  let base = natural-local in
  let end_page = base+grid.columns in
  let earlier = if local > 0 && row*2 < grid.capacity then local-1 else local in
  let choices = match span.requested with
    | Some start -> [base+start]
    | None ->
      let initial = if group.boundary = Column then natural else base+min earlier (grid.columns-span.breadth) in
      [initial;initial+1;natural+1] in
  let try_start left =
    let limit = left+span.breadth in
    let floor,blocked = match history.fixed with
      | Some (ordinal,at) -> (if ordinal = left then at else 0),ordinal > left
      | None -> 0,false in
    let occupied = match booked with
      | Some (col,used) when left <= col && col < limit -> max floor used
      | _ -> floor in
    let top = List.fold_left (fun n (a,b,stop) -> if a < limit && left < b then max n stop else n) occupied history.stops in
    let prior = List.fold_left (fun n (col,size) -> if col >= left then n+size else n) 0 history.loose in
    let height = (prior+span.breadth-1)/span.breadth in
    if blocked || top+height+group.slots >= grid.capacity ||
       (group.boundary <> Auto && (top+height > 0 || left < natural)) then None
    else Some {left;limit;top;height;prior} in
  let candidates = List.filter (fun start -> start+span.breadth <= end_page) choices in
  let stride = if group.boundary = Recto || group.boundary = Verso then 2*grid.columns else grid.columns in
  let retry = base+stride+Option.value ~default:0 span.requested in
  List.find_map try_start (candidates @ [retry;retry+stride])

let remember_columns grid upcoming history plan clear (absolute,row) (col,slot,_,bands,_,_,_,_,_) =
  let first = col - col mod grid.columns in
  let stops = List.filter (fun (_,limit,_) -> limit > first) history.stops in
  let fixed = Some (col,List.fold_left (fun used (_,b,_,_) -> max used b) slot bands) in
  match plan with
  | Some turn -> {loose=[];fixed;stops=(turn.left,turn.limit,slot)::stops}
  | None when Option.is_none upcoming -> {clear_columns with stops}
  | None when clear && absolute = col && slot = row+1 ->
    let previous = match history.fixed with Some (k,_) when k < first -> None | other -> other in
    let loose = match upcoming with
      | None -> []
      | Some span ->
        let last = grid.columns-span.breadth in
        let local = col-first in
        let start = if slot*2 < grid.capacity then max 0 (local-1) else local in
        let low = first+Option.value ~default:(min start last) span.requested in
        let key = min col (first+Option.value ~default:last span.requested) in
        if col < low then [] else
          match List.take_while (fun (k,_) -> k >= low) history.loose with
          | (k,n)::rest when k = key -> (k,n+1)::rest
          | prior -> (key,1)::prior in
    {loose;fixed=previous;stops}
  | None -> {loose=[];fixed;stops}

type page_state = (int * int * int * strip list * int list * int * bool * int option * bool)
                  * (int * int * int) list * (int * int) option * column_history * (int * int) option
type page_cut = {
  slice_start : int;
  slice_end : int;
  absolute : int;
  row : int;
  shift : int;
  available : int;
  images : (picture * int) list;
  notes : (int * marked_line) list;
  tables : (int * Json.t) list;
}

type page_score = int * int * (int * int)
type page_path = page_score * (int * page_cut) list

module Agenda = Set.Make(struct
  type t = page_score * (int * int) * page_state
  let compare = Stdlib.compare
end)

module States = Map.Make(struct
  type t = (int * int) * page_state
  let compare = Stdlib.compare
end)

let reserve_strip grid active slice_start slice_end pictures slot =
  let step = grid.line_step and width = grid.measure and cell = grid.em in
  let first = List.fold_left (fun edge (_,b,_,_) -> max b edge) slot active in
  let reserve (edge,bands,added) pic =
    if pic.offset < Int64.of_int slice_start || pic.offset >= Int64.of_int slice_end then edge,bands,added
    else
      let stop = edge + ((pic.dimensions.Model.block + step - cell + step - 1) / step) in
      let limits = Option.bind pic.wrap (fun (side,spacing,least) ->
        let room = width - pic.dimensions.Model.inline - Option.value ~default:cell spacing in
        let measure = (room / cell) * cell in
        if measure < least * cell || measure * 4 <= width then None
        else if String.equal side "inline-start" then Some (width - measure,width)
        else Some (0,measure)) in
      stop, (edge,stop,limits,false)::bands, (pic,edge)::added in
  let bottom,bands,images = List.fold_left reserve (first,[],[]) pictures in
  bottom, active @ List.rev bands, List.rev images

let line_strip grid pictures (column,slot,total,active,limits,_,keep,room,_) slice_start slice_end depth =
  let step = grid.line_step in
  let bottom,bands,images = reserve_strip grid active slice_start slice_end pictures slot in
  let rec seek row =
    let stop = row + ((depth + step - grid.em + step - 1) / step) in
    let rec fit left right = function
      | [] ->
        let pending = List.filter (fun (_,b,_,_) -> stop < b) bands in
        let cut = {slice_start;slice_end;absolute = column;row;shift = left;
                   available = right-left;images;notes=[];tables=[]} in
        let held = List.exists (fun (_,_,_,locked) -> locked) pending in
        Some ((column,stop,total+1,pending,List.filter (fun n -> n > total+1) limits,0,held,room,false),cut)
      | (a,b,limits,_)::rest ->
        if b <= row || stop <= a then fit left right rest
        else match limits with
        | Some (lo,hi) when max left lo < min right hi -> fit (max left lo) (min right hi) rest
        | Some _ | None -> seek b
    in
    if stop > grid.capacity || (keep && active <> [] && row <> slot) then None else fit 0 grid.measure bands
  in
  if bottom > grid.capacity then None else seek slot

let column_depth grid = (grid.capacity - 1) * grid.line_step + grid.em

let vacancy grid used room =
  let free = Option.value ~default:(column_depth grid) room in
  if used = 0 then free else
    free - used * grid.line_step + (if Option.is_some room then 0 else grid.line_step - grid.em)

let note_depth first one =
  let depth = one.Layout.block_extent in depth + (depth+1)/2 + (if first then 2 else 0)

let reserved_depth paragraph line =
  Pipeline.body_depth paragraph line

let endnote_gap grid note =
  Option.value ~default:((grid.line_step - grid.em + 1) / 2) note.end_gap

let endnote_slots grid depth =
  (depth + grid.line_step - grid.em + grid.line_step - 1) / grid.line_step

let endnote_strip grid paragraph note (column,slot,total,bands,limits,prior,_,room,_) slice_start slice_end depth =
  let cell = paragraph.Paragraph.text.Model.size.Model.inline in
  let target = max 0 (grid.measure - 2*grid.em) in
  let lower = target / cell and rest = target mod cell in
  let nearest = if rest > cell - rest && (lower+1)*cell <= grid.measure then lower+1 else max 1 lower in
  let first = Option.value ~default:nearest note.cells * cell in
  let available = if total = 0 then first else first - note.indent*cell in
  let row = if prior = 0 then List.fold_left (fun n (_,edge,_,_) -> max n edge) slot bands
            else slot - endnote_slots grid prior in
  let taken = prior + depth + (if prior = 0 then 0 else endnote_gap grid note) in
  let stop = row + endnote_slots grid taken in
  if first > grid.measure || available <= 0 || row < 0 || stop > grid.capacity || vacancy grid stop room < 0 then None
  else
    let pending = List.filter (fun n -> n > total+1) limits in
    let shift = grid.measure - available in
    let state = column,stop,total+1,[],pending,taken,false,room,false in
    let cut = {slice_start;slice_end;absolute=column;row;shift;available;images=[];notes=[];tables=[]} in
    Some (state,cut)

let shared_strip grid paragraph style (title : inline_title) (column,slot,total,bands,limits,_,_,room,_) slice_start slice_end is_last =
  let ranges = title_ranges title paragraph in
  if not (Array.exists (fun (a,b,_) -> a = slice_start && b = slice_end) ranges) then None else
  let row = List.fold_left (fun used (_,b,_,_) -> max b used) slot bands in
  let slots,inset,gap = title_frame grid title paragraph row in
  let stop = row + slots in
  if stop > grid.capacity || vacancy grid stop room < 0 then None else
  let lines = (Pipeline.render_measures {paragraph with Paragraph.on_grid = true} style ranges).Layout.lines in
  let required = List.fold_left (fun size one ->
    max size (one.Layout.inline_origin + one.Layout.inline_extent)) 0 lines
    + inset + Option.value ~default:grid.em title.clearance in
  let occupied = if title.cut then (required+grid.em-1)/grid.em*grid.em else required in
  let depth = List.fold_left (fun sum one -> sum + gap + reserved_depth paragraph one) (-gap) lines in
  if occupied >= grid.measure || depth > (slots-1)*grid.line_step+grid.em then None else
  let active = if is_last then [row,stop,Some (occupied,grid.measure),true] else [] in
  let pending = List.filter (fun n -> n > total+1) limits in
  let state = column,row,total+1,active,pending,(if is_last then 0 else depth),is_last,room,false in
  let cut = {slice_start;slice_end;absolute=column;row;shift=0;available=grid.measure;images=[];notes=[];tables=[]} in
  Some (state,cut)

let fold_prefix source plan steps =
  let rec relocate prior = function
    | (key,cut)::rest when key = source -> (key,cut)::relocate prior rest
    | (key,cut)::rest when prior > 0 ->
      let i = prior-1 in
      let moved = {cut with absolute=plan.left + i/plan.height;row=plan.top + i mod plan.height} in
      (key,moved)::relocate i rest
    | rest -> rest in
  relocate plan.prior steps

let span_strip grid group span turn (col,slot,total,_,limits,prior,_,room,_) slice_start slice_end depth is_last =
  let row = turn.top+turn.height and absolute = turn.left in
  let taken = prior + depth + grid.line_step - grid.em in
  if depth <= 0 || taken > group.slots * grid.line_step ||
     (absolute = col && Option.is_some room && vacancy grid (row+group.slots) room <= 0) then None
  else
    let moved = is_last && absolute > col in
    let due = if moved && total > 0 then (total+grid.widow_lines)::limits else limits in
    let pending = List.filter (fun n -> n > total+1) due in
    let dest,used = if is_last then absolute,row+group.slots else col,slot in
    let state = dest,used,total+1,[],pending,(if is_last then 0 else taken),is_last,(if moved then None else room),false in
    let cut = {slice_start;slice_end;absolute;row;shift=0;available=span_width grid span;images=[];notes=[];tables=[]} in
    Some (state,cut)

let title_strip grid columns group (column,slot,total,bands,limits,prior,_,room,_) slice_start slice_end depth is_last =
  let used = List.fold_left (fun edge (_,b,_,_) -> max b edge) slot bands in
  match heading_first grid (column,used) group with
  | None -> None
  | Some initial ->
    let rec available (col,start) =
      let edge = span_floor columns col in
      if edge <= start then col,start
      else if group.boundary = Auto && edge+group.slots < grid.capacity then col,edge
      else available (after_reserved columns col edge None,0) in
    let absolute,row = available initial in
    let taken = prior + depth + grid.line_step - grid.em in
    let retained = if absolute = column then room else None in
    if depth <= 0 || taken > group.slots * grid.line_step ||
       (Option.is_some retained && vacancy grid (row+group.slots) retained <= 0) then None
    else
      let after = if is_last then row + group.slots else row in
      let pending = List.filter (fun n -> n > total+1) limits in
      let state = absolute, after, total+1, [], pending, (if is_last then 0 else taken),
                  is_last && after < grid.capacity,retained,false in
      let cut = {slice_start;slice_end;absolute;row;shift=0;available=grid.measure;images=[];notes=[];tables=[]} in
      Some (state,cut)

let page_rank a b (((overrun,rest,slack),cuts) : page_path) =
  ((if a then 0 else overrun), (if b then 0 else rest), slack,
   List.rev_map (fun (source,step) -> source, step.slice_end, -step.absolute) cuts,
   List.concat_map (fun (_,step) ->
     List.filter_map (fun (col,row) -> if Json.has "illustration" row then Some col else None) step.tables) (List.rev cuts))

let page_winners candidate kept =
  let best a b =
    List.fold_left (fun current path ->
      if page_rank a b path < page_rank a b current then path else current) candidate kept in
  List.sort_uniq (fun x y -> compare (page_rank false false x) (page_rank false false y))
    [best false false; best true false; best false true; best true true]

let add_space (high,low) amount =
  let base = 1 lsl 31 in
  let sum = low + (amount mod base) in
  high + (amount / base) + (sum / base), sum mod base

let add_columns (high,low) slack count =
  let base = 1 lsl 31 and amount = slack * slack in
  add_space (high + (amount / base) * count,low) ((amount mod base) * count)

let release_notes grid columns marks cost (state,cut) =
  let base,slot,total,bands,limits,_,keep,room,_ = state in
  let occupied = List.fold_left (fun edge (_,b,_,_) -> max b edge) slot bands in
  let rec reserve ((ordinal,used,left,score,placed) as prior) (at,row) =
    if at < cut.slice_start || at >= cut.slice_end then prior
    else
      let available = Option.value ~default:(column_depth grid) left in
      let after = available - note_depth (Option.is_none left) row.item in
      if vacancy grid used (Some after) >= 0 then
        ordinal, used, Some after, score, (ordinal,row)::placed
      else
        let slack = vacancy grid used left in
        let dest = after_reserved columns ordinal used left in
        reserve (dest,span_floor columns dest,None,add_columns score slack (dest-ordinal),placed) (at,row) in
  if vacancy grid occupied room < 0 then None
  else
    let dest,top,remaining,space,placed =
      List.fold_left reserve (base,occupied,room,cost,[]) marks in
    let next,active = if dest = base then slot,bands else top,[] in
    Some ((dest,next,total,active,limits,0,keep,remaining,dest <> base),{cut with notes=List.rev placed},space)

module Closed_columns = Map.Make (Int)

let release_tables grid columns tables blocked ((state,cut,cost) as original) =
  let column,slot,total,bands,limits,_,_,room,_ = state in
  let used = List.fold_left (fun edge (_,b,_,_) -> max b edge) slot bands in
  let step = grid.line_step and gap = grid.line_step - grid.em in
  let move (ordinal,at,free,charge,parts,closed) =
    let slack = max 0 (vacancy grid at free) in
    let dest = after_reserved columns ordinal at free in
    let occupied = if grid.vertical then Closed_columns.add ordinal at closed else closed in
    dest,span_floor columns dest,None,add_columns charge slack (dest-ordinal),parts,occupied in
  let address n = Json.Array [Json.of_int ((n / grid.columns) + 1); Json.of_int (n mod grid.columns)] in
  let rec link acc following = function
    | [] -> acc
    | (ordinal,build)::rest ->
      let previous = match rest with [] -> Json.Null | (before,_)::_ -> address before in
      link (build previous following :: acc) (address ordinal) rest in
  let rec consume free index = function
    | height :: more when height <= free -> consume (free-height) (index+1) more
    | remaining -> index,free,remaining
  in
  let rec fragment item ((ordinal,at_slot,free,charge,parts,closed) as current) index rows =
    let first = index = 0 and page = (ordinal / grid.columns) + 1 in
    let head = first || item.every || not grid.vertical || page mod 2 = 0 in
    let at = if at_slot = 0 then 0 else at_slot * step - gap + Option.value ~default:gap item.space in
    let caption = if first then item.caption else 0 in
    let header = if head then item.header else 0 in
    let edge = match free with None -> column_depth grid | Some remaining -> remaining-gap in
    let finish,rest,later = consume (edge-at-caption-header) index rows in
    if at_slot >= grid.capacity || finish = index then
      if at_slot = 0 && Option.is_none free then None else fragment item (move current) index rows
    else
      let last = List.is_empty later and height = edge - rest - at in
      let prior previous = if first then Json.Null else previous in
      let next following = if last then Json.Null else following in
      let anchor = Json.Object [("block_id",Json.String item.reference);("offset",Json.Int item.mark_byte)] in
      let size = Json.Object [("inline",Json.of_int item.width);("block",Json.of_int height)] in
      let data previous following = Json.Object [("anchor",anchor);("size",size);("rows",json_of_range (index,finish));
        ("header",Json.Bool (header > 0));("caption",Json.Bool (caption > 0));
        ("leading_rule",Json.Bool true);("trailing_rule",Json.Bool (last || item.both));
        ("previous",prior previous);("next",next following)] in
      let row previous following = position_row grid ordinal at height
          [("block_id",Json.String item.table_id);("table",data previous following)] in
      let placed = ordinal,(at+height+gap+step-1)/step,free,charge,(ordinal,row)::parts,closed in
      if last then Some placed else fragment item (move placed) finish later in
  let insert current (rank,item) =
    let offset = Int64.to_int item.mark_byte in
    if offset < cut.slice_start || offset >= cut.slice_end then current
    else Option.bind current (fun here ->
      match fragment item here 0 item.data_rows with
      | None -> blocked rank item.table_id; None
      | Some _ as placed -> placed) in
  match List.fold_left insert (Some (column,used,room,cost,[],Closed_columns.empty)) tables with
  | None -> None
  | Some (_,_,_,_,[],_) -> Some (original,Closed_columns.empty)
  | Some (dest,after,left,fee,parts,closed) ->
    let final = dest,after,total,[],limits,0,false,left,dest <> cut.absolute in
    Some ((final,{cut with tables=cut.tables @ link [] Json.Null parts},fee),closed)

let enter_booking grid ((base,_,reserved,price,entries,shift) as flow) =
  match reserved with
  | None -> flow
  | Some (col,next) ->
    let _,slot,total,bands,limits,_,_,room,_ = base in
    let used = List.fold_left (fun edge (_,b,_,_) -> max edge b) slot bands in
    let slack = max 0 (vacancy grid used room) in
    (col,next,total,[],limits,0,false,None,true),[],None,
      add_space price (slack*slack),entries,shift

let place_plate grid columns source final flow pic =
  let ((column,slot,total,bands,limits,prior,keep,room,split) as state),
      trail,_,price,parts,shift = enter_booking grid flow in
  let step = grid.line_step and gap = grid.line_step-grid.em in
  let height = pic.dimensions.Model.block in
  let slots = (height+gap+step-1)/step in
  let used = List.fold_left (fun edge (_,b,_,_) -> max b edge) slot bands in
  let bottom = match room with Some free -> max 0 (free-gap) | None -> column_depth grid in
  let free = max 0 (bottom - used*step) in
  let draw ordinal at placement =
    let inset = (grid.measure-pic.dimensions.Model.inline)/2 in
    let mark = Json.Object [("block_id",Json.String pic.paragraph_id);("offset",Json.Int pic.offset)] in
    let meta = Json.Object [("anchor",mark);("size",json_of_size pic.dimensions);("placement",Json.String placement)] in
    position_row ~inset grid ordinal at height
      [("block_id",Json.String pic.picture_id);("illustration",meta)] :: parts in
  if height <= free then
    let top = used*step + (min (slots*step-gap) free-height)/2 in
    let after = used+slots in
    (column,after,total,[],limits,prior,keep && after < grid.capacity,room,split),[],None,
      price,draw column top "after-reference",shift
  else
    let floor = span_floor columns (column+1) in
    match List.find_opt (fun (at,_,_) -> height <= bottom-at*step) trail with
    | Some (at,i,before) when free*pic.outside >= (height-free)*pic.inside && floor+used-at <= grid.capacity ->
      let running = i = source && not final in
      let short = List.length (List.filter (fun (n,j,_) -> j = i && n >= at) trail) < grid.widow_lines in
      let until = before + grid.widow_lines in
      let pending = if before <> 0 && running && until > total then until::limits else limits in
      let orphan = if before <> 0 && before < grid.orphan_lines then 1_000_000_000 else 0 in
      let widow = if before <> 0 && not running && short then 1_000_000_000 else 0 in
      (column+1,floor+used-at,total,[],pending,prior,keep,None,split),[],None,
        add_space price (orphan + widow),draw column (bottom-height) "column-foot",Some (at,floor)
    | _ ->
    let rec defer target =
      let first = span_floor columns target in
      if first > 0 && first+slots > grid.capacity
      then defer (after_reserved columns target first None)
      else state,[],Some (target,first+slots),price,draw target (first*step) "next-column",shift in
    defer (column+1)

let move_suffix ordinal shift rows =
  match shift with
  | None -> rows
  | Some (at,floor) ->
    List.map (fun (i,cut) ->
      if cut.absolute = ordinal && cut.row >= at then
        i,{cut with absolute=ordinal+1;row=floor+cut.row-at}
      else i,cut) rows

(** Index the unplaced suffix by its first mark and destination. *)
let collect_sides closed grid rows queued source forced last (state,cut,price) =
  if not grid.vertical || Array.length rows = 0 then state,cut,price,None,[] else
  let base,slot,total,bands,limits,prior,keep,room,split = state in
  let height = List.fold_left (fun edge (_,b,_,_) -> max b edge) slot bands in
  let target column =
    let page = column / grid.columns in
    (page + page mod 2 + 1) * grid.columns - 1 in
  let rec boundary low high byte =
    if low = high then low else
    let mid = low + (high-low)/2 in
    let i,a,_ = rows.(mid) in
    if i < source || i = source && a < byte then boundary (mid+1) high byte
    else boundary low mid byte in
  let stop = boundary 0 (Array.length rows) cut.slice_end in
  let dest,first = match queued with
    | Some item -> item
    | None -> target base,boundary 0 stop cut.slice_start in
  let rec fill ordinal used left placed index =
    if index >= stop then left,placed,index else
    let _,_,row = rows.(index) in
    let available = Option.value ~default:(column_depth grid) left in
    let after = Some (available - note_depth (Option.is_none left) row.item) in
    if vacancy grid used after < 0 then left,placed,index
    else fill ordinal used after ((ordinal,row)::placed) (index+1) in
  let rec vacant ordinal placed index =
    if index >= stop || ordinal >= base then ordinal,placed,index else
    let used = Option.value ~default:0 (Closed_columns.find_opt ordinal closed) in
    let _,items,more = fill ordinal used None placed index in
    vacant (target (ordinal+1)) items more in
  let dest,placed,first = vacant dest [] first in
  let left,items,next =
    if dest <= base || forced then fill base height room placed first
    else room,placed,first in
  let updated = base,slot,total,bands,limits,prior,keep,left,split in
  let free = vacancy grid height left in
  let shifts = if forced && Option.is_some left then [base,free] else [] in
  let result at entries cost pending offsets =
    at,{cut with notes=List.rev entries},cost,pending,offsets in
  let rec carry ordinal acc index cost offsets =
    let edge,placed,after = fill ordinal 0 None acc index in
    let spare = vacancy grid 0 edge in
    let charge = if forced then add_space cost (spare*spare) else cost in
    let moves = if forced then (ordinal,spare)::offsets else offsets in
    if after = stop then
      let final = if forced then (ordinal,grid.capacity,total,[],limits,prior,keep,None,split)
                  else updated in
      result final placed charge None moves
    else carry (if forced then ordinal+1 else target (ordinal+1)) placed after charge moves in
  if next = stop then result updated items price None shifts
  else if forced then carry ((base/grid.columns+1)*grid.columns) items next (add_space price (free*free)) shifts
  else let column = if dest > base then dest else target (base+1) in
    if last then carry column items next price []
    else result updated items price (Some (column,next)) []

let side_offsets shifts steps =
  match shifts with
  | [] -> steps
  | _ ->
    let shift (ordinal,row) = match List.assoc_opt ordinal shifts with
      | None -> ordinal,row
      | Some surplus -> ordinal,{row with surplus} in
    List.map (fun (i,cut) -> i,{cut with notes=List.map shift cut.notes}) steps

let page_search grid inputs registrations tables =
  let records = List.fold_left (fun acc item -> By_id.update item.reference
    (fun old -> Some (item :: Option.value ~default:[] old)) acc) By_id.empty (List.rev tables)
    |> By_id.map (fun group ->
         List.stable_sort (fun a b -> Int64.compare a.mark_byte b.mark_byte) group
         |> List.mapi (fun index table -> index,table)) in
  let sources = Array.map (fun (_,_,paragraph,_,_) -> Pipeline.prepare_candidates paragraph) inputs in
  let count = Array.length sources in
  let side_rows = Array.mapi (fun source (key,_,_,_,_) ->
    let marks = Option.value ~default:[] (By_id.find_opt key registrations) in
    List.map (fun (byte,line) -> source,byte,line) marks) inputs
    |> Array.to_list |> List.concat |> Array.of_list in
  let last_body = Array.mapi (fun i (_,_,paragraph,_,_) ->
    if String.length paragraph.Paragraph.text.Model.source > 0 then Some i else None) inputs
    |> Array.fold_left max None in
  let forced source =
    source+1 < count &&
    (let _,role,_,_,_ = inputs.(source+1) in
     match role with
     | Some (Heading group) -> group.boundary <> Auto && group.boundary <> Column
     | None | Some (Shared _ | Endnote _) -> false) in
  let upcoming = Array.make count None in
  for i = count-1 downto 0 do
    let _,title,_,_,_ = inputs.(i) in
    upcoming.(i) <- match spanning title with
      | None when i+1 < count -> upcoming.(i+1)
      | current -> current
  done;
  let has_spans = count > 0 && Option.is_some upcoming.(0) in
  let last_plate = Array.mapi (fun index (_,_,_,_,pics) ->
    List.fold_left (fun start pic ->
        if Option.is_some pic.wrap then start else max start (Some (index,Int64.to_int pic.offset))) None pics)
      inputs |> Array.fold_left max None in
  let search retry =
    let initial = ((0,0,0,[],[],0,false,None,false),[],None,clear_columns,None) and zero = (0,0,(0,0)) in
    let agenda = ref (Agenda.singleton (zero,(0,0),initial)) in
    let failure = ref None in
    let blocked source index rank key =
      failure := max !failure (Some (source,index,rank,key)) in
    let cache = ref (States.singleton ((0,0),initial) [(zero,[])]) in
    let retain finish state ((price,_) as path) =
      let kept = Option.value ~default:[] (States.find_opt (finish,state) !cache) in
      let best = page_winners path kept in
      cache := States.add (finish,state) best !cache;
      if List.exists (fun (value,_) -> value = price) best then
        agenda := Agenda.add (price,finish,state) !agenda
    in
    let rec visit () =
      match Agenda.min_elt_opt !agenda with
      | None ->
        let ((source,start),_),_ = States.max_binding !cache in
        let table = match !failure with
          | Some (i,j,_,key) when source = i && start = j -> Some key
          | _ -> None in
        Error (source,table)
      | Some ((price,((source,index) as at),here) as key) ->
        agenda := Agenda.remove key !agenda;
        if source = count then
          States.fold (fun (i,_) paths acc -> if i = at then paths @ acc else acc) !cache []
          |> List.sort (fun x y -> compare (page_rank false false x) (page_rank false false y))
          |> List.find_map (fun (_,steps) ->
              let parts = Array.make count [] in
              List.iter (fun (i,cut) -> parts.(i) <- cut :: parts.(i)) steps;
              Some parts) |> Option.to_result ~none:(source,None)
        else begin
          let paths = States.find (at,here) !cache in
          let label,heading,paragraph,style,pictures = inputs.(source) in
          let marks = Option.value ~default:[] (By_id.find_opt label registrations) in
          let tabular = Option.value ~default:[] (By_id.find_opt label records) in
          let candidates = sources.(source) in
          let last = Array.length candidates - 1 in
          let offset i = candidates.(i).Pipeline.candidate_offset in
          let widow = if retry.(source) then paragraph.Paragraph.widow else Paragraph.No_widow in
          let extend (((over,rest,space),steps) as path) =
            let (column,slot,total,bands,limits,prior,keep,room,split),trail,booked,columns,queued = here in
            let paired = source+1 < count &&
            (let _,role,body,_,_ = inputs.(source+1) in
             Option.is_none role && String.length body.Paragraph.text.Model.source > 0) in
          if shared heading && not paired then () else
          if index = last || String.length paragraph.Paragraph.text.Model.source = 0 then
              retain (source+1,0) ((column,slot,0,bands,[],0,keep,room,false),trail,booked,columns,queued) path
            else
            let used = List.fold_left (fun edge (_,b,_,_) -> max b edge) slot bands in
            let slack = max 0 (vacancy grid used room) in
            let carried = split || (slot = 0 && Option.is_some room) in
            let pending = if total = 0 then limits else (total+grid.widow_lines)::limits in
            let turning = Option.is_some (spanning heading) in
            let action = match heading with
              | Some (Heading group) -> Option.bind group.across (fun span -> turn_columns grid columns booked group span (column,used))
              | None | Some (Shared _ | Endnote _) -> None in
            let rec offer i =
              let start = candidates.(index) and finish = candidates.(i) in
              let is_last = i = last and line_index = total in
              if finish.Pipeline.candidate_mandatory || Pipeline.break_is_legal paragraph style (offset i)
              then begin
                let depth = Pipeline.page_depth paragraph style ~start:(offset index) ~finish:(offset i) ~line_index ~is_last in
                let penalty = 1_000_000_000 in
                let reserved_column,reserved_slot = Option.value ~default:(column,0) booked in
                let adjacent = reserved_column = column+1 in
                let attempt proposed =
                  let at = below_heading columns proposed in
                  let opened = match heading with
                    | Some (Endnote note) -> endnote_strip grid paragraph note at (offset index) (offset i) depth
                        |> Option.map (fun (state,cut) -> state,cut,space)
                    | Some (Shared title) -> shared_strip grid paragraph style title at (offset index) (offset i) is_last
                        |> Option.map (fun (state,cut) -> state,cut,space)
                    | Some (Heading group) ->
                        (match group.across with
                         | None -> title_strip grid columns group at (offset index) (offset i) depth is_last
                         | Some span -> Option.bind action (fun turn ->
                           span_strip grid group span turn proposed (offset index) (offset i) depth is_last))
                        |> Option.map (fun (state,cut) -> state,cut,space)
                    | None ->
                      let wrapped = List.filter (fun p -> Option.is_some p.wrap) pictures in
                      let line = line_strip grid wrapped at (offset index) (offset i) depth in
                      Option.bind line (release_notes grid columns (if grid.vertical then [] else marks) space) in
                  let found = Option.bind opened (fun (((dest,_,_,held,_,_,_,_,_) as base),cut,price) ->
                    let same = cut.absolute = column in
                    let waiting = match action with
                      | Some span when not is_last || span.limit <= reserved_column -> booked
                      | None when cut.absolute < reserved_column -> booked
                      | _ -> None in
                    if not turning && ((Option.is_some waiting && dest <> cut.absolute) ||
                       (cut.absolute = reserved_column && cut.row < reserved_slot)) then None
                    else
                    let bare = Option.is_none heading && not keep && (not same || bands = []) &&
                               held = [] && cut.images = [] && cut.notes = [] in
                    let past = if bare && Some (source,cut.slice_start) <= last_plate then
                        (cut.row,source,total)::(if same then trail else []) else [] in
                    let first = if Option.is_some heading then 0 else cut.slice_start in
                    let relative = List.filter (fun p ->
                      let byte = Int64.to_int p.offset in
                      Option.is_none p.wrap && (Option.is_none heading || is_last) &&
                        first <= byte && byte < cut.slice_end) pictures in
                    let tab = List.exists (fun (_,item) ->
                      let byte = Int64.to_int item.mark_byte in
                      cut.slice_start <= byte && byte < cut.slice_end) tabular in
                    let drawn = List.fold_left (place_plate grid columns source is_last)
                      (base,past,waiting,price,[],None) relative in
                    let step,history,reserved,cost,entries,shift = if tab then enter_booking grid drawn else drawn in
                    let stamped = {cut with tables=List.rev entries} in
                    release_tables grid columns tabular (blocked source index) (step,stamped,cost)
                    |> Option.map (fun ((after,row,charge),closed) ->
                         let _,_,_,active,_,_,_,remaining,_ = after in
                         let clear = Option.is_none heading && (not same || bands = []) && active = [] &&
                           cut.notes = [] && cut.images = [] && relative = [] && not tab &&
                           Option.is_none remaining && Option.is_none reserved in
                         let next_columns =
                           if not has_spans || is_heading heading && not is_last then columns
                           else remember_columns grid upcoming.(source) columns action clear (cut.absolute,cut.row) after in
                         let next,output,fee,waiting,shifts = collect_sides closed grid side_rows queued source
                           (is_last && forced source) (is_last && Some source = last_body) (after,row,charge) in
                         let before,_,_,_,_,_,_,_,_ = after in
                         let actual,_,_,_,_,_,_,_,_ = next in
                         ((next,(if tab || before <> actual then [] else history),reserved,next_columns,waiting),output,fee,shift,shifts))) in
                  match found with
                  | None -> ()
                  | Some ((((_,_,_,_,unpaid,_,_,_,_),_,_,_,_) as state),cut,charged,shift,shifts) ->
                    let moving = if turning then is_last && cut.absolute > column else cut.absolute <> column in
                    let skipped = max 0 (vacancy grid reserved_slot None) in
                    let charged = if moving && Option.is_some booked && cut.absolute > reserved_column
                                  then add_space charged (skipped*skipped) else charged in
                    let orphan = if total > 0 && total < grid.orphan_lines then penalty else 0 in
                    let fee =
                      if moving && (slot > 0 || Option.is_some room) then slack*slack+orphan
                      else if carried then orphan else 0 in
                    let short = if is_last then penalty * List.length unpaid else 0 in
                    let narrowed = {paragraph with Paragraph.line_extent = cut.available} in
                    let line = Pipeline.line_cost narrowed style widow ~start ~finish ~line_index ~is_last in
                    let combined = Pipeline.add_cost {Pipeline.overrun = over; rest} line in
                    let steps = match action with
                      | Some turn when is_last -> fold_prefix source turn steps
                      | _ -> steps in
                    retain (source,i) state ((combined.Pipeline.overrun,combined.Pipeline.rest,add_space (add_space charged fee) short),side_offsets shifts (move_suffix cut.absolute shift ((source,cut)::steps)))
                in
                attempt (column,slot,total,bands,(if carried then pending else limits),prior,keep,room,false);
                let allow = match heading with
                  | None -> (slot > 0 || Option.is_some room) && not keep
                  | Some (Endnote _) -> (used > 0 || Option.is_some room) && not keep
                  | Some (Shared _) -> prior = 0 && (used > 0 || Option.is_some room)
                  | Some (Heading group) -> not turning && prior = 0 && (used > 0 || Option.is_some room) && (Option.is_some booked || group.boundary = Auto) in
                if allow then attempt (column+1,(if adjacent then reserved_slot else 0),total,[],pending,0,false,None,false);
                if adjacent && Option.is_none heading && (not keep || bands = []) then
                  attempt (column+2,0,total,[],pending,0,false,None,false)
              end;
              if i < last && not finish.Pipeline.candidate_mandatory then offer (i+1)
            in
            offer (index+1)
          in
          Option.iter extend (List.find_opt (fun (cost,_) -> cost = price) paths);
          visit ()
        end
    in visit ()
  in
  let satisfied i cuts =
    let _,_,paragraph,_,_ = inputs.(i) in
    match paragraph.Paragraph.widow, List.rev cuts with
    | Paragraph.Minimum_clusters n, cut::_ ->
      Paragraph.cluster_index_at_or_after paragraph cut.slice_end -
      Paragraph.cluster_index_at_or_after paragraph cut.slice_start >= n
    | Paragraph.No_widow, _ | Paragraph.Minimum_clusters _, [] -> true in
  Result.map (fun natural ->
    let retry = Array.mapi (fun i cuts -> not (satisfied i cuts)) natural in
    if Array.exists Fun.id retry then
      match search retry with
      | Ok bought when Array.for_all Fun.id (Array.mapi (fun i cuts ->
          List.length cuts = List.length natural.(i) && satisfied i cuts) bought) -> bought
      | Ok _ | Error _ -> natural
    else natural) (search (Array.make count false))

let render_column grid ordinal (before,following) foot =
  let address n = Json.Array [Json.of_int ((n / grid.columns) + 1); Json.of_int (n mod grid.columns)] in
  let column = ordinal mod grid.columns in
  let left = column_origin grid (ordinal / grid.columns + 1) column in
  let gap = grid.line_step - grid.em in
  let place row x y extra =
    ordinal, Json.Object
      (("page",Json.of_int ((ordinal / grid.columns)+1)) :: ("column",Json.of_int column)
       :: ("x",Json.of_int x) :: ("y",Json.of_int y) :: ("block_id",Json.String row.key)
       :: ("line",json_of_line row.item) :: extra)
  in

  let rec lower edge acc = function
    | [] -> acc
    | row :: rest ->
      let mark = row.mark in
      let depth = row.item.Layout.block_extent in
      let y = edge - depth in
      let bottom = y - ((depth+1)/2) in
      let first = List.is_empty rest in
      let a,b = row.item.Layout.line_range in
      let previous = if first && a > 0 then address before else Json.Null in
      let next = if List.is_empty acc && b < mark.source_end then address following else Json.Null in
      let cap = column_depth grid + row.surplus in
      let rule_x,rule_y = if grid.vertical then cap - bottom + 1,left else left,bottom - 2 in
      let rule = if first then Json.Object [("x",Json.of_int rule_x);("y",Json.of_int rule_y);
          ("length",Json.of_int (max 1 (grid.measure / 3)));("thickness",Json.of_int 1)] else Json.Null in
      let anchor = Json.Object [("block_id",Json.String mark.target);("offset",Json.Int mark.byte)] in
      let note = Json.Object [("anchor",anchor);("previous",previous);("next",next);("rule",rule)] in
      let kind,x,y = if grid.vertical then "sidenote",cap-edge,left+mark.inset
                     else "footnote",left+mark.inset,y in
      lower bottom (place row x y [(kind,note)] :: acc) rest
  in
  lower ((grid.capacity * grid.line_step) - gap) [] foot

let place_endnote grid note pairs =
  let gap = endnote_gap grid note in
  let anchor = Json.Object [("block_id", Json.String note.anchor_id);("offset", Json.Int note.anchor_byte)] in
  let address n = Json.Array [Json.of_int (n/grid.columns+1);Json.of_int (n mod grid.columns)] in
  let rec take column depth group = function
    | ((cut,(size,_)) as entry)::rest when cut.absolute = column ->
        take column (depth + size + gap) (entry::group) rest
    | rest -> depth - gap,List.rev group,rest in
  let rec place previous acc = function
    | [] -> List.rev acc
    | (first,_)::_ as rows ->
      let column = first.absolute in
      let total,group,rest = take column 0 [] rows in
      let next = match rest with [] -> Json.Null | (cut,_)::_ -> address cut.absolute in
      let start = if first.row + endnote_slots grid total = grid.capacity
                  then column_depth grid - total else first.row * grid.line_step in
      let draw (at,placed) (cut,(size,fields)) =
        let before = if at = start then previous else Json.Null in
        let after = if at + size = start + total then next else Json.Null in
        let link = Json.Object [("anchor",anchor);("previous",before);("next",after)] in
        let row = position_row ~inset:cut.shift grid column at size
            (("measure",Json.of_int cut.available)::("endnote",link)::fields) in
        at+size+gap,row::placed in
      let _,finished = List.fold_left draw (start,acc) group in
      place (address column) finished rest in
  place Json.Null [] pairs

module By_offset = Map.Make (Int)

let parallel_rows grid main rows =
  match grid.band,rows with
  | _,[] -> []
  | None,_ -> fail "missing parallel area"
  | Some (Parallel_area (edge,_,measure,leading,between,clearance,spread)),_ ->
    let limit = column_depth grid in
    let save lookup (_,row) =
      match object_field "row" row "line" with
      | None -> lookup
      | Some line ->
        let field key = integer_field "row" row key in
        let id = string_field "row" row "block_id" in
        let start,stop = range_field "line" line "range" in
        let target = if grid.vertical then limit - field "x" - grid.em else field "y" in
        let add old = Some (By_offset.add start (stop,field "page",target)
                             (Option.value old ~default:By_offset.empty)) in
        By_id.update id add lookup in
    let references = List.fold_left save By_id.empty main in
    let prepare row =
      let byte = Int64.to_int row.mark.byte in
      let hit = Option.bind (By_id.find_opt row.mark.target references)
        (By_offset.find_last_opt (fun start -> start <= byte)) in
      match hit with
      | Some (_,(stop,page,target)) when byte < stop ->
        let first = fst row.item.Layout.line_range = 0 in
        page,(if first then target else 0),row.item.Layout.block_extent,(if first then between else leading),row
      | Some _ | None -> fail "missing parallel reference" in
    let lines = Array.of_list (List.map prepare rows) in
    let n = Array.length lines in
    let positions = Array.make n (0,0) in
    let rec prefix first last_page free i =
      if i = n then i else
        let page,_,depth,gap,_ = lines.(i) in
        let need = depth + if i = first then 0 else gap in
        if page > last_page || need > free then i
        else prefix first last_page (free - need) (i+1) in
    let rec required_front first free gap i =
      if i = first then first else
        let _,_,depth,before,_ = lines.(i-1) in
        if depth + gap > free then i
        else required_front first (free - depth - gap) before (i-1) in
    let fill first stop page full =
      let available = ref limit in
      for i = first to stop-1 do
        let _,_,depth,gap,_ = lines.(i) in
        available := !available - depth - (if i = first then 0 else gap)
      done;
      let offset = ref 0 and delta = ref 0 in
      for i = first to stop-1 do
        let source,target,depth,gap,_ = lines.(i) in
        if i > first then offset := !offset + gap;
        let desired = if full || source < page then 0 else if source > page then limit else target in
        delta := min !available (max !delta (desired - !offset));
        positions.(i) <- page,!offset + !delta;
        offset := !offset + depth
      done in
    let rec place i previous =
      if i < n then (
        let reference,_,_,_,_ = lines.(i) in
        let next = max (previous+1) reference in
        let a,b = if spread && next > 1 then next - next mod 2,next - next mod 2 + 1 else next,next in
        let front = prefix i b limit i in
        let stop = if a = b then front else prefix front b limit front in
        let full = stop < n && (let p,_,_,_,_ = lines.(stop) in p <= b) in
        let rec local j =
          if j = front then j else
            let p,_,_,_,_ = lines.(j) in if p <= a then local (j+1) else j in
        let cut = if a = b || full then front else max (local i) (required_front i limit 0 stop) in
        fill i cut a full;
        fill cut stop b full;
        place stop b) in
    place 0 0;
    let render i (_,_,depth,_,row) =
      let page,at = positions.(i) in
      let col = grid.columns-1 in
      let address j =
        let other,_ = positions.(j) in
        if other = page then Json.Null else Json.Array [Json.of_int other;Json.of_int col] in
      let mark = row.mark in
      let start,stop = row.item.Layout.line_range in
      let before = if start > 0 then address (i-1) else Json.Null in
      let after = if stop < mark.source_end then address (i+1) else Json.Null in
      let along = if String.equal edge "head" || (String.equal edge "fore-edge" && page mod 2 = 0)
        then 0 else col * grid.column_step + grid.measure + clearance in
      let x,y = if grid.vertical then limit - at - depth,along else along,at in
      let anchor = Json.Object [("block_id",Json.String mark.target);("offset",Json.Int mark.byte)] in
      let note = Json.Object [("anchor",anchor);("previous",before);("next",after)] in
      page * grid.columns - 1,Json.Object [("page",Json.of_int page);("column",Json.of_int col);
        ("x",Json.of_int x);("y",Json.of_int y);("measure",Json.of_int measure);
        ("block_id",Json.String row.key);("parallel_note",note);("line",json_of_line row.item)] in
    Array.to_list (Array.mapi render lines)

let paginated_response grid geometry paragraphs pictures footnotes tables =
  let refuse key code range =
    Json.Object [("refusal",Json.Object [("block_id",Json.String key);("code",Json.String code);
      ("range",json_of_range range)])] in
  let oversized pic =
    pic.dimensions.Model.inline > grid.measure ||
    pic.dimensions.Model.block > (grid.capacity - 1) * grid.line_step + grid.em in
  let plates = List.fold_left (fun acc pic ->
    By_id.update pic.paragraph_id (fun old -> Some (pic :: Option.value ~default:[] old)) acc)
    By_id.empty (List.rev pictures) in
  let rec prepare acc = function
    | [] -> Ok (Array.of_list (List.rev acc))
    | (key,(_,_,Error (code,range)))::_ -> Error (refuse key code range)
    | (key,(heading,_,Ok (paragraph,style)))::rest ->
      let paragraph = if shared heading && paragraph.Paragraph.alignment = Paragraph.Justify
        then {paragraph with Paragraph.alignment = Paragraph.Start} else paragraph in
      let ordered = Option.value ~default:[] (By_id.find_opt key plates)
        |> List.stable_sort (fun a b -> compare a.offset b.offset) in
      let length = String.length paragraph.Paragraph.text.Model.source in
      if is_heading heading && (length = 0 || not (fits_columns grid heading)) then
        Error (refuse key "layout.heading-does-not-fit" (0,length))
      else prepare ((key,heading,paragraph,style,ordered)::acc) rest in
  let headings = List.fold_left (fun acc (key,(group,_,_)) ->
    if Option.is_some group then By_id.add key () acc else acc) By_id.empty paragraphs in
  let rec register entries reports = function
    | [] ->
      let sorted = By_id.map (List.stable_sort (fun (a,_) (b,_) -> compare a b)) entries in
      let lines = List.concat_map (fun (key,_) -> Option.value ~default:[] (By_id.find_opt key sorted)) paragraphs in
      let is_parallel (_,row) = row.mark.parallel in
      let band,lines = List.partition is_parallel lines in
      let ordinary = By_id.filter_map (fun _ items ->
        match List.filter (fun row -> not (is_parallel row)) items with [] -> None | rest -> Some rest) sorted in
      let blocked (_,row) =
        row.mark.inset >= grid.measure || note_depth true row.item > column_depth grid in
      let on_title (_,row) = By_id.mem row.mark.target headings in
      let invalid = match List.find_opt blocked lines with Some row -> Some row | None -> List.find_opt on_title lines in
      let deep = List.find_opt (fun (_,row) -> row.item.Layout.block_extent > column_depth grid) band in
      (match deep,invalid with
       | Some (_,row),_ -> Error (refuse row.key "layout.line-does-not-fit" row.item.Layout.line_range)
       | None,None -> Ok (ordinary,List.map snd band,List.rev reports)
       | None,Some (_,row) -> Error (refuse row.key (if grid.vertical then "layout.sidenote-does-not-fit" else "layout.footnote-does-not-fit") row.item.Layout.line_range))
    | (key,mark,input)::tail ->
      match Result.bind input compose_paragraph with
      | Error (code,range) -> Error (refuse key code range)
      | Ok result ->
        let tagged = List.map (fun item ->
          Int64.to_int mark.byte,{key;mark;item;surplus=0}) result.Layout.lines in
        let entries = By_id.update mark.target (fun old ->
          Some (Option.value ~default:[] old @ tagged)) entries in
        let reports = List.fold_left (fun kept d ->
          Json.Object [("block_id",Json.String key);("diagnostic",json_of_diagnostic d)] :: kept) reports result.Layout.diagnostics in
        register entries reports tail in
  let invalid = List.find_opt (fun pic -> oversized pic ||
      (Option.is_some pic.wrap && By_id.mem pic.paragraph_id headings)) pictures in
  match invalid, paragraphs with
  | None, _::_ ->
    (match prepare [] paragraphs with
    | Error error -> error
    | Ok sources ->
    (match register By_id.empty [] footnotes with
     | Error refusal -> refusal
     | Ok (registrations,band,note_reports) ->
    let invalid_table item =
      By_id.mem item.reference headings || item.width > grid.measure ||
      List.exists (fun height -> height > column_depth grid) item.data_rows ||
      match item.data_rows with
      | [] -> true
      | first::_ -> item.caption + item.header + first > column_depth grid in
    match List.find_opt invalid_table tables with
    | Some item -> refuse item.table_id "layout.table-does-not-fit" (0,0)
    | None ->
    (match page_search grid sources registrations tables with
     | Error (_,Some id) -> refuse id "layout.table-does-not-fit" (0,0)
     | Error (index,None) ->
       let key,heading,paragraph,_,_ = sources.(index) in
       let code = if is_heading heading then "layout.heading-does-not-fit" else "layout.line-does-not-fit" in
       refuse key code (0,String.length paragraph.Paragraph.text.Model.source)
     | Ok groups ->
       let sharing = Array.exists (fun (_,title,_,_,_) -> shared title) sources in
       let ends = Array.exists (fun (_,role,_,_,_) -> is_endnote role) sources in
       let render index steps =
         let key,heading,paragraph,style,_ = sources.(index) in
         let cuts = Array.of_list (List.map (fun step -> step.slice_start,step.slice_end,step.available) steps) in
         let output = Pipeline.render_measures {paragraph with Paragraph.on_grid = true} style cuts in
         let picture ordinal (pic,at) =
           let side,_,_ = Option.value ~default:("inline-start",None,9) pic.wrap in
           let inset = if String.equal side "inline-start" then 0 else grid.measure - pic.dimensions.Model.inline in
           let mark = Json.Object [("block_id",Json.String key);("offset",Json.Int pic.offset)] in
           let meta = Json.Object [("anchor",mark);("size",json_of_size pic.dimensions);("placement",Json.String side)] in
           position_row ~inset grid ordinal (at*grid.line_step) pic.dimensions.Model.block
             [("block_id",Json.String pic.picture_id);("illustration",meta)] in
         let depth = reserved_depth paragraph in
         let text_fields line =
           let before = Pipeline.interlinear_before paragraph line in
           ("block_id",Json.String key)::("line",json_of_line line)::
             (if before > 0 then [("interlinear_before",Json.of_int before)] else []) in
         let row step line =
           let fields = text_fields line @
               (if sharing || List.exists (fun p -> Option.is_some p.wrap) pictures then [("measure",Json.of_int step.available)] else []) in
           let main = position_row ~inset:step.shift grid step.absolute (step.row*grid.line_step) grid.em fields in
           List.map (picture step.absolute) step.images @ (main::step.tables) in
         let rows = match heading,steps with
           | None,_ -> List.concat (List.map2 row steps output.Layout.lines)
           | Some (Endnote note),_ ->
             let pairs = List.map2 (fun step line -> step,(depth line,text_fields line)) steps output.Layout.lines in
             place_endnote grid note pairs
           | Some ((Heading _ | Shared _) as group),first::_ ->
             let measure = if Option.is_some (spanning heading) then [("measure",Json.of_int first.available)] else [] in
             let fields = List.map (fun line ->
               depth line, text_fields line @ measure) output.Layout.lines in
             (match place_heading grid (first.absolute,first.row) group paragraph fields with
              | Some rows -> rows @ List.concat_map (fun step -> step.tables) steps
              | None -> fail "invalid heading positions")
           | Some (Heading _ | Shared _),[] -> fail "missing heading" in
         let tag d = Json.Object [("block_id",Json.String key);("diagnostic",json_of_diagnostic d)] in
         let shallow = List.for_all (fun one -> depth one <= grid.em) output.Layout.lines in
         (rows, List.map tag output.Layout.diagnostics), (heading,steps,shallow) in
       let data, positions = Array.mapi render groups |> Array.to_list |> List.split in
       let placed, reports = List.split data in
       let finish start size shallow rows =
         match start with
         | Some first when not (sharing || ends) && List.is_empty pictures && By_id.is_empty registrations && List.is_empty tables && grid.orphan_lines = 1 && grid.widow_lines = 1 && shallow ->
           balance_ending grid first (advance grid first size) rows
         | Some _ | None -> rows in
       let gather (start,size,shallow,rows,protected) part (heading,cuts,fits) =
         match heading with
         | None ->
           let eligible = List.filter (fun step -> step.absolute >= protected) cuts in
           let begin_at = match start,eligible with
             | None,first::_ -> Some (first.absolute,first.row)
             | _ -> start in
           begin_at, size+List.length eligible, shallow && fits, List.rev_append part rows,protected
         | Some (Shared _ | Endnote _) -> None,0,true,List.rev_append part rows,protected
         | Some (Heading group) ->
           let protected,full = match group.across,cuts with
             | Some span,first::_ ->
               (first.absolute/grid.columns+1)*grid.columns, (span.breadth = grid.columns && first.row = 0)
             | _ -> protected,false in
           let closing = match group.boundary with Page | Recto | Verso -> true | Column | Auto -> full in
           let preceding = if closing then finish start size shallow rows else rows in
           None,0,true,List.rev_append part preceding,protected in
       let start,size,shallow,prior,_ = List.fold_left2 gather (None,0,true,[],0) placed positions in
       let main = List.rev (finish start size shallow prior) in
       let released = Array.to_list groups |> List.concat |> List.concat_map (fun step -> step.notes) in
       let rec notes before rows = function
         | [] -> List.rev rows
         | (ordinal,lines)::rest ->
           let following = match rest with [] -> ordinal | (n,_)::_ -> n in
           let items = render_column grid ordinal (before,following) (List.rev lines) in
           notes ordinal (List.rev_append items rows) rest in
       let foot = notes 0 [] (grouped released) in
       let side = parallel_rows grid main band in
       let rows = List.stable_sort (fun (a,_) (b,_) -> compare a b) (main @ foot @ side) in
       Json.Object [("grid",geometry);("diagnostics",Json.Array (List.concat reports @ note_reports));
         ("lines",Json.Array (List.map snd rows));("spreads",Json.Array (document_spreads grid rows))])))
  | Some pic,_ -> refuse pic.picture_id "layout.illustration-does-not-fit" (0,0)
  | None,_ -> match pictures with
    | pic::_ -> refuse pic.picture_id "layout.illustration-does-not-fit" (0,0)
    | [] -> fail "missing illustration"


let read_table value =
  closed "table" value [ "id"; "anchor"; "inline"; "caption"; "header"; "rows"; "gap"; "repeat_header"; "split_rule" ];
  let table_id = string_field "table" value "id" in
  if String.equal table_id "" then fail "table id must be non-empty";
  let anchor = required "table" value "anchor" in
  closed "anchor" anchor ["block_id"; "offset"];
  let reference = string_field "anchor" anchor "block_id" in
  if String.equal reference "" then fail "empty identifier";
  let mark_byte = anchor_offset anchor in
  let positive item =
    let n = integer "table extent" item in
    if n <= 0 then fail "table extent must be positive";
    n
  in
  let width = positive (required "table" value "inline") in
  let group name = List.fold_left (fun depth item -> depth + positive item)
    0 (optional_array "table" value name) in
  let caption = group "caption" and header = group "header" in
  let data_rows = List.map positive (optional_array "table" value "rows") in
  if List.is_empty data_rows then fail "a table needs a data row";
  let space = Option.map (non_negative "gap") (object_field "table" value "gap") in
  let choice key normal extra =
    let selected = if Json.has key value then string_field "table" value key else normal in
    if String.equal selected normal then false
    else if String.equal selected extra then true
    else fail "invalid table choice"
  in
  let every = choice "repeat_header" "page" "every" in
  let both = choice "split_rule" "continuation" "both" in
  { table_id; reference; mark_byte; width; caption; header; data_rows; space; every; both }

let valid_marks mode blocks notes pictures tables =
  let firsts text =
    List.fold_left (fun acc cluster ->
      let first, _ = range_field "cluster" cluster "range" in Source_offsets.add (Int64.of_int first) acc)
      Source_offsets.empty (array_field "text" text "clusters") in
  let anchors = List.fold_left (fun acc (key,(role,_,text)) ->
    match role with
    | None -> By_id.add key (firsts text) acc
    | Some (Heading _ | Shared _) -> acc
    | Some (Endnote note) ->
      match By_id.find_opt note.anchor_id acc with
      | Some seen when Source_offsets.mem note.anchor_byte seen -> acc
      | Some _ | None -> fail "an endnote must reference the start of an earlier body cluster")
    By_id.empty blocks in
  List.iter (fun pic ->
    match By_id.find_opt pic.paragraph_id anchors with
    | Some seen when Source_offsets.mem pic.offset seen -> ()
    | Some _ | None -> fail "an illustration must reference the start of a body cluster") pictures;
  List.iter (fun item ->
    match By_id.find_opt item.reference anchors with
    | Some seen when Source_offsets.mem item.mark_byte seen -> ()
    | Some _ | None -> fail "a table must reference the start of a body cluster") tables;
  List.iter (fun (_, mark, _) ->
    match By_id.find_opt mark.target anchors with
    | Some seen when Source_offsets.mem mark.byte seen -> ()
    | Some _ | None ->
      let name = if mark.parallel then "parallel note" else if String.equal mode "vertical-rl" then "sidenote" else "footnote" in
      fail "a %s must reference the start of a body cluster" name) notes


module By_page = Map.Make (Int)

let page_objects vertical response =
  let add seen row =
    let item = match object_field "row" row "illustration" with
      | None -> object_field "row" row "table"
      | value -> value in
    match item with
    | None -> seen
    | Some data ->
      let size = size_of_json "object" (required "object" data "size") in
      let i,b = size.Model.inline,size.Model.block in
      let w,h = if vertical then b,i else i,b in
      let read = integer_field "row" row in
      let box = (read "x",read "y",w,h) in
      By_page.update (read "page") (fun xs -> Some (box :: Option.value xs ~default:[])) seen in
  match object_field "document" response "lines" with
  | Some _ -> List.fold_left add By_page.empty (array_field "document" response "lines")
  | None -> By_page.empty

let label_pages plan response =
  let exception Outside of int in
  let map_items name convert item =
    let fields = Option.value ~default:[] (Json.object_value item) in
    let apply (key,value) =
      if String.equal key name then
        (key,Json.Array (List.map convert (array_field "layout" item key)))
      else (key,value) in
    Json.Object (List.map apply fields)
  in
  match plan with
  | Some ({ labels = Some copy; _ } as grid) ->
    let span_i = (grid.columns - 1) * grid.column_step + grid.measure + band_extent grid.band in
    let span_b = (grid.capacity - 1) * grid.line_step + grid.em in
    let width,height = if grid.vertical then span_b,span_i else span_i,span_b in
    let inset = if Option.value copy.label_inset ~default:grid.vertical then grid.em else 0 in
    let upper = function Top_outer | Top_center -> true | Bottom_center | Bottom_outer | Fore_edge -> false in
    let centered = function Top_center | Bottom_center -> true | Top_outer | Bottom_outer | Fore_edge -> false in
    let align edge w = if centered edge then (width - w) / 2 else inset in
    let marks = page_objects grid.vertical response in
    let page item =
      if List.is_empty (array_field "page" item "columns") then item
      else
        let number = integer_field "page" item "number" in
        let recto = number mod 2 = 1 in
        let left = recto = grid.vertical in
        let head = if Leaf_set.mem number copy.hidden_heads then None
          else if recto then copy.odd_head else copy.even_head in
        let title = copy.head_position in
        let folio = if Leaf_set.mem number copy.centered_numbers then Bottom_center else copy.number_position in
        let place head numeral =
          let fore = (Option.is_some head && title = Fore_edge) ||
                     (Option.is_some numeral && folio = Fore_edge) in
          let line_gap = grid.line_step - grid.em in
          let minimum = if fore then line_gap else if grid.vertical then grid.em else grid.em + 1 in
          let default = if fore || grid.vertical then minimum else grid.em + (grid.em + 1) / 2 in
          let gap = Option.value copy.clearance ~default in
          let check ok = if not ok then raise (Outside number) in
          let offset = match head,numeral with
            | Some (_,a),Some b when fore ->
              check (a.Model.inline + b.Model.inline + 9 * grid.em <= height); 0
            | Some (_,a),Some b when upper title = upper folio ->
              let w = a.Model.inline and h = a.Model.block and m = b.Model.inline in
              (match centered title,centered folio with
              | true,true -> raise (Outside number)
              | true,false -> check (inset + m <= align title w); 0
              | false,true -> check (inset + w <= align folio m); 0
              | false,false -> m + h + (if copy.narrow_pair then (h+1)/2 else h))
            | _ -> 0 in
          let add is_head key text (size : Model.size) fields =
            let edge = if is_head then title else folio in
            check ((edge = Fore_edge) = fore && (not fore || grid.vertical) &&
                   gap >= minimum && gap <= 2147483647);
            let w = size.Model.inline and h = size.Model.block in
            let distance = if fore then (if is_head then 4 else 5) * grid.em
              else align edge w + (if is_head then offset else 0) in
            let long,short = if fore then height,width else width,height in
            check (distance >= 0 && distance + w <= long);
            let along = if (if fore then is_head else left) then distance else long - distance - w in
            let across = if (if fore then left else upper edge) then -gap-h else short + gap in
            check (across >= -2147483648 && across + h <= 2147483647);
            let x,y,mode = if fore then across,along,"vertical-rl" else along,across,"horizontal-tb" in
            let data = Json.Object [ ("text",Json.String text); ("size",json_of_size size);
              ("writing_mode",Json.String mode); ("x",Json.of_int x); ("y",Json.of_int y) ] in
            (key,data) :: fields in
          let fields = Option.value ~default:[] (Json.object_value item) in
          let fields = match head with
            | None -> fields
            | Some (text,size) -> add true "running_head" text size fields in
          Json.Object (match numeral with
            | None -> fields
            | Some size -> add false "page_number" (string_of_int number) size fields)
        in
        let beside size objects =
          let label = required "page" (place None (Some size)) "page_number" in
          let fore = folio = Fore_edge in
          let start = integer_field "label" label (if fore then "y" else "x") in
          let across = integer_field "label" label (if fore then "x" else "y") in
          let edge = if across < 0 then 0 else (if fore then width else height) - 1 in
          let adjacent (x,y,w,h) =
            let u,v,a,b = if fore then y,x,h,w else x,y,w,h in
            v <= edge && edge < v+b && u < start+size.Model.inline && start < u+a in
          List.exists adjacent objects in
        let visible = if Leaf_set.mem number copy.hidden_numbers then None else copy.page_number in
        let numeral = match visible, By_page.find_opt number marks with
          | Some size, Some objects when not copy.allow_adjacent && beside size objects -> None
          | value, _ -> value in
        place head numeral
    in
    (try map_items "spreads" (map_items "pages" page) response with
     | Outside n ->
       let rows = array_field "document" response "lines" in
       let first = List.find (fun row -> integer_field "row" row "page" = n) rows in
       Json.Object [ ("refusal",Json.Object [ ("block_id",required "row" first "block_id");
         ("code",Json.String "layout.label-does-not-fit"); ("range",Json.Array [Json.of_int 0;Json.of_int 0]) ]) ])
  | None | Some _ -> response

let document_response number body =
  let field reason read = document_field number reason read in
  field "unexpected document field" (fun () ->
    closed "document" body [ "writing_mode"; "line_extent"; "page"; "blocks"; "notes"; "illustrations"; "tables" ]);
  let mode = field "writing_mode must be a string" (fun () ->
    string_field "document" body "writing_mode") in
  let _direction = field "invalid writing_mode" (fun () -> writing_mode_of_string "document" mode) in
  let measure, grid, plan =
    match Json.has "page" body, Json.has "line_extent" body with
    | true, false ->
        (try page_geometry body with Invalid message -> fail "line %d: %s" number message)
    | false, true ->
        let extent = field "invalid line_extent" (fun () ->
          let extent = integer_field "document" body "line_extent" in
          if extent <= 0 then fail "invalid line extent";
          extent) in
        (extent, Json.Null, None)
    | _ -> fail "line %d: expected a page grid or a line extent" number
  in
  let blocks = field "invalid blocks" (fun () -> array_field "document" body "blocks") in
  let items name = field ("invalid " ^ name) (fun () -> optional_array "document" body name) in
  let paragraphs = List.map (document_block number mode measure) blocks in
  let footnotes = List.map (fun note ->
    let area = if Json.member_string "kind" note = Some "parallel" then
        match Option.bind plan (fun grid -> grid.band) with
        | None -> fail "line %d: a parallel note requires a reserved area on the page" number
        | Some band -> Some band
      else (
        let side = Json.member_string "kind" note = Some "sidenote" in
        if Option.is_none plan || side <> String.equal mode "vertical-rl" then
          fail "line %d: %s" number (if side then "a sidenote requires a vertical page" else "a footnote requires a horizontal page");
        None) in
    read_note number mode measure area note) (items "notes") in
  let pictures = List.map (fun picture ->
    if Option.is_none plan then fail "line %d: an illustration requires a page" number;
    field "invalid illustration" (fun () -> read_picture picture)) (items "illustrations") in
  let tables = List.map (fun table ->
    if Option.is_none plan then fail "line %d: a table requires a page" number;
    field "invalid table" (fun () -> read_table table)) (items "tables") in
  if Option.is_none plan && List.exists (fun (_, (h, _, _)) -> is_heading h) paragraphs
  then fail "line %d: a block heading needs a page grid" number;
  let ends = List.exists (fun (_, (role, _, _)) -> is_endnote role) paragraphs in
  if Option.is_none plan && ends then fail "line %d: an endnote needs a page grid" number;
  let ids = List.map fst paragraphs @ List.map (fun (key,_,_) -> key) footnotes
    @ List.map (fun pic -> pic.picture_id) pictures @ List.map (fun item -> item.table_id) tables in
  if Block_ids.cardinal (Block_ids.of_list ids) <> List.length ids then fail "duplicate block identifier";
  if ends || not (List.is_empty footnotes && List.is_empty pictures && List.is_empty tables) then
    valid_marks mode paragraphs footnotes pictures tables;
  let paragraphs = List.map (fun (id,(heading,length,request)) ->
    id, (heading, length, build_block ~document:true request)) paragraphs in
  let footnotes = List.map (fun (id,mark,request) ->
    id, mark, build_block ~document:true request) footnotes in
  let tag id key item = [ ("block_id", Json.String id); (key, item) ] in
  let rec continuous lines notes = function
    | [] ->
      Json.Object [ ("grid", grid); ("diagnostics", Json.Array (List.rev notes));
                    ("lines", Json.Array (List.rev lines)); ("spreads", Json.Array []) ]
    | (id, (_, _, measured)) :: rest ->
      match Result.bind measured compose_paragraph with
      | Error (code, range) ->
        Json.Object [ ("refusal", Json.Object
          [ ("block_id", Json.String id); ("code", Json.String code);
            ("range", json_of_range range) ]) ]
      | Ok layout ->
        let rows = List.fold_left (fun acc one -> Json.Object (tag id "line" (json_of_line one)) :: acc)
          lines layout.Layout.lines in
        let reports = List.fold_left (fun acc note -> Json.Object (tag id "diagnostic" (json_of_diagnostic note)) :: acc)
          notes layout.Layout.diagnostics in
        continuous rows reports rest
  in
  let response = match plan with
  | Some page when not (List.is_empty paragraphs) ->
    paginated_response page grid paragraphs pictures footnotes tables
  | None | Some _ -> continuous [] [] paragraphs
  in
  label_pages plan response

(** One NDJSON line as a request, or [None] for a blank line.
    Blank lines are ignored by the protocol, so they are not an error and do not consume an answer. *)
let request_of_line ?(number = 1) ?(at_limit = false) (line : string) : request option =
  if not (Utf8.is_valid line) then fail "line %d: input is not UTF-8" number;
  if String.for_all Json.is_space line then None
  else if at_limit then fail "input exceeds the 200000 message limit"
  else
    let value = Json.parse ~number line in
    try Some (request_of_json ~number value) with Invalid message -> fail "line %d: %s" number message

(** Read a valid request and return a layout or a refusal.
    Invalid messages end the stream. *)
let answer (request : request) : Json.t =
  let response =
    if String.equal request.version document_protocol then document_response request.number request.body
    else (
      (try measured_fields ~document:false request.body
       with Invalid reason -> fail "line %d: %s" request.number reason);
      match Result.bind (build_block ~document:false request.body) compose_paragraph with
      | Ok layout -> json_of_layout layout
      | Error (code, range) -> refusal_response code range)
  in
  wrap request.version ~id:request.id ~response
