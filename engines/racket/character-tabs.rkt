#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require "jidori-tabs.rkt")

(provide character-tab-offset character-tab-exposure)

(: character-tab-offset (-> (Option Integer) Integer Integer))
(define (character-tab-offset found whole)
  (if found found whole))

(: character-tab-exposure (-> (Option Natural) Natural Exposure))
(define (character-tab-exposure found high)
  (if (and found (< found high)) 'unaffected 'whole))
