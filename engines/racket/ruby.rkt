#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/list
         racket/match
         "arith.rkt"
         "model.rkt"
         "style.rkt"
         "classes.rkt"
         "ruby-rules.rkt"
         "distribute.rkt"
         "spacing.rkt"
         (prefix-in tables: "tables.rkt"))

(provide (struct-out annotation)
         (struct-out run)
         (struct-out ruby)
         (struct-out base)
         ruby-constructs
         ordinary-class
         ruby-class-of
         plan-ruby
         plan-parallel
         character-hang
         space-under
         (struct-out base-plan)
         (struct-out reading-plan)
         (struct-out plan))


(define-type Side (U 'before 'after))
(define-type Span (Pairof Integer Integer))
(define-type NonemptyIntegers (Pairof Integer (Listof Integer)))

(struct annotation ([start : Natural] [end : Natural] [advance : Natural] [size : extent]
                    [class : Integer] [orientation : Transform]) #:transparent)

(struct run ([base-start : Natural] [base-end : Natural] [annotations : (Listof annotation)]) #:transparent)

(struct ruby ([index : Natural]
              [kind : RubyKind]
              [start : Natural]
              [end : Natural]
              [em : extent]
              [runs : (Listof run)])
  #:transparent)

(: ordinary-class (-> Bytes cluster Frame WritingMode Style Integer))
(define (ordinary-class source held default-frame writing-mode style)
  (classify (folded-key (source-slice source (cluster-start held) (cluster-end held)))
            (or (cluster-frame held) default-frame) writing-mode 'text style))

(: ruby-constructs (-> paragraph Style (Listof ruby)))
(define (ruby-constructs para style)
  (for/list : (Listof ruby) ([one : construct (in-list (paragraph-constructs para))]
                             [index : Natural (in-naturals)]
                             #:when (eq? (construct-kind one) 'ruby))
    (define payload (construct-payload one))
    (unless (ruby-payload? payload)
      (fail-input "internal.invalid-ruby-payload"))
    (define shaped (ruby-payload-annotation payload))
    (define annotations : (Listof annotation)
      (for/list : (Listof annotation)
        ([held : cluster (in-vector (shaped-value-clusters shaped))])
        (annotation (cluster-start held)
                    (cluster-end held)
                    (cluster-advance held)
                    (or (cluster-size held) (shaped-value-size shaped))
                    (ordinary-class (shaped-value-source shaped) held (shaped-value-frame shaped)
                                    (paragraph-writing-mode para) style)
                    (annotation-transform (paragraph-writing-mode para)
                                          (or (cluster-frame held) (shaped-value-frame shaped))))))
    (define by-range : (Listof run)
      (for/list : (Listof run) ([found : ruby-run-input (in-list (ruby-payload-runs payload))])
        (run (ruby-run-input-base-start found)
             (ruby-run-input-base-end found)
             (for/list : (Listof annotation)
               ([piece : annotation (in-list annotations)]
                #:when (and (>= (annotation-start piece) (ruby-run-input-annotation-start found))
                            (<= (annotation-end piece) (ruby-run-input-annotation-end found))))
               piece))))
    (ruby index
          (ruby-payload-kind payload)
          (construct-start one)
          (construct-end one)
          (shaped-value-size shaped)
          by-range)))

(: ruby-class-of (-> ruby Integer))
(define (ruby-class-of one)
  (if (eq? (ruby-kind one) 'jukugo) 23 22))


(struct base ([index : Natural] [start : Natural] [advance : Integer]
              [leading-class : Integer] [trailing-class : Integer]) #:transparent)

;;; How far a reading stands past one side of its base once the base has moved, and the em of the ruby character there.
(struct reach ([em : Positive-Integer] [amount : Integer]) #:transparent)

(struct plan ([separations : (HashTable Natural Integer)]
              [tails : (HashTable Natural Integer)]
              [reaches : (HashTable Side reach)]
              [attachments : (Listof attachment)])
  #:transparent)

(struct base-plan plan () #:transparent)
(struct reading-plan plan ([position : (-> Integer (Listof attachment))]) #:transparent)

(: shares (-> Integer (Listof Integer) Style (Listof Integer)))
(define (shares total weights style)
  (define positive (map (lambda ([weight : Integer]) (max 0 weight)) weights))
  (define capacities
    (map (lambda ([weight : Integer]) (if (positive? weight) (max 0 total) 0)) positive))
  (weighted-shares total positive capacities
                   (answer-is? style "adjustment.remainder" "trailing")))

(: distribution-weights (-> (Listof Integer) (Listof Integer) Boolean (Listof Integer)))
(define (distribution-weights leading trailing flush?)
  (define count (length leading))
  (cond
    [(<= count 1) (if flush? (list 0 0) (list 1 1))]
    [else
     (define interior : (Listof Integer)
       (for/list : (Listof Integer) ([before : Integer (in-list trailing)]
                                      [after : Integer (in-list (cdr leading))])
         (if (ruby-solid-boundary before after) 0 (if flush? 1 2))))
     (define edge (if (and flush? (ormap positive? interior)) 0 1))
     (append (list edge) interior (list edge))]))

(: spread
   (-> Integer (Listof Integer) (Listof Integer) Style
       (Values (Listof Integer) (Listof Integer))))
(define (spread total widths weights style)
  (define gaps (shares total weights style))
  (let walk : (Values (Listof Integer) (Listof Integer))
    ([rest : (Listof Integer) widths]
     [open : (Listof Integer) (cdr gaps)]
     [at : Integer (car gaps)]
     [out : (Listof Integer) '()])
    (cond
      [(null? rest) (values (reverse out) gaps)]
      [else
       (walk (cdr rest) (cdr open) (chk+ (chk+ at (car rest)) (car open)) (cons at out))])))


(: run-unit (-> run Positive-Integer))
(define (run-unit piece)
  (for/fold ([widest : Positive-Integer 1]) ([found : annotation (in-list (run-annotations piece))])
    (max widest (extent-inline (annotation-size found)))))

(: character-hang
   (-> Integer (Option String) Side Style Positive-Integer Integer Integer Integer))
(define (character-hang neighbor-class neighbor-script side style unit space width)
  (define chosen (answer style "ruby.overhang_kana"))
  (define over-character (min unit width))
  (cond
    [(= neighbor-class 5) (min unit (chk+ space (em-amount 360 unit)))]
    [(memv neighbor-class '(8 14)) over-character]
    [(= neighbor-class 1) (if (eq? side 'before) over-character (min unit space))]
    [(memv neighbor-class '(2 6 7)) (if (eq? side 'after) over-character (min unit space))]
    [(string=? chosen "any") over-character]
    [(string=? chosen "none") 0]
    [(equal? neighbor-script "Hiragana") over-character]
    [(and (equal? neighbor-script "Katakana") (not (string=? chosen "jis"))) over-character]
    [else 0]))

;;; How much of the space beside a base its reading stands over (§3.3.8, rules 2 and 4).
;;; A reading that may stand over the neighbor itself needs none of the space.
(: space-under (-> Integer Side reach Integer))
(define (space-under neighbor-class side one)
  (cond
    [(= neighbor-class 5) (max 0 (chk- (reach-amount one) (em-amount 360 (reach-em one))))]
    [(memv neighbor-class (if (eq? side 'before) '(2 6 7) '(1))) (reach-amount one)]
    [else 0]))


(: plan-ruby
   (-> ruby (Vectorof base) (-> Positive-Integer Integer) (-> Positive-Integer Integer) Style WritingMode plan))
(define (plan-ruby one bases lead trail style mode)
  (define compound? : Boolean
    (and (eq? (ruby-kind one) 'jukugo)
         (for/or : Boolean ([piece : run (in-list (ruby-runs one))])
           (>= (length (run-annotations piece)) 3))))
  (define group? (eq? (ruby-kind one) 'group))
  (define reading (whole-reading one))
  (define beyond-one-base?
    (and (= (vector-length bases) 1)
         (> (total-of (map annotation-advance reading)) (base-advance (vector-ref bases 0)))))
  (cond
    [(or group? (and compound? (answer-is? style "ruby.jukugo_layout" "group")))
     (if beyond-one-base?
         (plan-per-run one bases lead trail style mode)
         (plan-distributed one bases reading lead trail style
                           (and group? (answer-is? style "ruby.group_distribution" "flush"))))]
    [compound? (plan-compound one bases lead trail style)]
    [else (plan-per-run one bases lead trail style mode)]))

(: whole-reading (-> ruby (Listof annotation)))
(define (whole-reading one)
  (append* (for/list : (Listof (Listof annotation)) ([piece : run (in-list (ruby-runs one))])
             (run-annotations piece))))

(: total-of (-> (Listof Integer) Integer))
(define (total-of widths)
  (for/fold ([sum 0]) ([one (in-list widths)]) (chk+ sum one)))

(: reading-width (-> run Integer))
(define (reading-width piece)
  (total-of
   (for/list : (Listof Integer) ([found : annotation (in-list (run-annotations piece))])
     (annotation-advance found))))

(: plan-parallel (-> ruby (Vectorof base) plan plan))
(define (plan-parallel one bases ordinary)
  (define width
    (for/fold ([sum : Integer 0]) ([b : base (in-vector bases)])
      (chk+ sum (base-advance b))))
  (match (ruby-runs one)
    [(list piece)
     (define excess (chk- (reading-width piece) width))
     (if (positive? excess)
         (plan (ann (make-hash) (HashTable Natural Integer))
               (ann (make-hash) (HashTable Natural Integer))
               (ann (make-hasheq) (HashTable Side reach))
               (place-annotations (ruby-index one) (base-index (vector-ref bases 0))
                                  (- (quotient excess 2)) (run-annotations piece)))
         ordinary)]
    [_ ordinary]))

(: run-bases (-> run (Vectorof base) (Listof base)))
(define (run-bases piece bases)
  (for/list : (Listof base) ([found : base (in-vector bases)]
                             #:when (and (>= (base-start found) (run-base-start piece))
                                         (< (base-start found) (run-base-end piece))))
    found))

(: place-annotations (-> Natural Natural Integer (Listof annotation) (Listof attachment)))
(define (place-annotations ruby-index anchor at readings)
  (cond
    [(null? readings) '()]
    [else
     (define found (car readings))
     (cons (attachment ruby-index anchor 0 0 at
                       (annotation-start found) (annotation-end found)
                       (annotation-advance found) (annotation-size found) (annotation-orientation found) #f)
           (place-annotations ruby-index anchor (chk+ at (annotation-advance found))
                              (cdr readings)))]))


(: plan-per-run
   (-> ruby (Vectorof base) (-> Positive-Integer Integer) (-> Positive-Integer Integer) Style WritingMode plan))
(define (plan-per-run one bases lead trail style mode)
  (define katatsuki? (and (eq? mode 'vertical-rl) (answer-is? style "ruby.alignment" "katatsuki")))
  (define separations : (HashTable Natural Integer) (make-hash))
  (define tails : (HashTable Natural Integer) (make-hash))
  (define reaches : (HashTable Side reach) (make-hasheq))
  (define attachments : (Listof (Listof attachment))
    (for/list : (Listof (Listof attachment))
      ([piece : run (in-list (ruby-runs one))] [rank : Natural (in-naturals)])
      (define here (run-bases piece bases))
      (cond
        [(null? here) '()]
        [else
         (define anchor (base-index (car here)))
         (define width (total-of (map base-advance here)))
         (define reading (reading-width piece))
         (define overflow (max 0 (chk- reading width)))
         (define offset
           (cond
             [(positive? overflow) (- (div-trunc overflow 2))]
             [katatsuki? 0]
             [else (div-trunc (chk- width reading) 2)]))
         (define split (shares overflow (list 1 1) style))
         (define first? (zero? rank))
         (define last? (= rank (sub1 (length (ruby-runs one)))))
         (define unit (run-unit piece))
         (define before (max 0 (chk- (first split) (if first? (lead unit) 0))))
         (define after (max 0 (chk- (second split) (if last? (trail unit) 0))))
         (when first? (hash-set! reaches 'before (reach unit (chk- (first split) before))))
         (when last? (hash-set! reaches 'after (reach unit (chk- (second split) after))))
         (when (positive? before)
           (hash-update! separations anchor
                         (lambda ([found : Integer]) (max found before))
                         (lambda () 0)))
         (when (positive? after)
           (hash-update! tails
                         (base-index (last here))
                         (lambda ([found : Integer]) (max found after))
                         (lambda () 0)))
         (place-annotations (ruby-index one) anchor offset (run-annotations piece))])))
  (plan separations tails reaches (append* attachments)))


(: plan-distributed
   (-> ruby (Vectorof base) (Listof annotation)
       (-> Positive-Integer Integer) (-> Positive-Integer Integer) Style Boolean plan))
(define (plan-distributed one bases readings lead trail style flush?)
  (define widths : (Listof Integer)
    (for/list : (Listof Integer) ([found : annotation (in-list readings)])
      (annotation-advance found)))
  (define reading (total-of widths))
  (define base-widths : (Listof Integer)
    (for/list : (Listof Integer) ([found : base (in-vector bases)]) (base-advance found)))
  (define width (total-of base-widths))
  (define anchor (base-index (vector-ref bases 0)))
  (define reading-classes (map annotation-class readings))
  (define leading-classes
    (for/list : (Listof Integer) ([found : base (in-vector bases)]) (base-leading-class found)))
  (define trailing-classes
    (for/list : (Listof Integer) ([found : base (in-vector bases)]) (base-trailing-class found)))
  (cond
    [(<= reading width)
     (define (position [extra : Integer]) : (Listof attachment)
       (define-values (offsets _gaps)
         (spread (chk+ (chk- width reading) extra) widths
                 (distribution-weights reading-classes reading-classes flush?) style))
       (for/list : (Listof attachment)
         ([found : annotation (in-list readings)] [at : Integer (in-list offsets)])
         (attachment (ruby-index one) anchor 0 0 at
                     (annotation-start found) (annotation-end found)
                     (annotation-advance found) (annotation-size found) (annotation-orientation found) #f)))
     (reading-plan (ann (make-hash) (HashTable Natural Integer))
                   (ann (make-hash) (HashTable Natural Integer))
                   (ann (make-hasheq) (HashTable Side reach))
                   (position 0) position)]
    [else
     (define-values (offsets gaps)
       (spread (chk- reading width) base-widths
               (distribution-weights leading-classes trailing-classes flush?) style))
     (define solid?
       (and (> (vector-length bases) 1)
            (for/and : Boolean ([before : Integer (in-list trailing-classes)]
                                  [after : Integer (in-list (cdr leading-classes))])
              (ruby-solid-boundary before after))))
     (define unit
       (for/fold ([widest : Positive-Integer 1]) ([found : annotation (in-list readings)])
         (max widest (extent-inline (annotation-size found)))))
     (define separations : (HashTable Natural Integer) (make-hash))
     (define tails : (HashTable Natural Integer) (make-hash))
     (for ([found (in-vector bases)] [gap (in-list gaps)] [rank : Natural (in-naturals)])
       (define amount (max 0 (chk- gap (if (and solid? (zero? rank)) (lead unit) 0))))
       (when (positive? amount)
         (hash-set! separations (base-index found) amount)))
     (define final (max 0 (chk- (last gaps) (if solid? (trail unit) 0))))
     (when (positive? final)
       (hash-set! tails (base-index (vector-ref bases (sub1 (vector-length bases)))) final))
     (define reaches : (HashTable Side reach) (make-hasheq))
     (when solid?
       (hash-set! reaches 'before (reach unit (min (car gaps) (lead unit))))
       (hash-set! reaches 'after (reach unit (min (last gaps) (trail unit)))))
     (define marks (place-annotations (ruby-index one) anchor (- (car gaps)) readings))
     (if solid?
         (plan separations tails reaches marks)
         (base-plan separations tails reaches marks))]))



(: run-extents (-> (Listof Integer) NonemptyIntegers (Listof Span)))
(define (run-extents widths gaps)
  (let walk : (Listof Span) ([rest : (Listof Integer) widths]
                             [open : (Listof Integer) (cdr gaps)]
                             [at : Integer 0]
                             [out : (Listof Span) '()])
    (cond
      [(and (null? rest) (null? open)) (reverse out)]
      [(and (pair? rest) (pair? open))
       (define end (chk+ at (car rest)))
       (walk (cdr rest) (cdr open) (chk+ end (car open)) (cons (cons at end) out))]
      [else (fail-input "internal.mismatched-ruby-runs")])))

(: run-limits
   (-> (Listof Span)
       (Listof Positive-Integer)
       (-> Positive-Integer Integer)
       (-> Positive-Integer Integer)
       NonemptyIntegers
       (Listof Span)))
(define (run-limits extents units lead trail gaps)
  (let walk : (Listof Span) ([remaining : (Listof Span) extents]
                             [remaining-units : (Listof Positive-Integer) units]
                             [previous : (Option Span) #f])
    (cond
      [(and (null? remaining) (null? remaining-units)) '()]
      [(and (pair? remaining) (pair? remaining-units))
       (define here (car remaining))
       (define unit (car remaining-units))
       (define back
         (if previous
             (chk- (cdr previous) unit)
             (chk- (- (car gaps)) (lead unit))))
       (define forward
         (if (pair? (cdr remaining))
             (chk+ (car (car (cdr remaining))) unit)
             (chk+ (chk+ (cdr here) (last gaps)) (trail unit))))
       (cons (cons back forward)
             (walk (cdr remaining) (cdr remaining-units) here))]
      [else (fail-input "internal.mismatched-ruby-runs")])))

(: compound-fits? (-> (Listof Integer) (Listof Span) Boolean))
(define (compound-fits? readings limits)
  (let walk : Boolean ([rest : (Listof Integer) readings]
                       [here : (Listof Span) limits]
                       [at : (Option Integer) #f])
    (cond
      [(and (null? rest) (null? here)) #t]
      [(and (pair? rest) (pair? here))
       (define bound (car here))
       (define lower (if at (max (car bound) at) (car bound)))
       (define end (chk+ lower (car rest)))
       (and (<= end (cdr bound)) (walk (cdr rest) (cdr here) end))]
      [else (fail-input "internal.mismatched-ruby-runs")])))

(: split-gap (-> Integer Boolean Span))
(define (split-gap amount trailing?)
  (match (positional-shares amount (list 1 1) trailing?)
    [(list before after) (cons before after)]
    [_ (fail-input "internal.invalid-distribution")]))

(: compound-gaps (-> Integer (Listof Integer) Style NonemptyIntegers))
(define (compound-gaps total asking style)
  (define trailing? (answer-is? style "adjustment.remainder" "trailing"))
  (define halves : (Listof Span)
    (map (lambda ([amount : Integer]) (split-gap amount trailing?))
         (positional-shares total asking trailing?)))
  (cond
    [(null? halves) (list 0)]
    [else
     (cons (car (car halves))
           (let walk : (Listof Integer) ([previous : Span (car halves)]
                                         [remaining : (Listof Span) (cdr halves)])
             (cond
               [(null? remaining) (list (cdr previous))]
               [else
                (define here (car remaining))
                (cons (chk+ (cdr previous) (car here))
                      (walk here (cdr remaining)))])))]))

(: least-total
   (-> (Listof Integer)
       (Listof Integer)
       (Listof Integer)
       (Listof Positive-Integer)
       (-> Positive-Integer Integer)
       (-> Positive-Integer Integer)
       Style
       Integer))
(define (least-total readings widths asking units lead trail style)
  (: fits? (-> Integer Boolean))
  (define (fits? total)
    (define gaps (compound-gaps total asking style))
    (define extents (run-extents widths gaps))
    (compound-fits? readings (run-limits extents units lead trail gaps)))
  (define ceiling (chk+ (total-of readings) (total-of widths)))
  (cond
    [(fits? 0) 0]
    [(not (fits? ceiling)) ceiling]
    [else
     (let bisect : Integer ([low : Integer 0] [high : Integer ceiling])
       (cond
         [(>= (add1 low) high) high]
         [else
          (define middle (div-trunc (chk+ low high) 2))
          (if (fits? middle) (bisect low middle) (bisect middle high))]))]))

(: plan-compound
   (-> ruby (Vectorof base) (-> Positive-Integer Integer) (-> Positive-Integer Integer) Style plan))
(define (plan-compound one bases lead trail style)
  (define runs (ruby-runs one))
  (define units : (Listof Positive-Integer)
    (for/list : (Listof Positive-Integer) ([piece : run (in-list runs)]) (run-unit piece)))
  (define readings : (Listof Integer)
    (for/list : (Listof Integer) ([piece : run (in-list runs)]) (reading-width piece)))
  (define widths : (Listof Integer)
    (for/list : (Listof Integer) ([piece : run (in-list runs)])
      (total-of (map base-advance (run-bases piece bases)))))
  (define asking : (Listof Integer)
    (for/list : (Listof Integer) ([piece : run (in-list runs)]
                                  [one-reading : Integer (in-list readings)])
      (if (> (length (run-annotations piece)) 2) one-reading 0)))
  (define total (least-total readings widths asking units lead trail style))
  (define gaps (compound-gaps total asking style))
  (define extents (run-extents widths gaps))
  (define limits (run-limits extents units lead trail gaps))
  (define latest : (Listof Integer)
    (let walk : (Listof Integer)
      ([remaining-readings : (Listof Integer) (reverse readings)]
       [remaining-limits : (Listof Span) (reverse limits)]
       [ahead : (Option Integer) #f]
       [out : (Listof Integer) '()])
      (cond
        [(and (null? remaining-readings) (null? remaining-limits)) out]
        [(and (pair? remaining-readings) (pair? remaining-limits))
         (define width (car remaining-readings))
         (define forward (cdr (car remaining-limits)))
         (define here
           (if ahead (min (chk- forward width) (chk- ahead width)) (chk- forward width)))
         (walk (cdr remaining-readings) (cdr remaining-limits) here (cons here out))]
        [else (fail-input "internal.mismatched-ruby-runs")])))
  (define natural : (Listof Integer)
    (for/list : (Listof Integer)
      ([one-reading : Integer (in-list readings)] [one-width : Integer (in-list widths)]
       [here : Span (in-list extents)] [bound : Span (in-list limits)])
      (define over (max 0 (chk- one-reading one-width)))
      (define ahead (max 0 (chk- (cdr bound) (cdr here))))
      (chk- (car here) (max 0 (chk- over ahead)))))
  (define places : (Listof Integer)
    (let walk : (Listof Integer)
      ([remaining-readings : (Listof Integer) readings]
       [remaining-natural : (Listof Integer) natural]
       [remaining-latest : (Listof Integer) latest]
       [remaining-limits : (Listof Span) limits]
       [after : (Option Integer) #f]
       [out : (Listof Integer) '()])
      (cond
        [(and (null? remaining-readings)
              (null? remaining-natural)
              (null? remaining-latest)
              (null? remaining-limits))
         (reverse out)]
        [(and (pair? remaining-readings)
              (pair? remaining-natural)
              (pair? remaining-latest)
              (pair? remaining-limits))
         (define width (car remaining-readings))
         (define want (car remaining-natural))
         (define furthest (car remaining-latest))
         (define back (car (car remaining-limits)))
         (define at (min furthest (max want back (or after want))))
         (walk (cdr remaining-readings)
               (cdr remaining-natural)
               (cdr remaining-latest)
               (cdr remaining-limits)
               (chk+ at width)
               (cons at out))]
        [else (fail-input "internal.mismatched-ruby-runs")])))
  (define separations : (HashTable Natural Integer) (make-hash))
  (define tails : (HashTable Natural Integer) (make-hash))
  (for ([piece (in-list runs)] [amount (in-list gaps)])
    (define here (run-bases piece bases))
    (when (and (pair? here) (positive? amount))
      (hash-set! separations (base-index (car here)) amount)))
  (define final (last gaps))
  (when (positive? final)
    (hash-set! tails (base-index (vector-ref bases (sub1 (vector-length bases)))) final))
  (define anchor (base-index (vector-ref bases 0)))
  (define reaches : (HashTable Side reach) (make-hasheq))
  (hash-set! reaches 'before
             (reach (first units) (max 0 (chk- (- (car gaps)) (first places)))))
  (hash-set! reaches 'after
             (reach (last units)
                    (max 0 (chk- (chk+ (last places) (last readings))
                                 (chk+ (cdr (last extents)) (last gaps))))))
  (plan separations tails reaches
        (append*
         (for/list : (Listof (Listof attachment))
           ([piece : run (in-list runs)] [at : Integer (in-list places)])
           (place-annotations (ruby-index one) anchor at (run-annotations piece))))))
