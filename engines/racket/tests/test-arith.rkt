#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require typed/rackunit "../arith.rkt")

(module+ test

  (check-equal? i64-max 9223372036854775807)
  (check-equal? i64-min -9223372036854775808)
  (check-true (i64? i64-max))
  (check-true (i64? i64-min))
  (check-false (i64? (add1 i64-max)))
  (check-false (i64? (sub1 i64-min)))

  (check-equal? (sat+ 2 3) 5)
  (check-equal? (sat+ i64-max 1) i64-max "saturating_add stops at i64::MAX")
  (check-equal? (sat+ i64-max i64-max) i64-max)
  (check-equal? (sat+ i64-min -1) i64-min)
  (check-equal? (sat- 2 3) -1)
  (check-equal? (sat- i64-min 1) i64-min "saturating_sub stops at i64::MIN")
  (check-equal? (sat- i64-max -1) i64-max)
  (check-equal? (sat* 6 7) 42)
  (check-equal? (sat* i64-max 2) i64-max)
  (check-equal? (sat* i64-max -2) i64-min)
  (check-equal? (sat* i64-min -1) i64-max "saturating_mul: -i64::MIN has no i64")
  (check-equal? (sat* 0 i64-min) 0)

  (check-equal? (sat-neg 5) -5)
  (check-equal? (sat-neg i64-min) i64-max "saturating_neg: i64::MIN becomes i64::MAX")
  (check-equal? (sat-abs -5) 5)
  (check-equal? (sat-abs i64-min) i64-max)

  (check-equal? (chk+ 2 3) 5)
  (check-exn exn:fail? (lambda () (chk+ i64-max 1)) "the checked forms refuse to leave the range")
  (check-exn exn:fail? (lambda () (chk- i64-min 1)))
  (check-exn exn:fail? (lambda () (chk* i64-max 2)))

  (check-equal? cost-ceiling (sub1 (expt 2 62)) "the line-breaking cost stops at 2^62 - 1")
  (check-equal? (bounded+ 2 3) 5)
  (check-equal? (bounded+ cost-ceiling 1) cost-ceiling "a bounded sum stops at the ceiling")
  (check-equal? (bounded+ (sub1 cost-ceiling) 1) cost-ceiling)
  (check-equal? (bounded+ cost-ceiling cost-ceiling) cost-ceiling)
  (check-equal? (bounded* 6 7) 42)
  (check-equal? (bounded* cost-ceiling 2) cost-ceiling "a bounded product stops at the ceiling")
  (check-equal? (bounded* cost-ceiling 0) 0 "nothing times the ceiling is nothing")
  (check-equal? (bounded* (expt 2 31) (expt 2 31)) cost-ceiling "2^62 is one past the ceiling")


  (check-equal? i32-max 2147483647)
  (check-equal? i32-min -2147483648)
  (check-true (i32? 0))
  (check-false (i32? (add1 i32-max)))
  (check-equal? (clamp-i32 (add1 i32-max)) i32-max)
  (check-equal? (clamp-i32 (sub1 i32-min)) i32-min)
  (check-equal? (clamp-i32 1000) 1000)
  (check-equal? (i32+ i32-max 1) i32-max)
  (check-equal? (i32- i32-min 1) i32-min)
  (check-equal? (i32+ 1000 720) 1720)


  (check-equal? (div-trunc -7 2) -3 "Rust's / truncates; a floor would give -4")
  (check-equal? (div-trunc 7 -2) -3)
  (check-equal? (rem-trunc -7 2) -1 "Rust's % takes the sign of the dividend")
  (check-equal? (rem-trunc 7 -2) 1)
  (check-equal? (div-trunc 1665 2) 832)


  (check-equal? (usub 5 3) 2)
  (check-equal? (usub 3 5) 0 "a byte offset minus a byte offset never goes negative")
  (check-equal? (usub 0 0) 0)
  (check-equal? (uadd 3 5) 8))

;;; Division rounded up, which resolves every amount JLReq states in ems (docs/decisions/integer-contract-edges.md).
(module+ test
  (check-equal? (div-ceil 7 2) 4 "a half em of seven units is four")
  (check-equal? (div-ceil 6 2) 3 "and of six, three: at an em the fraction divides nothing is rounded")
  (check-equal? (div-ceil (* 7 180) 720) 2 "a quarter em of seven units is two")
  (check-equal? (div-ceil (* 1000 240) 720) 334 "a third of an em of a thousand units is 334")
  (check-equal? (div-ceil 0 720) 0)
  (check-equal? (div-ceil -7 2) -3 "the least integer not less than -3.5"))
