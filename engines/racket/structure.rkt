#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/list
         "arith.rkt"
         "model.rkt"
         "style.rkt"
         "spacing.rkt")

(provide formula-constructs
         display-formula?
         (struct-out boundary)
         jidori-separations
         rows-of
         row-block-offsets
         row-margin
         balanced-split)


(: formula-constructs (-> paragraph (Listof construct)))
(define (formula-constructs para)
  (for/list : (Listof construct) ([one : construct (in-list (paragraph-constructs para))]
                                  #:when (eq? (construct-kind one) 'formula))
    one))

(: display-formula? (-> construct paragraph Boolean))
(define (display-formula? one para)
  (define clusters (paragraph-clusters para))
  (and (positive? (vector-length clusters))
       (<= (construct-start one) (cluster-start (vector-ref clusters 0)))
       (>= (construct-end one) (cluster-end (vector-ref clusters (sub1 (vector-length clusters)))))))


(define-type BaseAdvance (Pairof Natural Integer))
(define-type Separation (Pairof Natural Integer))
(struct boundary ([stated : Integer] [after : Natural] [open? : Boolean] [absorbed? : Boolean])
  #:transparent)

(: jidori-separations
   (-> Positive-Integer Positive-Integer (Listof BaseAdvance) (Listof boundary) Style
       (Listof Separation)))
(define (jidori-separations cells em bases boundaries style)
  (define want (chk* cells em))
  (define have
    (chk+ (for/fold ([sum 0]) ([one (in-list bases)]) (chk+ sum (cdr one)))
          (for/fold ([sum 0]) ([one (in-list boundaries)]) (chk+ sum (boundary-stated one)))))
  (define room (max 0 (chk- want have)))
  (define open : (Listof boundary)
    (for/list : (Listof boundary) ([one : boundary (in-list boundaries)]
                                   #:when (boundary-open? one))
      one))
  (define sites (length open))
  (cond
    [(zero? room) '()]
    [(<= sites 0)
     (define last-index
       (for/fold ([last-index : Natural 0]) ([one : BaseAdvance (in-list bases)]) (car one)))
     (list (cons (add1 last-index) room))]
    [else
     (define share (div-trunc room sites))
     (define left (rem-trunc room sites))
     (define trailing? (answer-is? style "adjustment.remainder" "trailing"))
     (for/list : (Listof Separation) ([one : boundary (in-list open)]
                                      [rank : Natural (in-naturals)]
                                      #:when (not (boundary-absorbed? one)))
       (define extra
         (if trailing?
             (if (>= rank (- sites left)) 1 0)
             (if (< rank left) 1 0)))
       (cons (boundary-after one) (chk+ share extra)))]))


(: rows-of (-> Positive-Integer Natural (Listof Natural) (Listof (Listof Natural))))
(define (rows-of count size at)
  (let walk : (Listof (Listof Natural))
    ([index : Natural 0]
     [rest : (Listof Natural) at]
     [row : (Listof Natural) '()]
     [out : (Listof (Listof Natural)) '()])
    (cond
      [(>= index size)
       (reverse (cons (reverse row) out))]
      [(and (pair? rest) (= index (car rest)) (pair? row))
       (walk index (cdr rest) '() (cons (reverse row) out))]
      [else (walk (add1 index) rest (cons index row) out)])))

(: row-margin (-> Integer Integer Boolean Integer))
(define (row-margin depth total vertical?)
  (define surplus (chk- depth total))
  (define low (div-trunc surplus 2))
  (if vertical? (chk- surplus low) low))

(: row-block-offsets (-> (Listof Integer) Integer Integer Boolean (Listof Integer)))
(define (row-block-offsets heights gap em vertical?)
  (define total
    (chk+ (for/fold ([sum 0]) ([one (in-list heights)]) (chk+ sum one))
          (chk* gap (max 0 (sub1 (length heights))))))
  (define start (row-margin em total vertical?))
  (let walk : (Listof Integer) ([rest : (Listof Integer) heights]
                                [at : Integer start]
                                [out : (Listof Integer) '()])
    (cond
      [(null? rest) (reverse out)]
      [else
       (walk (cdr rest)
             (chk+ (chk+ at (car rest)) gap)
             (cons (if vertical? (- at) at) out))])))

(: balanced-split
   (->* (Natural (-> Natural (Pairof Integer Integer))) ((Listof Natural)) Natural))
(define (balanced-split count lengths [offered '()])
  (cond
    [(< count 2) count]
    [else
     (define candidates : (Listof Natural)
       (if (null? offered)
           (for/list : (Listof Natural) ([rank : Natural (in-range 1 count)]) rank)
           (sort offered <)))
     (define first (car candidates))
     (define-values (best _score)
       (for/fold ([best : Natural first]
                  [held : score (split-score first (lengths first))])
                 ([rank : Natural (in-list (cdr candidates))])
         (define found (split-score rank (lengths rank)))
         (if (score<? found held) (values rank found) (values best held))))
     best]))

(struct score ([second-longer? : Boolean] [difference : Integer] [rank : Natural]) #:transparent)

(: split-score (-> Natural (Pairof Integer Integer) score))
(define (split-score rank found)
  (score (> (cdr found) (car found)) (abs (chk- (car found) (cdr found))) rank))

(: score<? (-> score score Boolean))
(define (score<? one other)
  (cond
    [(and (not (score-second-longer? one)) (score-second-longer? other)) #t]
    [(and (score-second-longer? one) (not (score-second-longer? other))) #f]
    [(< (score-difference one) (score-difference other)) #t]
    [(> (score-difference one) (score-difference other)) #f]
    [else (< (score-rank one) (score-rank other))]))
