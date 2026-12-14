(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

(** The engine process.

    [jlreq-conformance run] starts this executable once, with no arguments and no environment it tells us about, writes every request to stdin as one JSON object per line, closes stdin, and reads one response line per request after the process exits.
    There is no handshake and no way to ask a question back.

    Exit codes are the protocol's:

    - [0] every request was answered, with a layout or with a refusal;
    - [2] the specification tables did not come out right, a line was not JSON, an envelope named a protocol or a specification this engine does not speak, or a request was invalid in a way the protocol does not answer in band.

    A request that states a break strictly inside an indivisible construct is answered in band with a refusal (docs/decisions/construct-break-refusal.md), and the engine goes on to the next request.
    A wrong {i answer} is not an error here.
    It is reported by the runner as a DIFF and exits the {i runner} 1. *)

let die message =
  prerr_endline ("jlreq: " ^ message);
  exit 2

(** Read the stream one byte at a time and stop at the first size violation. *)
let read_record buffer total =
  Buffer.clear buffer;
  let rec collect used =
    match input_char stdin with
    | exception End_of_file ->
      if Buffer.length buffer = 0 then None else Some (Buffer.contents buffer, used)
    | _ when used = 268435456 -> die "input exceeds the 268435456 byte total limit"
    | '\n' -> Some (Buffer.contents buffer, used + 1)
    | _ when Buffer.length buffer = 1048576 -> die "input message exceeds the 1048576 byte line limit"
    | byte ->
      Buffer.add_char buffer byte;
      collect (used + 1)
  in
  collect total

(** Answer every line of stdin. *)
let serve () =
  let buffer = Buffer.create 4096 in
  let rec loop number total remaining =
    match read_record buffer total with
    | None -> ()
    | Some (line, consumed) ->
      match Jlreq_proto.Protocol.request_of_line ~number ~at_limit:(remaining = 0) line with
      | None -> loop (number + 1) consumed remaining
      | Some request ->
        let answer = Jlreq_proto.Protocol.answer request in
        print_string (Jlreq_proto.Json.to_string (Jlreq_proto.Json.canonical answer));
        print_char '\n';
        flush stdout;
        loop (number + 1) consumed (remaining - 1)
  in
  loop 1 0 200000

let () =
  set_binary_mode_in stdin true;
  set_binary_mode_out stdout true;
  (try
     Jlreq.Tables.self_check ();
     Jlreq.Style.self_check ()
   with
  | Jlreq.Tables.Invalid message -> die ("specification tables: " ^ message)
  | Jlreq.Style.Invalid message -> die ("specification tables: " ^ message)
  | Jlreq.Spec.Invalid message -> die ("specification tables: " ^ message)
  | Jlreq.Tsv.Invalid message -> die ("specification tables: " ^ message));
  (try serve () with
  | Jlreq_proto.Json.Invalid message -> die message
  | Jlreq_proto.Protocol.Invalid message -> die message
  | Jlreq.Utf8.Malformed message -> die message
  | Jlreq.Normalize.Invalid message -> die message
  | Jlreq.Paragraph.Invalid message -> die message
  | Jlreq.Style.Invalid message -> die message
  | Jlreq.Spec.Invalid message -> die message
  | Jlreq.Tables.Invalid message -> die message
  | Jlreq.Tsv.Invalid message -> die message
  | exception_ -> die (Printexc.to_string exception_));
  flush stdout
