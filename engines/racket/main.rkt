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

(: serve (-> Void))
(define (serve)
  (define in (current-input-port))
  (define out (current-output-port))
  (let loop ([number : Positive-Integer 1])
    (define line (read-bytes-line in 'linefeed))
    (unless (eof-object? line)
      (define one (line->request (decode-line line number)))
      (when one
        (write-response (answer one) out))
      (loop (add1 number)))))

(module+ main
  (with-handlers ([exn:fail? (lambda ([raised : exn:fail])
                               (die (format "specification tables: ~a" (exn-message raised))))])
    (tables:self-check))
  (with-handlers ([exn:fail? (lambda ([raised : exn:fail]) (die (exn-message raised)))])
    (serve))
  (flush-output))
