#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require "protocol.rkt" (prefix-in tables: "tables.rkt"))

(: die (-> String Nothing))
(define (die message)
  (eprintf "jlreq: ~a\n" message)
  (exit 2))

(: decode-line (-> Bytes Positive-Integer String))
(define (decode-line line number)
  (with-handlers ([exn:fail:contract?
                   (lambda ([_ : exn:fail:contract])
                     (die (format "line ~a: input is not UTF-8" number)))])
    (bytes->string/utf-8 line #f)))

;;; Count LF against the stream and stop as soon as either byte budget runs out.
(: read-record (-> Input-Port Natural (Values (Option Bytes) Natural)))
(define (read-record in total)
  (define out (open-output-bytes))
  (let loop ([size : Natural 0] [used : Natural total])
    (define byte (read-byte in))
    (cond
      [(eof-object? byte)
       (values (and (positive? size) (get-output-bytes out)) used)]
      [(= used 268435456) (die "input exceeds the 268435456 byte total limit")]
      [(= byte 10) (values (get-output-bytes out) (add1 used))]
      [(= size 1048576) (die "input message exceeds the 1048576 byte line limit")]
      [else
       (write-byte byte out)
       (loop (add1 size) (add1 used))])))

(: serve (-> Void))
(define (serve)
  (define in (current-input-port))
  (define out (current-output-port))
  (let loop ([number : Positive-Integer 1] [total : Natural 0] [messages : Natural 0])
    (define-values (line consumed) (read-record in total))
    (when line
      (define one (line->request (decode-line line number) (= messages 200000) number))
      (when one
        (write-response (answer one) out)
        (flush-output out))
      (loop (add1 number) consumed (if one (add1 messages) messages)))))

(module+ main
  (with-handlers ([exn:fail? (lambda ([raised : exn:fail])
                               (die (format "specification tables: ~a" (exn-message raised))))])
    (tables:self-check))
  (with-handlers ([exn:fail? (lambda ([raised : exn:fail]) (die (exn-message raised)))])
    (serve))
  (flush-output))
