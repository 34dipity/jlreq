#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require "model.rkt")

(provide ruby-solid-boundary annotation-transform)

(: ruby-solid-boundary (-> Integer Integer Boolean))
(define (ruby-solid-boundary before after)
  (or (and (= before 27) (= after 27))
      (and (= before 24) (= after 24))))

(: annotation-transform (-> WritingMode Frame (U 'identity 'rotate-clockwise)))
(define (annotation-transform writing-mode frame)
  (if (and (eq? writing-mode 'vertical-rl) (eq? frame 'proportional))
      'rotate-clockwise
      'identity))
