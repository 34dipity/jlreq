(* SPDX-FileCopyrightText: 2026 jlreq contributors *)
(* *)
(* SPDX-License-Identifier: MIT OR Apache-2.0 *)

val protocol : string
val document_protocol : string
val spec : string

exception Invalid of string

type request = { id : string; body : Json.t; number : int; version : string }

val request_of_json : ?number:int -> Json.t -> request
val empty_response : Json.t
val envelope_of_response : id:string -> response:Json.t -> Json.t
val request_of_line : ?number:int -> ?at_limit:bool -> string -> request option
val answer : request -> Json.t
