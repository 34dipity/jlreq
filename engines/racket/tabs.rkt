#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require racket/list
         "arith.rkt"
         "model.rkt"
         "spacing.rkt"
         "character-tabs.rkt")

(provide tab-sign?
         line-tab-cluster?
         line-tab-sign?
         validate-tabs
         stops-in-order
         (struct-out tab-span)
         tab-target)

(define tab-character #\tab)

(struct tab-span ([advance : Integer] [text : String]) #:transparent)

(: contains-character? (-> String Char Boolean))
(define (contains-character? text wanted)
  (let walk ([index : Natural 0])
    (and (< index (string-length text))
         (or (char=? (string-ref text index) wanted) (walk (add1 index))))))

(: tab-range? (-> paragraph Natural Natural Boolean))
(define (tab-range? para start end)
  (define text (source-slice (paragraph-source para) start end))
  (and (= (string-length text) 1) (char=? (string-ref text 0) tab-character)))

(: tab-sign? (-> paragraph item Boolean))
(define (tab-sign? para one)
  (tab-range? para (item-start one) (item-end one)))

(: line-tab-range? (-> paragraph Natural Natural Boolean))
(define (line-tab-range? para start end)
  (and (tab-range? para start end)
       (not
        (for/or : Boolean ([each : construct (in-list (paragraph-constructs para))])
          (define stacked?
            (or (and (memq (construct-kind each) '(warichu furiwake)) #t)
                (and (eq? (construct-kind each) 'tate-chu-yoko)
                     (eq? (paragraph-writing-mode para) 'vertical-rl))))
          (and stacked?
               (>= start (construct-start each))
               (<= end (construct-end each)))))))

(: line-tab-cluster? (-> paragraph cluster Boolean))
(define (line-tab-cluster? para one)
  (line-tab-range? para (cluster-start one) (cluster-end one)))

(: line-tab-sign? (-> paragraph item Boolean))
(define (line-tab-sign? para one)
  (line-tab-range? para (item-start one) (item-end one)))

(: stops-in-order (-> paragraph (Listof tab-stop)))
(define (stops-in-order para)
  (sort (paragraph-tab-stops para)
        (lambda ([left : tab-stop] [right : tab-stop])
          (< (tab-stop-position left) (tab-stop-position right)))))

(: validate-tabs (-> paragraph (Vectorof item) Void))
(define (validate-tabs para items)
  (define measure (paragraph-line-extent para))
  (let validate ([rest : (Listof tab-stop) (stops-in-order para)]
                 [previous : (Option Positive-Integer) #f])
    (unless (null? rest)
      (define position (tab-stop-position (car rest)))
      (unless (< position measure)
        (fail-input "input.tab-stop-outside-line: a tab stop at ~a is not inside a line of ~a"
                    position
                    measure))
      (when (equal? previous position)
        (fail-input "input.duplicate-tab-stop: two tab stops are stated at ~a" position))
      (validate (cdr rest) position)))
  (define stops (length (paragraph-tab-stops para)))
  (define mandatory : (Listof Natural)
    (for/list : (Listof Natural) ([one : brk (in-list (paragraph-breaks para))]
                                  #:when (eq? (brk-kind one) 'mandatory))
      (brk-offset one)))
  (let count ([index : Natural 0] [signs : Natural 0])
    (cond
      [(>= index (vector-length items))
       (unless (<= signs stops)
         (fail-input "input.tab-count: a stretch of the paragraph holds ~a tab sign(s) and the request states ~a tab stop(s)"
                     signs stops))]
      [else
       (define one (vector-ref items index))
       (define cut? (and (memv (item-start one) mandatory) #t))
       (when cut?
         (unless (<= signs stops)
           (fail-input "input.tab-count: a stretch of the paragraph holds ~a tab sign(s) and the request states ~a tab stop(s)"
                       signs stops)))
       (count (add1 index)
              (+ (if cut? 0 signs) (if (line-tab-sign? para one) 1 0)))])))

(: tab-target (-> tab-stop (Listof tab-span) Integer))
(define (tab-target stop widths)
  (define position (tab-stop-position stop))
  (define whole
    (for/fold ([sum : Integer 0]) ([one : tab-span (in-list widths)])
      (chk+ sum (tab-span-advance one))))
  (case (tab-stop-alignment stop)
    [(start) position]
    [(end) (chk- position whole)]
    [(center) (chk- position (div-trunc whole 2))]
    [(character)
     (define wanted (tab-stop-character stop))
     (unless wanted
       (fail-input "input.tab-stop-character: a character-aligned tab stop has no character"))
     (define offset : (Option Integer)
       (let: walk : (Option Integer) ([rest : (Listof tab-span) widths] [at : Integer 0])
         (cond
           [(null? rest) #f]
           [(contains-character? (tab-span-text (car rest)) wanted) at]
           [else (walk (cdr rest) (chk+ at (tab-span-advance (car rest))))])))
     (chk- position (character-tab-offset offset whole))]
    [else position]))
