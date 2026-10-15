#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require "arith.rkt")

(provide parts-per-em
         largest-shortfall-ems
         non-last-weight
         even-texture-weight
         last-weight
         discretionary-charge
         warichu-charge-per-cluster
         formula-operator-charge
         formula-other-charge
         widow-charge-per-cluster
         line-overrun
         shortfall-parts
         line-badness
         warichu-charge
         formula-charge
         widow-charge
         (struct-out cost)
         zero-cost
         cost-add
         cost<?)

(: parts-per-em Positive-Integer)
(define parts-per-em 720)

(: largest-shortfall-ems Positive-Integer)
(define largest-shortfall-ems 1000)

(: non-last-weight Positive-Integer)
(define non-last-weight 100)

(: even-texture-weight Positive-Integer)
(define even-texture-weight 200)

(: last-weight Positive-Integer)
(define last-weight 1)

(: discretionary-charge Positive-Integer)
(define discretionary-charge 5184000)

(: warichu-charge-per-cluster Positive-Integer)
(define warichu-charge-per-cluster 51840000)

(: formula-operator-charge Positive-Integer)
(define formula-operator-charge 5184000000)

(: formula-other-charge Positive-Integer)
(define formula-other-charge 10368000000)

(: widow-charge-per-cluster Positive-Integer)
(define widow-charge-per-cluster 51840000000)

(: line-overrun (-> (Option Integer) Integer Integer))
(define (line-overrun width measure)
  (cond
    [(not width) cost-ceiling]
    [(<= width measure) 0]
    [else (min (- width measure) cost-ceiling)]))

(: shortfall-parts (-> (Option Integer) Integer Positive-Integer Integer))
(define (shortfall-parts width measure em)
  (cond
    [(not width) 0]
    [(>= width measure) 0]
    [else
     (define missed (min (- measure width) (* largest-shortfall-ems em)))
     (quotient (+ (* 2 parts-per-em missed) em) (* 2 em))]))

(: line-badness (-> Integer Boolean Boolean Integer))
(define (line-badness parts last? even-texture?)
  (bounded* (cond
              [last? last-weight]
              [even-texture? even-texture-weight]
              [else non-last-weight])
            (bounded* parts parts)))

(: warichu-charge (-> Integer Integer Integer))
(define (warichu-charge before after)
  (bounded* warichu-charge-per-cluster (abs (- before after))))

(: formula-charge (-> (Option Integer) Integer))
(define (formula-charge class)
  (case class
    [(17) 0]
    [(18) formula-operator-charge]
    [else formula-other-charge]))

(: widow-charge (-> Integer Integer Integer))
(define (widow-charge minimum held)
  (bounded* widow-charge-per-cluster (max 0 (- minimum held))))

(struct cost ([overrun : Integer] [rest : Integer]) #:transparent)

(: zero-cost cost)
(define zero-cost (cost 0 0))

(: cost-add (-> cost cost cost))
(define (cost-add a b)
  (cost (bounded+ (cost-overrun a) (cost-overrun b)) (bounded+ (cost-rest a) (cost-rest b))))

(: cost<? (-> cost cost Boolean))
(define (cost<? a b)
  (or (< (cost-overrun a) (cost-overrun b))
      (and (= (cost-overrun a) (cost-overrun b)) (< (cost-rest a) (cost-rest b)))))
