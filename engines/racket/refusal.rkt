#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require "model.rkt" "classes.rkt")

(provide (struct-out refusal)
         break-inside-construct
         refused-at?
         least-refused-offset
         refuse-construct-breaks
         refuse-composition-limits
         refuse-search-work)

(struct refusal exn:fail ([code : String] [offset : Natural] [end : Natural]) #:transparent)

(define break-inside-construct : String "input.break-inside-construct")

(: strictly-inside? (-> Natural Natural Natural Boolean))
(define (strictly-inside? start end offset)
  (< start offset end))

(: beside-math-token? (-> paragraph Natural Boolean))
(define (beside-math-token? para offset)
  (define clusters (paragraph-clusters para))
  (let walk ([index : Natural 0])
    (and (< index (vector-length clusters))
         (let ([one (vector-ref clusters index)])
           (or (and (or (= (cluster-end one) offset) (= (cluster-start one) offset))
                    (math-token-class (cluster-text para one))
                    #t)
               (walk (add1 index)))))))

(: inside-a-run? (-> construct Natural Boolean))
(define (inside-a-run? one offset)
  (define payload (construct-payload one))
  (unless (ruby-payload? payload)
    (fail-input "internal.construct-payload: ruby has a non-ruby payload"))
  (let walk ([runs : (Listof ruby-run-input) (ruby-payload-runs payload)])
    (and (not (null? runs))
         (or (strictly-inside? (ruby-run-input-base-start (car runs))
                               (ruby-run-input-base-end (car runs))
                               offset)
             (walk (cdr runs))))))

(: row-refuses? (-> paragraph construct Natural Boolean))
(define (row-refuses? para one offset)
  (case (construct-kind one)
    [(tate-chu-yoko script reference-mark jidori) #t]
    [(ruby) (inside-a-run? one offset)]
    [(formula) (not (beside-math-token? para offset))]
    [(emphasis-dots warichu furiwake) #f]
    [else (fail-input "internal.construct-kind: unknown construct")]))

(: refused-at? (-> paragraph Natural Boolean))
(define (refused-at? para offset)
  (let walk ([rest : (Listof construct) (paragraph-constructs para)])
    (and (not (null? rest))
         (or (and (strictly-inside? (construct-start (car rest))
                                    (construct-end (car rest))
                                    offset)
                  (row-refuses? para (car rest) offset))
             (walk (cdr rest))))))

(: least-refused-offset (-> paragraph (Option Natural)))
(define (least-refused-offset para)
  (for/fold ([least : (Option Natural) #f])
            ([one : brk (in-list (paragraph-breaks para))]
             #:when (refused-at? para (brk-offset one)))
    (if least (min least (brk-offset one)) (brk-offset one))))

(: refuse-construct-breaks (-> paragraph Void))
(define (refuse-construct-breaks para)
  (define found (least-refused-offset para))
  (when found
    (raise (refusal break-inside-construct
                    (current-continuation-marks)
                    break-inside-construct
                    found found))))

(: refuse-search-work (-> paragraph Integer Void))
(define (refuse-search-work para amount)
  (when (> amount 8000000)
    (define reason "compose.transition-limit")
    (raise (refusal reason (current-continuation-marks) reason 0 (bytes-length (paragraph-source para))))))

(: refuse-composition-limits (-> paragraph Void))
(define (refuse-composition-limits para)
  (define reason
    (cond [(> (length (paragraph-constructs para)) 4096) "compose.construct-limit"]
          [(> (length (paragraph-tab-stops para)) 4096) "compose.tab-stop-limit"]
          [else #f]))
  (when reason
    (raise (refusal reason (current-continuation-marks) reason
                    0 (bytes-length (paragraph-source para))))))
