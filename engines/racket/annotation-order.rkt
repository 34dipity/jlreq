#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require (only-in "model.rkt" WritingMode ConstructKind))

(provide annotation-precedes? grouping-construct?)

(: annotation-precedes? (-> Boolean (Option Natural) Natural Boolean))
(define (annotation-precedes? tcy? previous candidate)
  (and (not tcy?) (or (not previous) (< candidate previous))))

(: grouping-construct? (-> WritingMode ConstructKind Boolean))
(define (grouping-construct? writing-mode kind)
  (or (eq? kind 'furiwake)
      (and (eq? writing-mode 'vertical-rl) (eq? kind 'tate-chu-yoko))))
