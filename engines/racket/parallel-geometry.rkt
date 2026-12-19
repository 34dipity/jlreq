#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require (only-in "arith.rkt" chk+ chk- div-trunc))

(provide Span
         parallel-envelope-step
         parallel-reading-origin
         parallel-clearance)

(define-type Span (Pairof Integer Integer))

(: parallel-envelope-step (-> (Option Span) Integer Natural Span))
(define (parallel-envelope-step previous low body)
  (define high (chk+ low body))
  (if previous
      (cons (min (car previous) low) (max (cdr previous) high))
      (cons low high)))

(: parallel-reading-origin (-> Span Natural Boolean Integer))
(define (parallel-reading-origin body reading leading?)
  (if leading?
      (car body)
      (chk+ (car body) (div-trunc (chk- (chk- (cdr body) (car body)) reading) 2))))

(: parallel-clearance (-> Span Span (Pairof Natural Natural) Span))
(define (parallel-clearance unit reading allowed)
  (cons (max 0 (chk- (chk- (car unit) (car reading)) (car allowed)))
        (max 0 (chk- (chk- (cdr reading) (cdr unit)) (cdr allowed)))))
