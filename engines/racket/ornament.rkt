#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/list
         "arith.rkt"
         "model.rkt"
         "ruby-rules.rkt"
         "spacing.rkt")

(provide (struct-out ornament)
         (struct-out ornament-piece)
         (struct-out ornament-base)
         ornament-constructs
         plan-ornament)

(define-type OrnamentKind (U 'emphasis-dots 'script 'reference-mark))
(struct ornament-piece ([start : Natural] [end : Natural] [advance : Natural] [size : extent]
                        [transform : Transform])
  #:transparent)
(struct ornament-base ([index : Natural] [start : Natural] [advance : Integer] [size : extent])
  #:transparent)
(struct ornament ([index : Natural]
                  [kind : OrnamentKind]
                  [start : Natural]
                  [end : Natural]
                  [mark : (Option Char)]
                  [annotation : (Listof ornament-piece)])
  #:transparent)

(: shaped-pieces (-> shaped-value WritingMode (Listof ornament-piece)))
(define (shaped-pieces shaped writing-mode)
  (for/list : (Listof ornament-piece)
    ([held : cluster (in-vector (shaped-value-clusters shaped))])
    (ornament-piece (cluster-start held)
                    (cluster-end held)
                    (cluster-advance held)
                    (or (cluster-size held) (shaped-value-size shaped))
                    (annotation-transform writing-mode
                                          (or (cluster-frame held) (shaped-value-frame shaped))))))

(: script-transform (-> paragraph construct Transform))
(define (script-transform para one)
  (cond
    [(eq? (paragraph-writing-mode para) 'horizontal-tb) 'identity]
    [(for/or : Boolean ([other : construct (in-list (paragraph-constructs para))])
       (and (eq? (construct-kind other) 'tate-chu-yoko)
            (<= (construct-start other) (construct-start one) (construct-end one) (construct-end other))))
     'identity]
    [else 'rotate-clockwise]))

(: ornament-constructs (-> paragraph (Listof ornament)))
(define (ornament-constructs para)
  (for/list : (Listof ornament) ([one : construct (in-list (paragraph-constructs para))]
                                 [index : Natural (in-naturals)]
                                 #:when (memq (construct-kind one)
                                              '(emphasis-dots script reference-mark)))
    (define payload (construct-payload one))
    (define kind (construct-kind one))
    (define pieces
      (if (annotation-payload? payload)
          (shaped-pieces (annotation-payload-annotation payload) (paragraph-writing-mode para))
          '()))
    (ornament index
              (cond
                [(eq? kind 'emphasis-dots) 'emphasis-dots]
                [(eq? kind 'script) 'script]
                [else 'reference-mark])
              (construct-start one)
              (construct-end one)
              (if (mark-payload? payload) (mark-payload-mark payload) #f)
              (if (eq? kind 'script)
                  (let ([turn (script-transform para one)])
                    (for/list : (Listof ornament-piece) ([part : ornament-piece (in-list pieces)])
                      (struct-copy ornament-piece part [transform turn])))
                  pieces))))

(: plan-ornament (-> ornament (Vectorof ornament-base) (Listof attachment)))
(define (plan-ornament one bases)
  (case (ornament-kind one)
    [(emphasis-dots)
     (for/list : (Listof attachment) ([found : ornament-base (in-vector bases)])
       (define size (ornament-base-size found))
       (define half
         (extent (assert (em-amount 360 (extent-inline size)) exact-positive-integer?)
                 (assert (em-amount 360 (extent-block size)) exact-positive-integer?)))
       (attachment (ornament-index one) (ornament-base-index found) 1 (extent-inline half) 0 0 0 0 half 'identity
                   (ornament-mark one)))]
    [else
     (define anchor (ornament-base-index (vector-ref bases 0)))
     (define span (vector-length bases))
     (define whole
       (for/fold ([sum : Integer 0]) ([found : ornament-piece (in-list (ornament-annotation one))])
         (chk+ sum (ornament-piece-advance found))))
     (let walk : (Listof attachment)
       ([rest : (Listof ornament-piece) (ornament-annotation one)]
        [at : Integer 0]
        [out : (Listof attachment) '()])
       (cond
         [(null? rest) (reverse out)]
         [else
          (define found (car rest))
          (walk (cdr rest)
                (chk+ at (ornament-piece-advance found))
                (cons (attachment (ornament-index one) anchor span whole at
                                  (ornament-piece-start found)
                                  (ornament-piece-end found)
                                  (ornament-piece-advance found)
                                  (ornament-piece-size found)
                                  (ornament-piece-transform found)
                                  #f)
                      out))]))]))
