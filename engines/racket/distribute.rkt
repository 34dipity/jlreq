#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(provide weighted-shares positional-shares)

(: prefix (All (A) (-> Natural (Listof A) (Listof A))))
(define (prefix count values)
  (if (or (zero? count) (null? values))
      '()
      (cons (car values) (prefix (sub1 count) (cdr values)))))

(: add-at (-> (Listof Integer) (Listof Natural) (Listof Integer)))
(define (add-at shares indices)
  (for/list : (Listof Integer) ([share : Integer (in-list shares)]
                                [index : Natural (in-naturals)])
    (if (member index indices) (add1 share) share)))

(: weighted-shares
   (-> Integer (Listof Integer) (Listof Integer) Boolean (Listof Integer)))
(define (weighted-shares total weights capacities trailing?)
  (unless (= (length weights) (length capacities))
    (raise-arguments-error 'weighted-shares
                           "every weight must have one capacity"
                           "weights" weights
                           "capacities" capacities))
  (define positive-weights
    (map (lambda ([weight : Integer]) (max 0 weight)) weights))
  (define rooms : (Listof Integer)
    (for/list : (Listof Integer) ([weight : Integer (in-list positive-weights)]
                                  [capacity : Integer (in-list capacities)])
      (if (positive? weight) (max 0 capacity) 0)))
  (define target (min (max 0 total) (for/sum : Integer ([room : Integer (in-list rooms)]) room)))
  (define scale (for/sum : Integer ([weight : Integer (in-list positive-weights)]) weight))
  (: reached? (-> Integer Integer Integer Integer Boolean))
  (define (reached? numerator denominator weight capacity)
    (or (zero? denominator) (<= (* capacity denominator) (* numerator weight))))
  (define-values (numerator denominator)
    (let settle : (Values Integer Integer)
      ([numerator : Integer target]
       [denominator : Integer scale]
       [fuel : Natural (add1 (length weights))])
      (define-values (full open)
        (for/fold ([full : Integer 0] [open : Integer 0])
                  ([weight : Integer (in-list positive-weights)]
                   [capacity : Integer (in-list rooms)])
          (if (reached? numerator denominator weight capacity)
              (values (+ full capacity) open)
              (values full (+ open weight)))))
      (define next-numerator (- target full))
      (if (or (zero? fuel)
              (and (= next-numerator numerator) (= open denominator)))
          (values next-numerator open)
          (settle next-numerator open (sub1 fuel)))))
  (define parts : (Listof (Pairof Integer Boolean))
    (for/list : (Listof (Pairof Integer Boolean))
      ([weight : Integer (in-list positive-weights)] [capacity : Integer (in-list rooms)])
      (cond
        [(reached? numerator denominator weight capacity) (cons capacity #f)]
        [else
         (define product (* numerator weight))
         (cons (quotient product denominator) (not (zero? (remainder product denominator))))])))
  (define answer
    (map (lambda ([part : (Pairof Integer Boolean)]) (car part)) parts))
  (define left
    (- target
       (for/sum : Integer ([part : (Pairof Integer Boolean) (in-list parts)]) (car part))))
  (define eligible : (Listof Natural)
    (for/list : (Listof Natural)
      ([part : (Pairof Integer Boolean) (in-list parts)]
       [index : Natural (in-naturals)]
       #:when (cdr part))
      index))
  (define order (if trailing? (reverse eligible) eligible))
  (unless (<= 0 left (length order))
    (error 'weighted-shares "the fractional shares did not hold the remainder"))
  (add-at answer (prefix (assert left exact-nonnegative-integer?) order)))

(: positional-shares (-> Integer (Listof Integer) Boolean (Listof Integer)))
(define (positional-shares total weights trailing?)
  (define positive (map (lambda ([weight : Integer]) (max 0 weight)) weights))
  (define scale (for/sum : Integer ([weight : Integer (in-list positive)]) weight))
  (cond
    [(or (<= total 0) (zero? scale)) (map (lambda ([_weight : Integer]) 0) weights)]
    [else
     (define floors : (Listof Integer)
       (for/list : (Listof Integer) ([weight : Integer (in-list positive)])
         (if (positive? weight) (quotient (* total weight) scale) 0)))
     (define left (- total (for/sum : Integer ([share : Integer (in-list floors)]) share)))
     (define eligible : (Listof Natural)
       (for/list : (Listof Natural) ([weight : Integer (in-list positive)]
                                     [index : Natural (in-naturals)]
                                     #:when (positive? weight))
         index))
     (define order (if trailing? (reverse eligible) eligible))
     (unless (<= 0 left (length order))
       (error 'positional-shares "the positive weights did not hold the remainder"))
     (add-at floors (prefix (assert left exact-nonnegative-integer?) order))]))
