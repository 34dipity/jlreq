#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit "../jidori-tabs.rkt")

(module+ test
  (check-equal? (reservation 0 0 'whole) 0)
  (check-equal? (reservation 2 3 'half-odd) 0)
  (check-equal? (reservation 3 2 'unaffected) 1)
  (check-equal? (reservation 3 2 'whole) 3)
  (check-equal? (reservation 3 2 'half-even) 2)
  (check-equal? (reservation 3 2 'half-odd) 3)
  (check-equal? (reservation (expt 2 100) 1 'half-odd) (expt 2 100)))
