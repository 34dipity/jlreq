#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit
         "../arith.rkt"
         "../parallel-geometry.rkt")

(module+ test
  (check-true (i64? i64-min))
  (check-true (i64? i64-max))
  (check-false (i64? (sub1 i64-min)))
  (check-false (i64? (add1 i64-max)))
  (check-equal? (chk+ (add1 i64-max) -1) i64-max)
  (check-equal? (chk- (sub1 i64-min) -1) i64-min)
  (check-equal? (parallel-envelope-step #f 0 0) (cons 0 0))
  (check-equal? (parallel-envelope-step (cons 0 0) 0 0) (cons 0 0))
  (check-equal? (parallel-envelope-step (cons 0 1000) 250 500) (cons 0 1000))
  (check-equal? (parallel-envelope-step (cons 250 750) 0 1000) (cons 0 1000))
  (check-equal? (parallel-envelope-step #f (sub1 i64-min) 1)
                (cons (sub1 i64-min) i64-min))
  (check-exn #rx"chk\\+:.*outside the 64 bit range"
             (lambda () (parallel-envelope-step (cons i64-min i64-max) i64-max 1)))
  (check-equal? (parallel-reading-origin (cons 0 1000) 500 #f) 250)
  (check-equal? (parallel-reading-origin (cons 0 1000) 1501 #f) -250)
  (check-equal? (parallel-reading-origin (cons 0 0) 0 #f) 0)
  (check-equal? (parallel-reading-origin (cons (sub1 i64-min) 0) 500 #t)
                (sub1 i64-min))
  (check-exn #rx"chk-:.*outside the 64 bit range"
             (lambda () (parallel-reading-origin (cons i64-min 0) 0 #f)))
  (check-equal? (parallel-clearance (cons 0 1000) (cons 250 750) (cons 0 0))
                (cons 0 0))
  (check-equal? (parallel-clearance (cons 0 1000) (cons -250 1251) (cons 0 0))
                (cons 250 251))
  (check-equal? (parallel-clearance (cons 0 1000) (cons -250 1251) (cons 100 200))
                (cons 150 51))
  (check-exn #rx"chk-:.*outside the 64 bit range"
             (lambda () (parallel-clearance (cons i64-max i64-max)
                                           (cons i64-min i64-min) (cons 0 0)))))
