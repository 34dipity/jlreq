#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require (prefix-in tables: "tables.rkt") "spacing.rkt" "style.rkt" "arith.rkt")

(provide reduction-of
         expansion-of
         table-five-withholds-expansion
         third-em
         (struct-out reduction)
         (struct-out expansion)
         word-space-floor
         word-space-ceiling
         reduction-table-of)

(struct reduction ([floor : Integer] [stage : (Option Integer)] [two-valued? : Boolean]) #:transparent)

(struct expansion ([ceiling : (Option Integer)] [stage : (Option Integer)] [residual? : Boolean]) #:transparent)

(: reduction-table-of (-> Style tables:matrix))
(define (reduction-table-of style)
  (define chosen (answer style "adjustment.reduction_table"))
  (tables:matrix-of (cond
                      [(string=? chosen "table-3") 3]
                      [(string=? chosen "table-4") 4]
                      [else 5])))

(: table6 tables:matrix)
(define table6 (tables:matrix-of 6))

(: proportion (-> Integer Integer Integer Integer))
(define (proportion amount numerator denominator)
  (if (zero? denominator) 0 (div-trunc (chk* amount numerator) denominator)))

(: reduction-of (-> tables:matrix Integer Integer (Listof contribution) reduction))
(define (reduction-of table before after terms)
  (define found (tables:cell-at table before after))
  (cond
    [(tables:movable? found)
     (define floor
       (if (and (= (tables:matrix-number table) 5) (= before 7) (= after 5))
           (for/fold ([kept : Integer 0]) ([one (in-list terms)])
             (chk+ kept (if (eq? (contribution-owner one) 'before)
                            (em-amount (tables:movable-limit found) (contribution-em one))
                            (contribution-amount one))))
           (floor-of terms (- (tables:movable-amount found) (tables:movable-limit found)))))
     (reduction floor
                (tables:movable-stage found)
                (tables:movable-two-valued? found))]
    [else (reduction (total-of terms) #f #f)]))

(: floor-of (-> (Listof contribution) Integer Integer))
(define (floor-of terms capacity)
  (let walk : Integer ([rest : (Listof contribution) (reverse terms)]
                       [left : Integer capacity]
                       [sum : Integer 0])
    (cond
      [(null? rest) sum]
      [else
       (define one (car rest))
       (define units (contribution-units one))
       (define taken (if (positive? units) (min left units) 0))
       (define kept
         (if (positive? units)
             (em-amount (- units taken) (contribution-em one))
             (contribution-amount one)))
       (walk (cdr rest) (- left taken) (chk+ sum kept))])))

(: table-five-withholds-expansion (-> Style Positive-Integer (Option Integer) (Option Integer)))
(define (table-five-withholds-expansion style em ceiling)
  (if (and ceiling (answer-is? style "adjustment.reduction_table" "table-5"))
      (min ceiling (em-amount 180 em))
      ceiling))

(: expansion-of (-> Integer Integer Positive-Integer expansion))
(define (expansion-of before after em)
  (define found (tables:cell-at table6 before after))
  (cond
    [(tables:movable? found)
     (expansion (em-amount (tables:movable-limit found) em)
                (tables:movable-stage found)
                #t)]
    [(eq? found 'residual) (expansion #f #f #t)]
    [else (expansion #f #f #f)]))

(: third-em (-> Positive-Integer Integer))
(define (third-em em)
  (em-amount 240 em))

(: word-space-floor (-> Positive-Integer Integer))
(define (word-space-floor em)
  (em-amount 180 em))

(: word-space-ceiling (-> Positive-Integer Integer))
(define (word-space-ceiling em)
  (em-amount 360 em))
