#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/list
         (prefix-in tables: "tables.rkt")
         "classes.rkt"
         "style.rkt"
         "model.rkt"
         "arith.rkt")

(provide Transform
         ItemKind
         (struct-out group)
         (struct-out warichu-context)
         (struct-out formula-context)
         (struct-out item)
         (struct-out piece)
         (struct-out attachment)
         (struct-out contribution)
         boundary-contributions
         head-contributions
         end-contributions
         total-of
         prohibited?
         stated-cell
         same-line-context?
         item-em
         em-amount
         trailing-edge)

(define-type Transform (U 'identity 'rotate-clockwise 'tate-chu-yoko))
(define-type ItemKind (U 'cluster 'tab 'tate-chu-yoko 'furiwake))
(define-type Owner (U 'before 'after))
(struct group ([kind : (U 'ruby 'ornament)] [index : Natural] [part : (Option Natural)]) #:transparent)
(struct formula-context ([display? : Boolean]) #:transparent)
(struct warichu-context ([index : Natural] [text? : Boolean] [last? : Boolean] [first? : Boolean]
                        [formula : (Option formula-context)])
  #:transparent)
(define-type ItemStructure (U warichu-context formula-context))

;;; `held-before` and `held-after` state how much of the space on each side the item's reading stands over, which a reduction leaves.
(struct item ([index : Natural]
              [start : Natural]
              [end : Natural]
              [advance : Integer]
              [size : extent]
              [frame : Frame]
              [role : (Option Role)]
              [class : Integer]
              [transform : Transform]
              [kind : ItemKind]
              [members : (Listof piece)]
              [complex : (Option group)]
              [separation : Integer]
              [tail : Integer]
              [held-before : Integer]
              [held-after : Integer]
              [attachments : (Listof attachment)]
              [structure : (Option ItemStructure)]
              [trailing : (Option item)])
  #:transparent)

(struct piece ([index : Natural]
               [start : Natural]
               [end : Natural]
               [advance : Integer]
               [size : extent]
               [frame : Frame]
               [transform : Transform]
               [inline : Integer]
               [block : Integer]
               [writing-mode : WritingMode])
  #:transparent)

(struct attachment ([construct : Natural]
                    [anchor : Natural]
                    [span : Natural]
                    [whole : Integer]
                    [offset : Integer]
                    [start : Natural]
                    [end : Natural]
                    [advance : Integer]
                    [size : extent]
                    [transform : Transform]
                    [symbol : (Option Char)])
  #:transparent)

(struct contribution ([amount : Integer]
                      [owner : Owner]
                      [hang? : Boolean]
                      [units : Integer]
                      [em : Positive-Integer])
  #:transparent)

(: item-em (-> item Positive-Integer))
(define (item-em one)
  (extent-inline (item-size one)))

(: trailing-edge (-> item item))
(define (trailing-edge one)
  (or (item-trailing one) one))

(: em-amount (-> Integer Positive-Integer Integer))
(define (em-amount units em)
  (div-ceil (chk* units em) tables:unit-per-em))


(: table1 tables:matrix)
(define table1 (tables:matrix-of 1))

(: prohibited? (-> Integer Integer Boolean))
(define (prohibited? before after)
  (eq? (tables:cell-at table1 before after) 'prohibited))

(: cell-contributions
   (-> Integer Integer (Option Positive-Integer) (Option Positive-Integer) (Listof contribution)))
(define (cell-contributions before after before-em after-em)
  (define found (tables:cell-at table1 before after))
  (cond
    [(tables:spacing? found)
     (for/list : (Listof contribution) ([one : tables:term (in-list (tables:spacing-terms found))])
       (define owner (tables:term-side one))
       (define em (if (eq? owner 'before) before-em after-em))
       (unless em
         (fail-input "Table 1 states a `~a` term at a line edge" owner))
       (contribution (em-amount (tables:term-amount one) em) owner (tables:term-hang? one)
                     (tables:term-amount one) em))]
    [else '()]))


(: withdraws-own-space? (-> item WritingMode Boolean))
(define (withdraws-own-space? one writing-mode)
  (define value (item-class one))
  (define role (item-role one))
  (or (middle-dot-in-construct? value role)
      (and (eq? writing-mode 'vertical-rl)
           (or (and (= value 5) (eq? role 'decimal-point))
               (and (= value 7) (eq? role 'digit-group-separator))))))

(: structure-edge? (-> item Boolean Boolean))
(define (structure-edge? one last?)
  (let ([found (item-structure one)])
    (and (warichu-context? found)
         (not (warichu-context-text? found))
         (if last? (warichu-context-last? found) (warichu-context-first? found)))))

(: ends-structure? (-> item Boolean))
(define (ends-structure? one) (structure-edge? one #t))
(: starts-structure? (-> item Boolean))
(define (starts-structure? one) (structure-edge? one #f))

(: without (-> (Listof contribution) Owner (Listof contribution)))
(define (without terms owner)
  (filter (lambda ([one : contribution]) (not (eq? (contribution-owner one) owner))) terms))


(: tab? (-> item Boolean))
(define (tab? one)
  (eq? (item-kind one) 'tab))

(: stated-cell (-> item item Integer))
(define (stated-cell before after)
  (total-of (cell-contributions (item-class before) (item-class after)
                                (item-em before) (item-em after))))

(: boundary-contributions (->* (item item WritingMode Style) (Boolean) (Listof contribution)))
(define (boundary-contributions before after writing-mode style [literal? #f])
  (define stated
    (cond
      [(or (tab? before) (tab? after)) '()]
      [(and (= (item-class before) 7) (= (item-class after) 5)
            (answer-is? style "adjustment.reduction_table" "table-4"))
       (without (table-one-terms before after) 'before)]
      [literal?
       (cell-contributions (item-class before) (item-class after) (item-em before) (item-em after))]
      [else (or (formula-terms before after) (table-one-terms before after))]))
  (define withdrawn
    (let* ([step-one (if (withdraws-own-space? before writing-mode) (without stated 'before) stated)]
           [step-two (if (withdraws-own-space? after writing-mode) (without step-one 'after) step-one)]
           [step-three (if (ends-structure? before) (without step-two 'before) step-two)]
           [step-four (if (starts-structure? after) (without step-three 'after) step-three)])
      step-four))
  (or (and (not literal?) (sentence-terminator-override before after))
      (append withdrawn (sentence-medial-terms before after style))))

(: formula-terms (-> item item (Option (Listof contribution))))
(define (formula-terms before after)
  (: math? (-> item Boolean))
  (define (math? one) (and (memv (item-class one) '(17 18)) #t))
  (: beside? (-> item Boolean))
  (define (beside? one) (and (memv (item-class one) '(21 24 27)) #t))
  (: display? (-> item Boolean))
  (define (display? one)
    (define found (item-structure one))
    (define formula (if (warichu-context? found) (warichu-context-formula found) found))
    (and formula (formula-context-display? formula)))
  (cond
    [(and (math? before) (beside? after))
     (if (and (display? before) (eqv? (item-class before) 17))
         (list (contribution (em-amount 180 (item-em before)) 'before #f 180 (item-em before)))
         '())]
    [(and (beside? before) (math? after))
     (if (and (display? after) (eqv? (item-class after) 17))
         (list (contribution (em-amount 180 (item-em after)) 'after #f 180 (item-em after)))
         '())]
    [(or (math? before) (math? after)) '()]
    [else #f]))

(: table-one-terms (-> item item (Listof contribution)))
(define (table-one-terms before after)
  (define stated
    (cell-contributions (item-class before) (item-class after) (item-em before) (item-em after)))
  (define run-before? (= (item-class before) 30))
  (define run-after? (= (item-class after) 30))
  (cond
    [(and (not run-before?) (not run-after?)) stated]
    [(and run-before? (= (item-class after) 1)) stated]
    [(and run-after? (memv (item-class before) '(2 6 7))) stated]
    [else '()]))

(: stacked-context (-> item (Option Natural)))
(define (stacked-context one)
  (let ([found (item-structure one)])
    (and (warichu-context? found) (warichu-context-index found))))

(: same-line-context? (-> item item Boolean))
(define (same-line-context? before after)
  (and (not (eq? (item-kind before) 'furiwake))
       (not (eq? (item-kind after) 'furiwake))
       (equal? (stacked-context before) (stacked-context after))))

(: sentence-terminator-override (-> item item (Option (Listof contribution))))
(define (sentence-terminator-override before after)
  (cond
    [(not (and (= (item-class before) 4)
               (eq? (item-role before) 'sentence-terminator)
               (same-line-context? before after)))
     #f]
    [(memv (item-class after) '(2 14)) '()]
    [else (list (contribution (em-amount tables:unit-per-em (item-em before)) 'before #f tables:unit-per-em
                             (item-em before)))]))

(: sentence-medial-terms (-> item item Style (Listof contribution)))
(define (sentence-medial-terms before after style)
  (cond
    [(not (answer-is? style "spacing.sentence_medial_dividing_mark" "quarter-em")) '()]
    [(not (null? (cell-contributions (item-class before) (item-class after) (item-em before) (item-em after))))
     '()]
    [(and (= (item-class after) 4) (eq? (item-role after) 'sentence-medial))
     (list (contribution (em-amount 180 (item-em after)) 'after #f 180 (item-em after)))]
    [(and (= (item-class before) 4) (eq? (item-role before) 'sentence-medial))
     (list (contribution (em-amount 180 (item-em before)) 'before #f 180 (item-em before)))]
    [else '()]))

(: head-contributions (-> item Style Boolean Integer WritingMode (Listof contribution)))
(define (head-contributions first-item style first-line? indent writing-mode)
  (define pattern (answer style "spacing.line_head_opening_bracket"))
  (define stated
    (if (withdraws-own-space? first-item writing-mode)
        (without (cell-contributions line-edge (item-class first-item) #f (item-em first-item)) 'after)
        (cell-contributions line-edge (item-class first-item) #f (item-em first-item))))
  (cond
    [(not (= (item-class first-item) 1)) stated]
    [(string=? pattern "pattern-2")
     (list (contribution (line-head-half-em first-item) 'after #f 360 (item-em first-item)))]
    [(and (string=? pattern "pattern-3") first-line?)
     (list (contribution (chk- (max 0 (chk- indent (line-head-half-em first-item))) indent)
                         'after #f (- 360) (item-em first-item)))]
    [else stated]))

(: line-head-half-em (-> item Integer))
(define (line-head-half-em first-item)
  (em-amount 360 (item-em first-item)))

(: end-contributions (->* (item Style WritingMode) ((Option item)) (Listof contribution)))
(define (end-contributions last-item style writing-mode [next #f])
  (define stated
    (cond
      [(and next (= (item-class last-item) 30) (= (item-class next) 1))
       (cell-contributions 30 1 (item-em last-item) (item-em next))]
      [(withdraws-own-space? last-item writing-mode)
       (without (cell-contributions (item-class last-item) line-edge (item-em last-item) #f) 'before)]
      [else (cell-contributions (item-class last-item) line-edge (item-em last-item) #f)]))
  (cond
    [(and (= (item-class last-item) 2)
          (answer-is? style "spacing.line_end_punctuation" "solid"))
     '()]
    [(and (= (item-class last-item) 5)
          (answer-is? style "adjustment.reduction_table" "table-4"))
     '()]
    [(and (= (item-class last-item) 7)
          (answer-is? style "spacing.line_end_full_stop_comma" "jis"))
     '()]
    [else stated]))

(: total-of (-> (Listof contribution) Integer))
(define (total-of terms)
  (for/fold ([sum 0]) ([one (in-list terms)]) (chk+ sum (contribution-amount one))))
