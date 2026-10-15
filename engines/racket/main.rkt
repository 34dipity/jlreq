#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require "protocol.rkt" (prefix-in tables: "tables.rkt"))

(define program : String "jlreq-engine-racket")

(: die (-> String Nothing))
(define (die message)
  (eprintf "~a: ~a\n" program message)
  (exit 2))

(: serve (-> Void))
(define (serve)
  (define in (current-input-port))
  (define out (current-output-port))
  (let loop ()
    (define line (read-line in 'linefeed))
    (unless (eof-object? line)
      (define one (line->request line))
      (when one
        (write-response (answer one) out))
      (loop))))

(module+ main
  (with-handlers ([exn:fail? (lambda ([raised : exn:fail])
                               (die (format "specification tables: ~a" (exn-message raised))))])
    (tables:self-check))
  (with-handlers ([exn:fail? (lambda ([raised : exn:fail]) (die (exn-message raised)))])
    (serve))
  (flush-output))
