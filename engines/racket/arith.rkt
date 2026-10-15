#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(provide i64-max
         i64-min
         i64?
         clamp-i64
         sat+
         sat-
         sat*
         sat-neg
         sat-abs
         chk+
         chk-
         chk*
         cost-ceiling
         bounded+
         bounded*
         i32-max
         i32-min
         i32?
         clamp-i32
         i32+
         i32-
         div-trunc
         rem-trunc
         div-ceil
         usub
         uadd)


(: i64-max Integer)

(define i64-max 9223372036854775807)

(: i64-min Integer)
(define i64-min -9223372036854775808)

(: i64? (-> Integer Boolean))
(define (i64? value)
  (<= i64-min value i64-max))

(: clamp-i64 (-> Integer Integer))
(define (clamp-i64 value)
  (cond
    [(< value i64-min) i64-min]
    [(> value i64-max) i64-max]
    [else value]))

(: sat+ (-> Integer Integer Integer))
(define (sat+ a b) (clamp-i64 (+ a b)))
(: sat- (-> Integer Integer Integer))
(define (sat- a b) (clamp-i64 (- a b)))
(: sat* (-> Integer Integer Integer))
(define (sat* a b) (clamp-i64 (* a b)))

(: sat-neg (-> Integer Integer))
(define (sat-neg a) (clamp-i64 (- a)))
(: sat-abs (-> Integer Integer))
(define (sat-abs a) (clamp-i64 (abs a)))

(: checked (-> Symbol Integer Integer))
(define (checked who value)
  (unless (i64? value)
    (raise (exn:fail (format "~a: ~a is outside the 64 bit range this engine computes in" who value)
                     (current-continuation-marks))))
  value)

(: chk+ (-> Integer Integer Integer))
(define (chk+ a b) (checked 'chk+ (+ a b)))
(: chk- (-> Integer Integer Integer))
(define (chk- a b) (checked 'chk- (- a b)))
(: chk* (-> Integer Integer Integer))
(define (chk* a b) (checked 'chk* (* a b)))

(: cost-ceiling Integer)
(define cost-ceiling 4611686018427387903)

(: bounded+ (-> Integer Integer Integer))
(define (bounded+ a b)
  (min (+ a b) cost-ceiling))

(: bounded* (-> Integer Integer Integer))
(define (bounded* a b)
  (min (* a b) cost-ceiling))


(: i32-max Integer)
(define i32-max 2147483647)
(: i32-min Integer)
(define i32-min -2147483648)

(: i32? (-> Integer Boolean))
(define (i32? value)
  (<= i32-min value i32-max))

(: clamp-i32 (-> Integer Integer))
(define (clamp-i32 value)
  (cond
    [(< value i32-min) i32-min]
    [(> value i32-max) i32-max]
    [else value]))

(: i32+ (-> Integer Integer Integer))
(define (i32+ a b) (clamp-i32 (+ a b)))
(: i32- (-> Integer Integer Integer))
(define (i32- a b) (clamp-i32 (- a b)))


(: div-trunc (-> Integer Integer Integer))
(define (div-trunc a b) (quotient a b))

(: rem-trunc (-> Integer Integer Integer))
(define (rem-trunc a b) (remainder a b))

(: div-ceil (-> Integer Positive-Integer Integer))
(define (div-ceil a b)
  (if (positive? (remainder a b)) (add1 (quotient a b)) (quotient a b)))


(: usub (-> Natural Natural Natural))
(define (usub a b)
  (if (> a b) (assert (- a b) exact-nonnegative-integer?) 0))

(: uadd (-> Natural Natural Natural))
(define (uadd a b)
  (+ a b))
