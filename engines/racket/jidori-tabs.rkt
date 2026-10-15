#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(provide Exposure reservation)

(define-type Exposure (U 'unaffected 'whole 'half-even 'half-odd))

(: reservation (-> Natural Natural Exposure Natural))
(define (reservation required gap exposure)
  (if (<= required gap)
      0
      (case exposure
        [(unaffected) (max 0 (- required gap))]
        [(whole) required]
        [(half-even) (min required (* 2 (max 0 (- required gap))))]
        [(half-odd) (min required (add1 (* 2 (max 0 (- required gap)))))])))
