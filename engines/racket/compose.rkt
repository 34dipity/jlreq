#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/list
         racket/vector
         (prefix-in tables: "tables.rkt")
         "arith.rkt"
         "cost.rkt"
         "model.rkt"
         "style.rkt"
         "classes.rkt"
         "spacing.rkt"
         "kinsoku.rkt"
         "adjust.rkt"
         "distribute.rkt"
         "ruby.rkt"
         "ornament.rkt"
         "structure.rkt"
         "jidori-tabs.rkt"
         "character-tabs.rkt"
         "annotation-order.rkt"
         "tabs.rkt"
         "refusal.rkt")

(provide compose
         page-source
         check-page-tabs
         prepare-page-source
         compose-pages
         heading-origin
         inline-frame
         endnote-gap
         endnote-slots
         interlinear-before
         reserved-depth
         (struct-out marked-line)
         (struct-out table-part)
         (struct-out placed-picture)
         (struct-out page-cut)
         (struct-out paginated)
         Diagnostic
         (struct-out frame-advance-diagnostic)
         (struct-out overfull-diagnostic)
         (struct-out widow-diagnostic)
         (struct-out placed)
         (struct-out attached)
         (struct-out line)
         (struct-out trimmed))

(struct frame-advance-diagnostic ([start : Natural] [end : Natural]) #:transparent)
(struct overfull-diagnostic ([start : Natural] [end : Natural]) #:transparent)
(struct widow-diagnostic ([start : Natural] [end : Natural]) #:transparent)
(define-type Diagnostic (U frame-advance-diagnostic overfull-diagnostic widow-diagnostic))
(define-type Items (Vectorof item))
(define-type IntVector (Vectorof Integer))
(define-type ContributionVector (Vectorof (Listof contribution)))

(: pair-contributions (->* (paragraph Style item item) (Boolean) (Listof contribution)))
(define (pair-contributions para style before after [literal? #f])
  (boundary-contributions before (spacing-after para style (item-class before) after)
                          (paragraph-writing-mode para) style literal?))
(define-type BreakRange (Pairof Natural Natural))
(define-type BreakRanges (Listof BreakRange))
(define-type BreakMap (HashTable Natural BreakKind))
(define-type ClusterCount (-> Natural Natural Natural))
(define-type Side (U 'before 'after))
(define-type Where (U 'advance 'gap))
(struct jidori-floor ([low : Natural] [high : Natural] [extent : Integer] [tab : Natural])
  #:transparent)
(define-type IndexPair (Pairof Natural Natural))
(struct trim-weights ([before : Integer] [after : Integer]) #:transparent)
(struct trim-part ([side : Side] [amount : Integer]) #:transparent)
(struct trim-record ([start : Natural] [sides : (Listof trim-part)]) #:transparent)
(struct source-range ([start : Natural] [end : Natural]) #:transparent)
(struct ruby-mark ([construct : ruby] [part : Natural]) #:transparent)
(struct block-range ([lower : Integer] [upper : Integer]) #:transparent)
(define-type TrimCollector (HashTable Natural trim-record))
(define-type ContradictionCollector (HashTable Natural source-range))

(struct placed ([index : Natural]
                [start : Natural]
                [end : Natural]
                [inline : Integer]
                [block : Integer]
                [advance : Integer]
                [size : extent]
                [frame : Frame]
                [writing-mode : WritingMode]
                [transform : Transform])
  #:transparent)

(struct attached ([construct : Natural]
                  [start : Natural]
                  [end : Natural]
                  [inline : Integer]
                  [block : Integer]
                  [advance : Integer]
                  [size : extent]
                  [writing-mode : WritingMode]
                  [transform : Transform]
                  [symbol : (Option Char)])
  #:transparent)

(struct trimmed ([cluster : Natural] [amount : Integer] [before? : Boolean] [rule : String])
  #:transparent)

(struct line ([start : Natural]
              [end : Natural]
              [inline-origin : Integer]
              [block-origin : Integer]
              [inline-extent : Integer]
              [block-extent : Integer]
              [clusters : (Listof placed)]
              [attachments : (Listof attached)]
              [trims : (Listof trimmed)])
  #:transparent)


(: transform-of (-> paragraph cluster Transform))
(define (transform-of para one)
  (cond
    [(not (eq? (paragraph-writing-mode para) 'vertical-rl)) 'identity]
    [(or (eq? (cluster-frame-of para one) 'proportional)
         (for/or : Boolean ([owner : construct (in-list (paragraph-constructs para))])
           (and (eq? (construct-kind owner) 'script)
                (<= (construct-start owner) (cluster-start one) (cluster-end one) (construct-end owner)))))
     'rotate-clockwise]
    [else 'identity]))

(: piece-of
   (->* (paragraph cluster Natural Transform WritingMode)
        (Integer Integer (Option Integer))
        piece))
(define (piece-of para one index transform writing-mode [inline 0] [block 0] [advance #f])
  (piece index
         (cluster-start one)
         (cluster-end one)
         (or advance (cluster-advance one))
         (cluster-size-of para one)
         (cluster-frame-of para one)
         transform
         inline
         block
         writing-mode))

(: full-em-trim-weights (-> Integer Frame (Option trim-weights)))
(define (full-em-trim-weights class frame)
  (and (eq? frame 'full-em)
       (case class
         [(1) (trim-weights 1 0)]
         [(2 6 7) (trim-weights 0 1)]
         [(5) (trim-weights 1 1)]
         [else #f])))

(: frame-trim-total (-> Integer Frame extent Integer Integer))
(define (frame-trim-total class frame size advance)
  (for/fold ([sum : Integer 0])
            ([part : trim-part (in-list (frame-trim class frame size advance))])
    (+ sum (trim-part-amount part))))

(: frame-trim (-> Integer Frame extent Integer (Listof trim-part)))
(define (frame-trim class frame size advance)
  (define weights (full-em-trim-weights class frame))
  (cond
    [(not weights) '()]
    [else
     (define surplus (- advance (frame-half-em size)))
     (cond
       [(not (positive? surplus)) '()]
       [else
        (define weight (+ (trim-weights-before weights) (trim-weights-after weights)))
        (define each (quotient surplus weight))
        (define leading (* each (trim-weights-before weights)))
        (list (trim-part 'before leading) (trim-part 'after (- surplus leading)))])]))

;;; The half em §3.1.2 calls the intrinsic width of a character of inline size `size` on the full-em frame: ⌈E / 2⌉ for an em of E, rounded up as every amount in ems is (docs/decisions/integer-contract-edges.md).
;;; What is left of the advance past it is the surplus `frame-trim` splits, the odd unit of a middle dot's after it.
(: frame-half-em (-> extent Integer))
(define (frame-half-em size)
  (em-amount 360 (extent-inline size)))

;;; Whether a cluster's full-em frame contradicts its advance: a class §3.1.2 names, on the full-em frame, with an advance at most its half em, which holds none of the space the frame says is inside it (docs/decisions/frame-normalization.md).
;;; Such a cluster keeps its whole advance, `frame-trim` takes nothing from it, and the line reports it as `layout.frame-contradicts-advance`.
(: frame-contradicts? (-> Integer Frame extent Integer Boolean))
(define (frame-contradicts? class frame size advance)
  (and (full-em-trim-weights class frame) (<= advance (frame-half-em size)) #t))

(: line-trims-of (-> Natural Natural (Listof trimmed)))
(define (line-trims-of from to)
  (define collector (current-trims))
  (cond
    [(not collector) '()]
    [else
     (for*/list : (Listof trimmed)
       ([at : Natural (in-list (sort (hash-keys collector) <))]
        #:do [(define held : trim-record (hash-ref collector at))]
        #:when (and (>= (trim-record-start held) from) (< (trim-record-start held) to))
        [part : trim-part (in-list (trim-record-sides held))]
        #:when (positive? (trim-part-amount part)))
       (trimmed at
                (trim-part-amount part)
                (eq? (trim-part-side part) 'before)
                "3.1.2"))]))

(: normalize-frames (-> paragraph Items Items))
(define (normalize-frames para items)
  (for/vector : Items ([one : item (in-vector items)])
    (define taken
      (if (eq? (item-kind one) 'cluster)
          (frame-trim-total (item-class one) (item-frame one)
                            (item-size one) (item-advance one))
          0))
    (record-trim para one)
    (if (zero? taken) one (struct-copy item one [advance (- (item-advance one) taken)]))))

(define current-trims : (Parameterof (Option TrimCollector)) (make-parameter #f))

(: record-trim (-> paragraph item Void))
(define (record-trim para one)
  (define collector (current-trims))
  (when (and collector (eq? (item-kind one) 'cluster))
    (define clusters (paragraph-clusters para))
    (define at (item-index one))
    (when (< at (vector-length clusters))
      (define held (vector-ref clusters at))
      (define sides (frame-trim (item-class one) (item-frame one) (item-size one)
                                (cluster-advance held)))
      (unless (null? sides)
        (hash-set! collector at (trim-record (cluster-start held) sides)))
      (record-contradiction at held (frame-contradicts? (item-class one) (item-frame one)
                                                        (item-size one) (cluster-advance held))))))

;;; Every cluster whose full-em frame contradicts its advance, by its index, as its byte range: the collector `record-contradiction` writes and `line-contradictions-of` reads, opened by `compose` beside the trims' own.
(define current-contradictions : (Parameterof (Option ContradictionCollector)) (make-parameter #f))

;;; Write whether the cluster at `at` contradicts its frame into the collector, measured off the advance the caller supplied for the reason `record-trim` measures a trim off it: an item normalization has already trimmed holds its half em and would read as a contradiction.
;;; Every pass that normalizes a cluster sees its final class, so each writes the same answer.
(: record-contradiction (-> Natural cluster Boolean Void))
(define (record-contradiction at held contradicts?)
  (define collector (current-contradictions))
  (when collector
    (if contradicts?
        (hash-set! collector at (source-range (cluster-start held) (cluster-end held)))
        (hash-remove! collector at))))

;;; The `layout.frame-contradicts-advance` diagnostics of the clusters a line covers, in the order they stand on it (docs/decisions/frame-normalization.md): severity `warning`, jlreq `3.1.2`, and each cluster's byte range.
;;; The range is stated in source offsets for the reason `line-trims-of`'s is: a furiwake is one item over several clusters, and each of them is normalized and reported on its own.
(: line-contradictions-of (-> Natural Natural (Listof Diagnostic)))
(define (line-contradictions-of from to)
  (define collector (current-contradictions))
  (cond
    [(not collector) '()]
    [else
     (for/list : (Listof Diagnostic)
       ([at : Natural (in-list (sort (hash-keys collector) <))]
        #:do [(define held : source-range (hash-ref collector at))]
        #:when (and (>= (source-range-start held) from) (< (source-range-start held) to)))
       (frame-advance-diagnostic (source-range-start held) (source-range-end held)))]))

(: construct-containing (-> (Listof construct) Natural (Option construct)))
(define (construct-containing constructs offset)
  (let walk ([rest : (Listof construct) constructs])
    (cond
      [(null? rest) #f]
      [(and (>= offset (construct-start (car rest))) (< offset (construct-end (car rest))))
       (car rest)]
      [else (walk (cdr rest))])))

(: warichu-containing (-> paragraph Natural (Option (Pairof construct Natural))))
(define (warichu-containing para offset)
  (for/fold ([outer : (Option (Pairof construct Natural)) #f])
            ([one : construct (in-list (paragraph-constructs para))]
             [index : Natural (in-naturals)]
             #:when (and (eq? (construct-kind one) 'warichu)
                         (<= (construct-start one) offset)
                         (< offset (construct-end one))))
    (if (or (not outer)
            (< (construct-start one) (construct-start (car outer)))
            (> (construct-end one) (construct-end (car outer))))
        (cons one index)
        outer)))

(: plain-item (-> paragraph Style cluster Natural (Listof construct) item))
(define (plain-item para style one index formulae)
  (define transform (transform-of para one))
  (define formula (construct-containing formulae (cluster-start one)))
  (define context (and formula (formula-context (display-formula? formula para))))
  (define token (and formula (math-token-class (cluster-text para one))))
  (define class (or token (classify-cluster para one style)))
  (define advance
    (if token (extent-inline (cluster-size-of para one)) (cluster-advance one)))
  (item index
        (cluster-start one)
        (cluster-end one)
        advance
        (cluster-size-of para one)
        (cluster-frame-of para one)
        (cluster-role one)
        class
        transform
        (if (line-tab-cluster? para one) 'tab 'cluster)
        (list (piece-of para one index transform (paragraph-writing-mode para)))
        #f
        0
        0
        0
        0
        '()
        (cond
          [(warichu-containing para (cluster-start one))
           => (lambda ([found : (Pairof construct Natural)])
                (warichu-structure one (car found) (cdr found) context))]
          [else context])
        #f))

;;; Each warichu member keeps its formula context for spacing on its own subline.
;;; `last?` and `first?` are whether it stands at the warichu's own last or first position, and `text?` whether it is of the note's interior, set on the note's own sublines: every cluster of the warichu but one declared `warichu-bracket` at either of those positions (docs/decisions/stacked-structure-geometry.md).
;;; Such a bracket stands on the main line at the structure's own edge and carries no space of its own, since what Table 1 states beside it stands beside the whole block (§3.4).
(: warichu-structure (-> cluster construct Natural (Option formula-context) warichu-context))
(define (warichu-structure one each at formula)
  (define last? (>= (cluster-end one) (construct-end each)))
  (define first? (<= (cluster-start one) (construct-start each)))
  (warichu-context at
                   (not (and (eq? (cluster-role one) 'warichu-bracket) (or last? first?)))
                   last?
                   first?
                   formula))

(: run-item (-> paragraph (Listof cluster) (Listof Natural) Natural item))
(define (run-item para clusters indices index)
  (unless (and (pair? clusters) (pair? indices))
    (fail-input "internal.grouping-construct: an empty construct was not rejected"))
  (define widths : (Listof Integer)
    (for/list : (Listof Integer) ([one : cluster (in-list clusters)])
      (cluster-advance one)))
  (define across
    (for/fold ([sum : Integer 0]) ([one : Integer (in-list widths)]) (chk+ sum one)))
  (define offsets : (Listof Integer)
    (let walk ([rest : (Listof Integer) widths]
               [at : Integer (- (div-trunc across 2))]
               [out : (Listof Integer) '()])
      (if (null? rest) (reverse out) (walk (cdr rest) (chk+ at (car rest)) (cons at out)))))
  (define members : (Listof piece)
    (for/list : (Listof piece) ([one : cluster (in-list clusters)]
                                [at : Natural (in-list indices)]
                                [block : Integer (in-list offsets)])
      (piece-of para one at 'tate-chu-yoko 'horizontal-tb 0 block)))
  (define along
    (for/fold ([most : Integer 0]) ([one : piece (in-list members)])
      (max most (extent-block (piece-size one)))))
  (define em
    (for/fold ([most : Positive-Integer 1]) ([one : piece (in-list members)])
      (max most (extent-inline (piece-size one)))))
  (item index
        (cluster-start (car clusters))
        (cluster-end (last clusters))
        along
        (extent em (max across (extent-block (paragraph-size para))))
        (cluster-frame-of para (car clusters))
        #f
        30
        'tate-chu-yoko
        'tate-chu-yoko
        members
        #f 0 0 0 0 '() #f #f))

(: indices-before (-> (Vectorof cluster) Natural Natural (Listof Natural)))
(define (indices-before clusters first stop)
  (let walk ([index : Natural first] [out : (Listof Natural) '()])
    (cond
      [(>= index (vector-length clusters)) (reverse out)]
      [(>= (cluster-start (vector-ref clusters index)) stop) (reverse out)]
      [else (walk (add1 index) (cons index out))])))

(: items-of (-> paragraph Style Items))
(define (items-of para style)
  (define clusters (paragraph-clusters para))
  (define count (vector-length clusters))
  (define formulae (formula-constructs para))
  (define runs (grouping-constructs para))
  (define built : (Listof item)
    (let walk ([index : Natural 0] [next : Natural 0])
      (cond
        [(>= index count) '()]
        [else
         (define found (assv (cluster-start (vector-ref clusters index)) runs))
         (cond
           [found
            (define inside (indices-before clusters index (construct-end (cdr found))))
            (define held : (Listof cluster)
              (for/list : (Listof cluster) ([at : Natural (in-list inside)])
                (vector-ref clusters at)))
            (define grouped
              (if (eq? (construct-kind (cdr found)) 'furiwake)
                  (furiwake-item para style (cdr found) held inside next formulae)
                  (run-item para held inside next)))
            (cons grouped (walk (+ index (length inside)) (add1 next)))]
           [else
            (cons (plain-item para style (vector-ref clusters index) index formulae)
                  (walk (add1 index) (add1 next)))])])))
  (list->vector built))

(: grouping-constructs (-> paragraph (Listof (Pairof Natural construct))))
(define (grouping-constructs para)
  (for/list : (Listof (Pairof Natural construct))
    ([one : construct (in-list (paragraph-constructs para))]
     #:when (grouping-construct? (paragraph-writing-mode para) (construct-kind one)))
    (cons (construct-start one) one)))

(: furiwake-item
   (-> paragraph Style construct (Listof cluster) (Listof Natural) Natural (Listof construct) item))
(define (furiwake-item para style one clusters indices index formulae)
  (unless (and (pair? clusters) (pair? indices))
    (fail-input "internal.furiwake: an empty construct was not rejected"))
  (define payload (construct-payload one))
  (unless (furiwake-payload? payload)
    (fail-input "internal.construct-payload: furiwake has a non-furiwake payload"))
  (define columns (furiwake-payload-columns payload))
  (define gap (furiwake-payload-line-gap payload))
  (define cluster-vector : (Vectorof cluster) (list->vector clusters))
  (define index-vector : (Vectorof Natural) (list->vector indices))
  (define ranks : (Immutable-HashTable Natural Natural)
    (for/hash : (Immutable-HashTable Natural Natural)
      ([held : cluster (in-list clusters)] [rank : Natural (in-naturals)])
      (values (cluster-start held) rank)))
  (define stated : (Listof Natural)
    (for/list : (Listof Natural)
      ([each : brk (in-list (paragraph-breaks para))]
       #:when (let ([rank (hash-ref ranks (brk-offset each) #f)]) (and rank (> rank 0))))
      (hash-ref ranks (brk-offset each))))
  (define rows
    (rows-of columns
             (length clusters)
             (sort (remove-duplicates stated) (lambda ([a : Natural] [b : Natural]) (< a b)))))
  (define held
    (normalize-frames
     para
     (for/vector : Items ([each : cluster (in-list clusters)] [at : Natural (in-list indices)])
       (plain-item para style each at formulae))))
  (: member-advances (-> (Listof Natural) (Listof Integer)))
  (define (member-advances row)
    (let walk ([rest : (Listof Natural) row])
      (cond
        [(null? rest) '()]
        [else
         (define at (car rest))
         (define own (item-advance (vector-ref held at)))
         (cons (if (null? (cdr rest))
                   own
                   (chk+ own
                         (total-of
                          (pair-contributions para style (vector-ref held at)
                                              (vector-ref held (car (cdr rest)))))))
               (walk (cdr rest)))])))
  (define steps : (Listof (Listof Integer))
    (for/list : (Listof (Listof Integer)) ([row : (Listof Natural) (in-list rows)])
      (member-advances row)))
  (define widths : (Listof Integer)
    (for/list : (Listof Integer) ([row : (Listof Integer) (in-list steps)])
      (for/fold ([sum : Integer 0]) ([each : Integer (in-list row)]) (chk+ sum each))))
  (define heights : (Listof Integer)
    (for/list : (Listof Integer) ([row : (Listof Natural) (in-list rows)])
      (for/fold ([most : Integer 0]) ([at : Natural (in-list row)])
        (max most (extent-block (cluster-size-of para (vector-ref cluster-vector at)))))))
  (define vertical? (eq? (paragraph-writing-mode para) 'vertical-rl))
  (define blocks (row-block-offsets heights gap (extent-block (paragraph-size para)) vertical?))
  (define along
    (for/fold ([most : Integer 0]) ([one : Integer (in-list widths)]) (max most one)))
  (define members : (Listof piece)
    (append*
     (for/list : (Listof (Listof piece))
       ([row : (Listof Natural) (in-list rows)]
        [row-steps : (Listof Integer) (in-list steps)]
        [block : Integer (in-list blocks)])
       (let: walk : (Listof piece) ([rest : (Listof Natural) row]
                                    [ahead : (Listof Integer) row-steps]
                                    [at : Integer 0]
                                    [out : (Listof piece) '()])
         (cond
           [(null? rest) (reverse out)]
           [else
            (when (null? ahead)
              (fail-input "internal.furiwake: row geometry has fewer steps than members"))
            (define each (vector-ref cluster-vector (car rest)))
            (walk (cdr rest)
                  (cdr ahead)
                  (chk+ at (car ahead))
                  (cons (piece-of para each (vector-ref index-vector (car rest))
                                  (transform-of para each)
                                  (paragraph-writing-mode para)
                                  at block (car ahead))
                        out))])))))
  (define leading (vector-ref held 0))
  (define trailing (vector-ref held (sub1 (vector-length held))))
  (define note (and (= columns 1) (same-part? leading trailing) (item-structure leading)))
  (item index
        (cluster-start (car clusters))
        (cluster-end (last clusters))
        along
        (cluster-size-of para (car clusters))
        (cluster-frame-of para (car clusters))
        #f
        (item-class leading)
        'identity
        'furiwake
        members
        #f 0 0 0 0 '() note
        (struct-copy item trailing [kind 'furiwake])))


;;; The kind of break the caller states at the boundary before item `index`, or #f.
;;;
;;; A break is stated by byte offset, and the only offsets that name a boundary between two items are the starts of the items after the first.
;;; A break at the paragraph head or at its end names no boundary of this paragraph, and one strictly inside a furiwake divides the structure and not the line, so each is carried by nothing here.
;;; The reader has refused two breaks at one offset and a break inside a cluster, and a break inside an indivisible construct is refused before this is asked.
(: break-kinds (-> paragraph Items BreakMap))
(define (break-kinds para items)
  (define starts : (HashTable Natural Natural) (make-hash))
  (for ([one : item (in-vector items)] [index : Natural (in-naturals)])
    (when (> index 0)
      (hash-set! starts (item-start one) index)))
  (define kinds : BreakMap (make-hash))
  (for ([one : brk (in-list (paragraph-breaks para))])
    (define index (hash-ref starts (brk-offset one) #f))
    (when index
      (hash-set! kinds index (brk-kind one))))
  kinds)


(struct spot ([run : Natural]
              [last : Natural]
              [inline : Integer]
              [block : Integer]
              [advance : Integer])
  #:transparent)

(: warichu-runs (-> Items Natural Natural (Listof IndexPair)))
(define (warichu-runs items first last)
  (let: walk : (Listof IndexPair) ([index : Natural first] [out : (Listof IndexPair) '()])
    (cond
      [(> index last) (reverse out)]
      [(not (warichu-of (vector-ref items index))) (walk (add1 index) out)]
      [else
       (define name (warichu-of (vector-ref items index)))
       (define stop
         (let: ahead : Natural ([at : Natural index])
           (if (and (<= (add1 at) last) (equal? (warichu-of (vector-ref items (add1 at))) name))
               (ahead (add1 at))
               at)))
       (walk (add1 stop) (cons (cons index stop) out))])))

(: warichu-of (-> item (Option Natural)))
(define (warichu-of one)
  (let ([found (item-structure one)])
    (and (warichu-context? found)
         (warichu-context-text? found)
         (warichu-context-index found))))

;;; The warichu an item is a cluster of, its brackets included, or #f.
;;; What a line holds of a warichu is its part there, one position on the line, and a boundary between two of the part's clusters is inside that position (docs/decisions/stacked-structure-geometry.md).
(: warichu-part-of (-> item (Option Natural)))
(define (warichu-part-of one)
  (let ([found (item-structure one)])
    (and (warichu-context? found) (warichu-context-index found))))

;;; Whether two items are clusters of the same warichu, so that the boundary between them is inside the note's part on the line rather than on the line.
;;; The part's advance is its opening bracket's body, its longer subline's length and its closing bracket's body with nothing between them, so the line is not composed from such a boundary and neither ladder reaches it: space inside the part is not space the line put there to give back or to open.
(: same-part? (-> item item Boolean))
(define (same-part? before after)
  (and (warichu-part-of before) (equal? (warichu-part-of before) (warichu-part-of after)) #t))

(: warichu-layout
   (->* (paragraph Style Items Natural Natural) (Integer)
        (Values (HashTable Natural spot) (HashTable Natural Integer))))
(define (warichu-layout para style items first last [body-depth (extent-block (paragraph-size para))])
  (define vertical? (eq? (paragraph-writing-mode para) 'vertical-rl))
  (define spots : (HashTable Natural spot) (make-hasheqv))
  (define widths : (HashTable Natural Integer) (make-hasheqv))
  (for ([run : IndexPair (in-list (warichu-runs items first last))])
    (define members : (Vectorof Natural)
      (for/vector : (Vectorof Natural) ([index : Natural (in-range (car run) (add1 (cdr run)))])
        index))
    (define count (vector-length members))
    (define-values (step length-of) (subline-measure para style items members))
    (define split
      (balanced-split count
                      (lambda ([rank : Natural])
                        (cons (length-of 0 rank) (length-of rank count)))
                      (warichu-divisions para style items members)))
    (define rows : (Listof IndexPair)
      (if (< split count)
          (list (cons 0 split) (cons split count))
          (list (cons 0 count))))
    (define row-heights : (Listof Integer)
      (for/list : (Listof Integer) ([row : IndexPair (in-list rows)])
        (for/fold ([most : Integer 0]) ([rank : Natural (in-range (car row) (cdr row))])
          (max most (extent-block (item-size (vector-ref items (vector-ref members rank))))))))
    (define blocks
      (row-block-offsets row-heights 0 body-depth vertical?))
    (for ([row : IndexPair (in-list rows)] [block : Integer (in-list blocks)])
      (for/fold ([at : Integer 0]) ([rank : Natural (in-range (car row) (cdr row))])
        (define advance (step rank (car row) (cdr row)))
        (hash-set! spots (vector-ref members rank) (spot (car run) (cdr run) at block advance))
        (chk+ at advance)))
    (hash-set! widths (car run)
               (for/fold ([most : Integer 0]) ([row : IndexPair (in-list rows)])
                 (max most (length-of (car row) (cdr row))))))
  (values spots widths))

;;; Section 3.4.2 applies paragraph break rules before balancing a warichu.
(: warichu-divisions (-> paragraph Style Items (Vectorof Natural) (Listof Natural)))
(define (warichu-divisions para style items members)
  (define offsets : (Immutable-HashTable Natural True)
    (for/hash : (Immutable-HashTable Natural True)
      ([one : brk (in-list (paragraph-breaks para))])
      (values (brk-offset one) #t)))
  (: member-at (-> Integer item))
  (define (member-at rank) (vector-ref items (vector-ref members rank)))
  (define ranks
    (for/list : (Listof Natural) ([rank : Natural (in-range 1 (vector-length members))]) rank))
  (define offered
    (filter (lambda ([rank : Natural]) (hash-has-key? offsets (item-start (member-at rank)))) ranks))
  (define candidates (if (null? offered) ranks offered))
  (define permitted
    (filter (lambda ([rank : Natural])
              (breakable? para style (member-at (sub1 rank)) (member-at rank)))
            candidates))
  (if (null? permitted) offered permitted))

;;; How a warichu's interior on one line, the items `members` in line order, is measured on its sublines, as two procedures (docs/decisions/stacked-structure-geometry.md).
;;;
;;; `(step rank from to)` is the step of the cluster at `rank` on the subline running from rank `from` up to rank `to`: its body, which is its advance less the space §3.1.2's full-em frame holds inside it, and the Table 1 space at the boundary after it.
;;; The cluster that ends the subline adds nothing after it, and a Western word space that begins or ends the subline counts nothing, as §B.2 note 13 has one at the edge of a line occupy no space.
;;; The step is also the advance the cluster reports, so a subline's advances add up to its own positions.
;;;
;;; `(length-of from to)` is that subline's length, the sum of its steps, read off running sums so that weighing every division costs no more than measuring one.
(: subline-measure
   (-> paragraph Style Items (Vectorof Natural)
       (Values (-> Natural Natural Natural Integer) (-> Natural Natural Integer))))
(define (subline-measure para style items members)
  (define count (vector-length members))
  (: interior (-> Natural item))
  (define (interior rank) (vector-ref items (vector-ref members rank)))
  (define bodies : IntVector
    (for/vector : IntVector ([rank : Natural (in-range count)])
      (item-advance (interior rank))))
  (define spaces : (Vectorof Boolean)
    (for/vector : (Vectorof Boolean) ([rank : Natural (in-range count)])
      (word-space? (interior rank))))
  (define inner : IntVector
    (for/vector : IntVector ([rank : Natural (in-range count)])
      (if (< (add1 rank) count)
          (total-of (pair-contributions para style (interior rank) (interior (add1 rank))))
          0)))
  (define running : IntVector
    (list->vector
     (reverse
      (for/fold ([out : (Listof Integer) (list 0)]) ([rank : Natural (in-range count)])
        (cons (chk+ (car out) (chk+ (vector-ref bodies rank) (vector-ref inner rank))) out)))))
  (: step (-> Natural Natural Natural Integer))
  (define (step rank from to)
    (cond
      [(and (vector-ref spaces rank) (or (= rank from) (= rank (sub1 to)))) 0]
      [(= rank (sub1 to)) (vector-ref bodies rank)]
      [else (chk+ (vector-ref bodies rank) (vector-ref inner rank))]))
  (: length-of (-> Natural Natural Integer))
  (define (length-of from to)
    (cond
      [(>= from to) 0]
      [(= (add1 from) to) (step from from to)]
      [else
       (define last-rank (if (zero? to) (fail-input "internal.subline: empty range") (sub1 to)))
       (chk+ (chk+ (step from from to) (step last-rank from to))
             (chk- (vector-ref running last-rank) (vector-ref running (add1 from))))]))
  (values step length-of))


(struct shape ([advances : (Vectorof Integer)]
               [gaps : (Vectorof Integer)]
               [fixed : (Vectorof Integer)]
               [extent : Integer]
               [overrun : Integer]
               [hung : Integer]
               [slack : Integer]
               [cut : Boolean])
  #:transparent)

(: word-space? (-> item Boolean))
(define (word-space? one)
  (and (eq? (item-kind one) 'cluster)
       (= (item-class one) 26)
       (eq? (item-frame one) 'proportional)
       (memq (item-role one) '(#f text))
       #t))

;;; Whether the item is a Western word space the line itself sets, which §3.8.3 (a) and §3.8.4 (a) reduce and open as the first stage of either ladder.
;;; A word space of a warichu's interior is set on one of the note's sublines, inside one position on the line, and neither ladder reaches inside it (docs/decisions/stacked-structure-geometry.md): the advance the line gives its item there is the part's, not the space's.
(: line-word-space? (-> item Boolean))
(define (line-word-space? one)
  (and (word-space? one) (not (warichu-of one))))

(: collapses-at-edge? (-> item Boolean Boolean))
(define (collapses-at-edge? one edge?)
  (and edge? (word-space? one)))

(: carried-one-em? (-> Items Natural Boolean))
(define (carried-one-em? items first)
  (and (> first 0)
       (let ([one (vector-ref items first)] [mark (vector-ref items (sub1 first))])
         (and (= (item-class one) 14)
              (= (item-class mark) 4)
              (eq? (item-role mark) 'sentence-terminator)
              (same-line-context? mark one)))))

(: collapses-at-head? (-> Items Natural Natural Boolean))
(define (collapses-at-head? items first offset)
  (and (= offset 0) (carried-one-em? items first)))

;;; What stands between a line's last item and the line end: Table 1's line-end column asked of the line's last character, and nothing where the line ends with a warichu's part, which adds nothing after its last cluster where it ends the line (docs/decisions/stacked-structure-geometry.md).
(: line-end-terms (-> Items Natural Style WritingMode (Listof contribution)))
(define (line-end-terms items last style writing-mode)
  (define one (vector-ref items last))
  (if (warichu-part-of one)
      '()
      (end-contributions (trailing-edge one) style writing-mode
                         (and (< (add1 last) (vector-length items)) (vector-ref items (add1 last))))))

(: sentence-at-wrap? (-> Items Natural Boolean))
(define (sentence-at-wrap? items last)
  (define mark (vector-ref items last))
  (and (eq? (item-role mark) 'sentence-terminator)
       (= (item-class mark) 4)
       (< (add1 last) (vector-length items))
       (let ([following (vector-ref items (add1 last))])
         (and (not (= (item-class following) 2))
              (same-line-context? mark following)))))

(: mono-field-edges (-> paragraph Items Natural Natural IntVector (Vectorof (Pairof Integer Integer))))
(define (mono-field-edges para items first count fixed)
  (define monos : (HashTable Natural Boolean)
    (for/hasheqv : (HashTable Natural Boolean)
      ([one : construct (in-list (paragraph-constructs para))] [id : Natural (in-naturals)]
       #:when (let ([payload (construct-payload one)])
                (and (ruby-payload? payload) (eq? (ruby-payload-kind payload) 'mono))))
      (values id #t)))
  (define (mono? [mark : attachment]) : Boolean
    (hash-has-key? monos (attachment-construct mark)))
  (for/vector : (Vectorof (Pairof Integer Integer)) ([offset : Natural (in-range count)])
    (define index (+ first offset))
    (define one (vector-ref items index))
    (cond
      [(and (or (and (zero? offset) (< 1 count) (line-sign? para (vector-ref items (add1 index))))
                (and (positive? offset) (line-sign? para (vector-ref items (sub1 index)))))
            (or (= (add1 offset) count) (line-sign? para (vector-ref items (add1 index))))
            (ormap mono? (item-attachments one)))
       (define edges
         (for/fold ([span : (Pairof Integer Integer) (cons 0 0)])
                   ([mark : attachment (in-list (item-attachments one))] #:when (mono? mark))
           (cons (max (car span) (- (attachment-offset mark)))
                 (max (cdr span) (+ (attachment-offset mark) (attachment-advance mark))))))
       (cond
         [(zero? offset)
          (vector-set! fixed 0 (min (vector-ref fixed 0) (car edges)))
          (vector-set! fixed 1 (max 0 (- (cdr edges) (item-advance one))))
          (cons 0 0)]
         [else
          (vector-set! fixed offset 0)
          (vector-set! fixed (add1 offset) 0)
          edges])]
      [else (cons 0 0)])))

(: clear-tab-fields! (-> paragraph Items Natural (Vectorof (Pairof Integer Integer))
                         IntVector IntVector IntVector Void))
(define (clear-tab-fields! para items first demands advances spaces fixed)
  (define count (vector-length advances))
  (let walk ([offset : Natural 0] [shift : Integer 0])
    (when (< offset count)
      (define current (vector-ref advances offset))
      (define after (add1 offset))
      (define extra
        (cond
          [(line-sign? para (vector-ref items (+ first offset)))
           (define leading (if (< after count) (car (vector-ref demands after)) 0))
           (define gap (max 0 (- current shift)))
           (vector-set! advances offset (if (< gap leading) 0 gap))
           (when (< gap leading)
             (vector-set! spaces after (+ leading (vector-ref spaces after))))
           (- (max gap leading) current)]
          [else
           (define more (max 0 (- (cdr (vector-ref demands offset)) current (vector-ref fixed after))))
           (when (positive? more)
             (vector-set! spaces after (+ more (vector-ref spaces after))))
           more]))
      (walk after (+ extra shift)))))

(: measure-line (-> paragraph Style Items Natural Natural Boolean Boolean Alignment shape))
(define (measure-line para style items first last first-line? last-line? alignment)
  (unless (<= first last)
    (fail-input "internal.line: the first item follows the last item"))
  (define count : Positive-Integer (max 1 (add1 (- last first))))
  (define writing-mode (paragraph-writing-mode para))
  (define indent (if first-line? (paragraph-first-line-indent para) 0))
  (define head-item
    (if (and (< first last) (word-space? (vector-ref items first)))
        (vector-ref items (add1 first))
        (vector-ref items first)))
  (define-values (spots stack-widths) (warichu-layout para style items first last))
  (: stacked (-> Natural (Option Integer)))
  (define (stacked offset)
    (define index (+ first offset))
    (define found (hash-ref spots index #f))
    (and found (if (= index (spot-last found)) (hash-ref stack-widths (spot-run found)) 0)))
  (define shaped : IntVector
    (for/vector : IntVector ([offset : Natural (in-range count)])
      (define one (vector-ref items (+ first offset)))
      (or (stacked offset)
          (cond
            [(collapses-at-edge? one (or (= offset 0) (= offset (sub1 count)))) 0]
            [(collapses-at-head? items first offset) 0]
            [else (item-advance one)]))))
  (: inside-one-block? (-> Natural Boolean))
  (define (inside-one-block? index)
    (and (positive? index)
         (same-part? (vector-ref items (+ first (sub1 index)))
                     (vector-ref items (+ first index)))))
  (define gap-terms : ContributionVector
    (for/vector : ContributionVector ([index : Natural (in-range (add1 count))])
      (cond
        [(= index 0) (head-contributions head-item style first-line? indent writing-mode)]
        [(= index count) (line-end-terms items last style writing-mode)]
        [(after-head-space? items first count index) '()]
        [(inside-one-block? index) '()]
        [else
         (pair-contributions para style (trailing-edge (vector-ref items (+ first (sub1 index))))
                             (vector-ref items (+ first index)))])))
  (define raw-gap-terms : ContributionVector
    (for/vector : ContributionVector ([index : Natural (in-range (add1 count))])
      (cond
        [(or (= index 0) (= index count)) (vector-ref gap-terms index)]
        [(inside-one-block? index) '()]
        [else
         (pair-contributions para style (trailing-edge (vector-ref items (+ first (sub1 index))))
                             (vector-ref items (+ first index)) #t)])))
  (define gaps : IntVector
    (vector-map (lambda ([terms : (Listof contribution)]) (total-of terms)) gap-terms))
  (define fixed : IntVector
    (for/vector : IntVector ([index : Natural (in-range (add1 count))])
      (cond
        [(= index 0) (item-separation (vector-ref items first))]
        [(= index count) (item-tail (vector-ref items last))]
        [else
         (max (item-tail (vector-ref items (+ first (sub1 index))))
              (item-separation (vector-ref items (+ first index))))])))
  (define fields (mono-field-edges para items first count fixed))
  (define initial
    (and (> count 1)
         (line-sign? para (vector-ref items (add1 first)))
         (pair? (item-attachments (vector-ref items first)))
         (cons (vector-ref fixed 0) (vector-ref fixed 1))))
  (when initial
    (vector-set! fixed 0 0)
    (vector-set! fixed 1 0))
  (define-values (baseline exhausted? pads)
    (jidori-line para style items first last count shaped gaps fixed indent))
  (define-values (advances cut?)
    (cond
      [initial
       (vector-set! gaps 0 (+ (vector-ref gaps 0) (car initial)))
       (vector-set! gaps 1 (+ (vector-ref gaps 1) (cdr initial)))
       (tab-walk para items first last count baseline gaps fixed indent pads)]
      [else (values baseline exhausted?)]))
  (clear-tab-fields! para items first fields advances gaps fixed)
  (when initial
    (for ([one : construct (in-list (paragraph-constructs para))]
          #:when (and (eq? (construct-kind one) 'jidori)
                      (= (construct-start one) (item-start (vector-ref items first)))
                      (> (construct-end one) (item-start (vector-ref items (add1 first))))))
      (define high
        (for/sum : Natural ([i : Natural (in-range first (add1 last))]
                            #:when (< (item-start (vector-ref items i)) (construct-end one)))
          1))
      (define lost
        (for/sum : Integer ([i : Natural (in-range high)])
          (- (vector-ref baseline i) (vector-ref advances i))))
      (vector-set! gaps high (+ (vector-ref gaps high) (max 0 (- lost (cdr initial)))))))
  (define forced
    (for/fold ([sum : Integer 0]) ([one : Integer (in-vector fixed)]) (chk+ sum one)))
  (define raw-advances (vector-copy advances))
  (define tabbed?
    (for/or : Boolean ([i : Natural (in-range first (add1 last))])
      (line-sign? para (vector-ref items i))))
  (: occupied-width (-> IntVector IntVector Integer))
  (define (occupied-width sizes spaces)
    (define body (+ indent forced (sum-of sizes) (sum-of spaces)))
    (cond
      [(not tabbed?) body]
      [else
       (define-values (_cursor limit)
         (for/fold ([cursor : Integer (+ indent (vector-ref spaces 0) (vector-ref fixed 0))]
                    [bound : Integer body])
                   ([i : Natural (in-range count)])
           (define one (vector-ref items (+ first i)))
           (values (+ cursor (vector-ref sizes i) (vector-ref spaces (add1 i)) (vector-ref fixed (add1 i)))
                   (for/fold ([end : Integer bound]) ([mark : attachment (in-list (item-attachments one))]
                                                       #:when (zero? (attachment-span mark)))
                     (max end (+ cursor (attachment-offset mark) (attachment-advance mark)))))))
       limit]))
  (define occupied (occupied-width advances gaps))
  (define measure (paragraph-line-extent para))
  (define em (item-em (vector-ref items last)))
  (define natural
    (if (and (sentence-at-wrap? items last) (<= (+ occupied em) measure))
        (begin (vector-set! gaps count em) (+ occupied em))
        occupied))
  (define room (- measure natural))
  (cond
    [(negative? room)
     (define-values (kept-advances kept-gaps left)
       (reduce para style items first last advances gaps raw-advances raw-gap-terms (- room)))
     (define-values (placed-advances placed-cut?)
       (if (< left (- room))
           (tab-walk para items first last count kept-advances kept-gaps fixed indent pads)
           (values kept-advances cut?)))
     (define reduced (occupied-width placed-advances kept-gaps))
     (define hung (hang-of para style items last (- reduced measure)))
     (shape placed-advances kept-gaps fixed (- reduced hung) (max 0 (- reduced hung measure))
            hung (max 0 (- measure (- reduced hung))) (or cut? placed-cut?))]
    [(and (positive? room) (eq? alignment 'justify) (not last-line?))
     (define-values (cutoff center) (tab-expansion para items first advances gaps fixed pads indent room))
     (define-values (open-advances open-gaps)
       (expand para style items first last advances gaps raw-gap-terms room cutoff center))
     (define-values (placed-advances placed-cut?)
       (tab-walk para items first last count open-advances open-gaps fixed indent pads))
     (shape placed-advances open-gaps fixed
            (occupied-width placed-advances open-gaps) 0 0 room (or cut? placed-cut?))]
    [else (shape advances gaps fixed natural 0 0 (max 0 room) cut?)]))

(: jidori-line
   (-> paragraph Style Items Natural Natural Natural IntVector IntVector IntVector Integer
       (Values IntVector Boolean IntVector)))
(define (jidori-line para style items first last count shaped gaps fixed indent)
  (: inside-run? (-> Natural Boolean))
  (define (inside-run? offset)
    (for/or : Boolean ([one : construct (in-list (paragraph-constructs para))])
      (define payload (construct-payload one))
      (and (ruby-payload? payload)
           (for/or : Boolean ([run : ruby-run-input (in-list (ruby-payload-runs payload))])
             (< (ruby-run-input-base-start run) offset (ruby-run-input-base-end run))))))
  (define pads : IntVector (make-vector (add1 count) 0))
  (define-values (initial initial-cut?)
    (tab-walk para items first last count shaped gaps fixed indent pads))
  (: positions (-> IntVector IntVector))
  (define (positions widths)
    (define out : IntVector (make-vector (add1 count) 0))
    (vector-set! out 0 (+ indent (vector-ref gaps 0) (vector-ref fixed 0)))
    (for ([offset : Natural (in-range count)])
      (vector-set! out (add1 offset)
                   (+ (vector-ref out offset) (vector-ref widths offset)
                      (vector-ref gaps (add1 offset)) (vector-ref fixed (add1 offset)))))
    out)
  (: contains-line-tab? (-> construct Boolean))
  (define (contains-line-tab? one)
    (for/or : Boolean ([offset : Natural (in-range count)])
      (define found (vector-ref items (+ first offset)))
      (and (>= (item-start found) (construct-start one))
           (< (item-start found) (construct-end one))
           (line-sign? para found))))
  (define advances : IntVector
    (for/fold ([advances : IntVector initial]
               [held : (Listof jidori-floor) '()]
               #:result advances)
              ([one : construct
              (in-list (sort (paragraph-constructs para)
                             (lambda ([a : construct] [b : construct])
                               (define a-tab? (contains-line-tab? a))
                               (define b-tab? (contains-line-tab? b))
                               (or (and (not a-tab?) b-tab?)
                                   (and (eq? a-tab? b-tab?)
                                        (< (construct-start a) (construct-start b)))))))]
        #:when (eq? (construct-kind one) 'jidori))
    (define payload (construct-payload one))
    (unless (count-payload? payload)
      (fail-input "internal.construct-payload: jidori has a non-jidori payload"))
    (define members : (Listof Natural)
      (for/list : (Listof Natural)
        ([offset : Natural (in-range count)]
         #:when (let ([found (vector-ref items (+ first offset))])
                  (and (>= (item-start found) (construct-start one))
                       (< (item-start found) (construct-end one)))))
        offset))
    (cond
      [(null? members) (values advances held)]
      [else
      (define low (car members))
      (define high (add1 (car (reverse members))))
      (define before (positions advances))
      (define have (- (vector-ref before high) (vector-ref before low)
                      (vector-ref gaps high) (vector-ref fixed high)))
      (define want (* (count-payload-cells payload) (extent-inline (paragraph-size para))))
      (define tabs : (Listof Natural)
        (for/list : (Listof Natural) ([offset : Natural (in-list members)]
                                      #:when (line-sign? para (vector-ref items (+ first offset))))
          offset))
      (define boundaries : (Listof boundary)
        (for/list : (Listof boundary)
          ([left : Natural (in-list members)] [right : Natural (in-list (cdr members))])
          (define left-item (vector-ref items (+ first left)))
          (define right-item (vector-ref items (+ first right)))
          (boundary (+ (vector-ref gaps right) (vector-ref fixed right)) right
                    (and (not (line-sign? para left-item))
                         (not (line-sign? para right-item))
                         (not (same-part? left-item right-item))
                         (not (inside-run? (item-start right-item)))
                         (breakable? para style left-item right-item)) #f)))
      (define bases : (Listof (Pairof Natural Integer))
        (for/list : (Listof (Pairof Natural Integer)) ([offset : Natural (in-list members)])
          (cons offset (vector-ref advances offset))))
      (for ([pair : (Pairof Natural Integer)
                   (in-list (jidori-separations (count-payload-cells payload)
                                               (extent-inline (paragraph-size para))
                                               bases boundaries style))])
        (unless (and (pair? tabs) (= (car pair) high))
          (vector-set! fixed (car pair) (+ (vector-ref fixed (car pair)) (cdr pair)))))
      (define-values (adjusted adjusted-cut?)
        (tab-walk para items first last count advances gaps fixed indent pads))
      (define next-held : (Listof jidori-floor)
        (if (pair? tabs)
            (append held (list (jidori-floor low high (max want have) (car (reverse tabs)))))
            held))
      (for ([floor : jidori-floor (in-list next-held)])
        (define high (jidori-floor-high floor))
        (vector-set! fixed high (- (vector-ref fixed high) (vector-ref pads high)))
        (vector-set! pads high 0))
      (define reserved : IntVector
        (for/fold ([advances : IntVector adjusted])
                  ([floor : jidori-floor (in-list next-held)])
        (define low (jidori-floor-low floor))
        (define high (jidori-floor-high floor))
        (define at (jidori-floor-tab floor))
        (define want (jidori-floor-extent floor))
        (define-values (unreserved unreserved-cut?)
          (tab-walk para items first last count advances gaps fixed indent pads))
        (define standing (positions unreserved))
        (define cursor (vector-ref standing at))
        (define content (+ (- (vector-ref standing high) (vector-ref standing (add1 at))
                              (vector-ref gaps high) (vector-ref fixed high))
                           (vector-ref fixed (add1 at))))
        (define required : Natural
          (assert (max 0 (- want (- cursor (vector-ref standing low)) content))
                  exact-nonnegative-integer?))
        (define field-end : Natural
          (let walk : Natural ([offset : Natural (add1 at)])
            (if (or (>= offset count) (line-sign? para (vector-ref items (+ first offset))))
                offset (walk (add1 offset)))))
        (define stop : (Option tab-stop)
          (findf (lambda ([stop : tab-stop]) (> (tab-stop-position stop) cursor))
                 (stops-in-order para)))
        (define exposure : Exposure
          (cond
            [(not stop) 'unaffected]
            [(= high (add1 at)) 'whole]
            [(<= field-end high) 'unaffected]
            [(eq? (tab-stop-alignment stop) 'end) 'whole]
            [(eq? (tab-stop-alignment stop) 'center)
             (if (odd? (- (vector-ref standing field-end) (vector-ref standing (add1 at))))
                 'half-odd 'half-even)]
            [(eq? (tab-stop-alignment stop) 'character)
             (define character (tab-stop-character stop))
             (define found : (Option Natural)
               (and character
                    (let walk : (Option Natural) ([offset : Natural (add1 at)])
                      (cond
                        [(>= offset field-end) #f]
                        [(member character
                                 (string->list (source-slice (paragraph-source para)
                                                            (item-start (vector-ref items (+ first offset)))
                                                            (item-end (vector-ref items (+ first offset))))))
                         offset]
                        [else (walk (add1 offset))]))))
             (character-tab-exposure found high)]
            [else 'unaffected]))
        (define gap : Natural (assert (vector-ref unreserved at) exact-nonnegative-integer?))
        (define pad (reservation required gap exposure))
        (vector-set! fixed high (+ (vector-ref fixed high) pad))
        (vector-set! pads high (+ (vector-ref pads high) pad))
        (define-values (reserved reserved-cut?)
          (tab-walk para items first last count unreserved gaps fixed indent pads))
        reserved))
      (values reserved next-held)])))
  (define-values (out cut?)
    (tab-walk para items first last count advances gaps fixed indent pads))
  (values out cut? pads))

(: tab-walk
   (-> paragraph Items Natural Natural Natural IntVector IntVector IntVector Integer IntVector
       (Values IntVector Boolean)))
(define (tab-walk para items first last count shaped gaps fixed indent pads)
  (define signs : (Listof Natural)
    (for/list : (Listof Natural)
      ([offset : Natural (in-range count)]
       #:when (line-sign? para (vector-ref items (+ first offset))))
      offset))
  (cond
    [(null? signs) (values shaped #f)]
    [else
     (define stops (stops-in-order para))
     (define out : IntVector (vector-copy shaped))
     (: next-stop (-> Integer (Option tab-stop)))
     (define (next-stop cursor)
       (let walk ([rest : (Listof tab-stop) stops])
         (cond
           [(null? rest) #f]
           [(> (tab-stop-position (car rest)) cursor) (car rest)]
           [else (walk (cdr rest))])))
     (define cut
       (let: walk : Boolean
         ([offset : Natural 0]
          [cursor : Integer (chk+ (chk+ indent (vector-ref gaps 0)) (vector-ref fixed 0))])
         (cond
           [(>= offset count) #f]
           [else
            (define cut-here?
              (cond
                [(not (memv offset signs)) #f]
                [(next-stop cursor)
                 => (lambda ([ahead : tab-stop])
                      (define target
                        (tab-target ahead (string-after para items first count offset out gaps fixed pads)))
                      (define beside (vector-ref fixed (add1 offset)))
                      (vector-set! out offset (max 0 (chk- (chk- target cursor) beside)))
                      #f)]
                [(or (zero? offset) (tab-cut-blocked? para items (+ first offset)))
                 (vector-set! out offset (extent-inline (paragraph-size para)))
                 #f]
                [else #t]))
            (define next
              (chk+ (chk+ (chk+ cursor (vector-ref out offset)) (vector-ref gaps (add1 offset)))
                    (vector-ref fixed (add1 offset))))
            (or cut-here? (walk (add1 offset) next))])))
     (values out cut)]))

;;; Whether §3.6.3's cut before item `index` falls at a boundary docs/decisions/construct-break-refusal.md refuses, where the cut is not made.
;;; The cut is a line boundary the engine supplies and not a break the caller states, so it is never refused, and the boundaries it is withheld from are exactly the ones a stated break is refused at, asked by the same test.
(: tab-cut-blocked? (-> paragraph Items Natural Boolean))
(define (tab-cut-blocked? para items index)
  (refused-at? para (item-start (vector-ref items index))))

(: line-sign? (-> paragraph item Boolean))
(define (line-sign? para one)
  (line-tab-sign? para one))

(: string-after
   (-> paragraph Items Natural Natural Natural IntVector IntVector IntVector IntVector (Listof tab-span)))
(define (string-after para items first count offset advances gaps fixed pads)
  (let: walk : (Listof tab-span)
    ([at : Natural (add1 offset)] [out : (Listof tab-span) '()])
    (cond
      [(>= at count) (reverse out)]
      [(line-sign? para (vector-ref items (+ first at))) (reverse out)]
      [else
       (define one (vector-ref items (+ first at)))
       (define field-end?
         (or (= (add1 at) count)
             (line-sign? para (vector-ref items (+ first (add1 at))))))
       (walk (add1 at)
             (cons (tab-span (chk- (chk+ (chk+ (vector-ref advances at) (vector-ref gaps (add1 at)))
                                          (vector-ref fixed (add1 at)))
                                   (if field-end? (vector-ref pads (add1 at)) 0))
                             (source-slice (paragraph-source para) (item-start one) (item-end one)))
                   out))])))

(: sum-of (-> IntVector Integer))
(define (sum-of values)
  (for/fold ([sum : Integer 0]) ([one : Integer (in-vector values)]) (chk+ sum one)))

(: hang-of (-> paragraph Style Items Natural Integer Integer))
(define (hang-of para style items last over)
  (cond
    [(not (answer-is? style "adjustment.hanging_punctuation" "hanging")) 0]
    [(<= over 0) 0]
    [else
     (define one (vector-ref items last))
     (if (or (= (item-class one) 6) (= (item-class one) 7))
         (min over (item-advance one))
         0)]))


(struct opening ([where : (U 'advance 'gap)]
                 [index : Natural]
                 [capacity : Integer]
                 [stage : Integer]
                 [two-valued? : Boolean]
                 [em : Positive-Integer])
  #:transparent)
(struct opening-ref ([site : opening] [index : Natural]) #:transparent)

(define neutral-class : Integer 19)

(: reduction-sites
   (-> paragraph Style Items Natural Natural IntVector IntVector IntVector ContributionVector
       (Listof opening)))
(define (reduction-sites para style items first last advances gaps raw-advances raw-gap-terms)
  (define count (vector-length advances))
  (define table (reduction-table-of style))
  (append
   (for/list : (Listof opening)
     ([offset : Natural (in-range count)]
      #:when (and (line-word-space? (vector-ref items (+ first offset)))
                  (< offset (sub1 count))
                  (> (vector-ref raw-advances offset) 0)))
     (define em (item-em (vector-ref items (+ first offset))))
     (opening 'advance offset (max 0 (- (vector-ref raw-advances offset) (word-space-floor em))) 1 #f 1))
   (append*
    (for/list : (Listof (Listof opening))
      ([index : Positive-Integer (in-range 1 (add1 count))]
       #:unless (after-head-space? items first count index))
      (define terms (vector-ref raw-gap-terms index))
      (define before-class
        (if (= index count)
            (item-class (trailing-edge (vector-ref items last)))
            (item-class (trailing-edge (vector-ref items (+ first (sub1 index)))))))
      (define after-class
        (if (= index count)
            line-edge
            (item-class (spacing-after para style before-class (vector-ref items (+ first index))))))
      (define sites
        (gap-openings table items first index terms before-class after-class
                      (vector-ref gaps index)))
      (if (and (= index (sub1 count)) (= after-class 5)
               (answer-is? style "adjustment.reduction_table" "table-3")
               (positive? (vector-ref gaps count))
               (pair? sites) (= (opening-stage (car sites)) 4))
          (cons (struct-copy opening (car sites) [stage 3] [two-valued? #t]) (cdr sites))
          sites)))))

(: gap-openings
   (-> tables:matrix Items Natural Positive-Integer (Listof contribution) Integer Integer Integer
       (Listof opening)))
(define (gap-openings table items first index terms before-class after-class current)
  (define found (reduction-of table before-class after-class terms))
  (define stage (reduction-stage found))
  (define room (- (min current (total-of terms)) (reduction-floor found)))
  (cond
    [(or (not stage) (<= room 0)) '()]
    [(null? terms) '()]
    [(null? (cdr terms))
     (list (opening 'gap
                    index
                    room
                    stage
                    (reduction-two-valued? found)
                    (term-em items first index (car terms))))]
    [else
     (let: walk : (Listof opening)
       ([rest : (Listof contribution) (reverse terms)]
        [left : Integer room]
        [out : (Listof opening) '()])
       (cond
         [(or (null? rest) (<= left 0)) (reverse out)]
         [else
          (define one (car rest))
          (define own
            (if (eq? (contribution-owner one) 'after)
                (reduction-of table neutral-class after-class (list one))
                (reduction-of table before-class neutral-class (list one))))
          (define share (min left (max 0 (- (contribution-amount one) (reduction-floor own)))))
          (define own-stage (reduction-stage own))
          (walk (cdr rest)
                (- left share)
                (if (and (> share 0) own-stage)
                    (cons (opening 'gap index share own-stage (reduction-two-valued? own)
                                   (term-em items first index one))
                          out)
                    out))]))]))

(: term-em (-> Items Natural Positive-Integer contribution Positive-Integer))
(define (term-em items first index one)
  (if (eq? (contribution-owner one) 'after)
      (item-em (vector-ref items (+ first index)))
      (item-em (trailing-edge (vector-ref items (+ first (sub1 index)))))))

;;; The sites once each reading keeps the part of the space beside it that it stands over (§3.3.8, rules 2 and 4).
;;; The two sides of a final middle dot are one choice (§D.2 note 5), so a reading that needs a part of the first side keeps both.
(: leave-readings-their-room (-> Items Natural Natural ContributionVector (Listof opening) (Listof opening)))
(define (leave-readings-their-room items first count raw-gap-terms sites)
  (define (free [one : opening]) : Integer
    (define index (opening-index one))
    (define held
      (if (and (eq? (opening-where one) 'gap) (< 0 index count))
          (max (item-held-after (vector-ref items (assert (+ first (sub1 index)) exact-nonnegative-integer?)))
               (item-held-before (vector-ref items (+ first index))))
          0))
    (if (zero? held)
        (opening-capacity one)
        (min (opening-capacity one)
             (max 0 (chk- (total-of (vector-ref raw-gap-terms index)) held)))))
  (define keeps-the-dot?
    (for/or : Boolean ([one : opening (in-list sites)])
      (and (opening-two-valued? one) (< (free one) (opening-capacity one)))))
  (for/list : (Listof opening)
    ([one : opening (in-list sites)]
     #:unless (and keeps-the-dot? (opening-two-valued? one)))
    (struct-copy opening one [capacity (free one)])))

(: reduce
   (-> paragraph Style Items Natural Natural IntVector IntVector IntVector ContributionVector Integer
       (Values IntVector IntVector Integer)))
(define (reduce para style items first last advances gaps raw-advances raw-gap-terms wanted)
  (define kept-advances : IntVector (vector-copy advances))
  (define kept-gaps : IntVector (vector-copy gaps))
  (define sites : (Listof opening)
    (for/list : (Listof opening)
      ([one : opening (in-list (leave-readings-their-room
                                items first (vector-length advances) raw-gap-terms
                                (reduction-sites para style items first last advances gaps
                                                 raw-advances raw-gap-terms)))]
       #:when (> (opening-capacity one) 0))
      one))
  (define taken : IntVector (make-vector (length sites) 0))
  (define trailing? (answer-is? style "adjustment.remainder" "trailing"))
  (define left
    (for/fold ([left : Integer wanted])
              ([stage : Positive-Integer (in-range 1 (add1 tables:max-stage))])
      (define here : (Listof opening-ref)
        (for/list : (Listof opening-ref)
          ([one : opening (in-list sites)] [at : Natural (in-naturals)]
           #:when (eqv? (opening-stage one) stage))
          (opening-ref one at)))
      (cond
        [(or (<= left 0) (null? here)) left]
        [else (take-back sites taken here left trailing?)])))
  (for ([one : opening (in-list sites)] [at : Natural (in-naturals)])
    (define amount (vector-ref taken at))
    (when (> amount 0)
      (if (eq? (opening-where one) 'advance)
          (vector-set! kept-advances (opening-index one) (- (vector-ref kept-advances (opening-index one)) amount))
          (vector-set! kept-gaps (opening-index one) (- (vector-ref kept-gaps (opening-index one)) amount)))))
  (values kept-advances kept-gaps left))

(: take-back
   (-> (Listof opening) IntVector (Listof opening-ref) Integer Boolean Integer))
(define (take-back sites taken here wanted trailing?)
  (define-values (jumps rest)
    (partition (lambda ([selected : opening-ref])
                 (opening-two-valued? (opening-ref-site selected)))
               here))
  (define after-jumps
    (for/fold ([left : Integer wanted]) ([selected : opening-ref (in-list jumps)])
      (define site (opening-ref-site selected))
      (define index (opening-ref-index selected))
      (define room (- (opening-capacity site) (vector-ref taken index)))
      (vector-set! taken index (opening-capacity site))
      (- left room)))
  (cond
    [(or (<= after-jumps 0) (null? rest)) (max 0 after-jumps)]
    [else
     (define rooms : (Listof Integer)
       (for/list : (Listof Integer) ([selected : opening-ref (in-list rest)])
         (- (opening-capacity (opening-ref-site selected))
            (vector-ref taken (opening-ref-index selected)))))
     (define shares
       (weighted-shares after-jumps
                        (map (lambda ([selected : opening-ref])
                               (opening-em (opening-ref-site selected)))
                             rest)
                        rooms
                        trailing?))
     (for ([selected : opening-ref (in-list rest)] [share : Integer (in-list shares)])
       (define index (opening-ref-index selected))
       (vector-set! taken index (+ (vector-ref taken index) share)))
     (- after-jumps (for/sum : Integer ([share : Integer (in-list shares)]) share))]))


(struct widening ([where : (U 'advance 'gap)]
                  [index : Natural]
                  [ceiling : (Option Integer)]
                  [stage : Integer]
                  [em : Positive-Integer])
  #:transparent)

(: expansion-sites
   (-> paragraph Style Items Natural Natural IntVector IntVector ContributionVector
       (Listof widening)))
(define (expansion-sites para style items first last advances gaps raw-gap-terms)
  (define count (vector-length advances))
  (append
   (for/list : (Listof widening)
     ([offset : Natural (in-range count)]
      #:when (and (line-word-space? (vector-ref items (+ first offset)))
                  (> offset 0)
                  (< offset (sub1 count))))
     (widening 'advance offset (word-space-ceiling (item-em (vector-ref items (+ first offset)))) 1
               (item-em (vector-ref items (+ first offset)))))
   (append*
    (for/list : (Listof (Listof widening))
      ([index : Positive-Integer (in-range 1 count)])
      (define before (trailing-edge (vector-ref items (+ first (sub1 index)))))
      (define after (vector-ref items (+ first index)))
      (define em (boundary-em (vector-ref raw-gap-terms index) before after))
      (define before-class (expansion-class para style before))
      (define after-class (expansion-class para style (spacing-after para style before-class after)))
      (define found (expansion-of before-class after-class em))
      (define ceiling
        (table-five-withholds-expansion
         style em
         (latin-ceiling style before-class after-class em found)))
      (cond
        [(or (line-sign? para before) (line-sign? para after)) '()]
        [(or (collapsed-here? items first count index) (after-head-space? items first count index))
         '()]
        [(same-complex? before after) '()]
        [(and (= (item-class before) 27)
              (= (item-class after) 13)
              (quantity-or-numeral? para before))
         '()]
        [(and (= (item-class before) 8)
              (= (item-class after) 8)
              (equal? (inseparable-kind style (single-key para before))
                      (inseparable-kind style (single-key para after))))
         '()]
        [(and (not ceiling) (latin-coordinate? before-class after-class)) '()]
        [(and (= (item-class before) 27)
              (= (item-class after) 27)
              (answer-is? style "adjustment.expansion_order" "implementation"))
        (list (widening 'gap index #f 4 em))]
        [else
         (define found-stage (expansion-stage found))
         (define staged : (Option widening)
           (and found-stage (widening 'gap index ceiling found-stage em)))
         (define room
           (or (not staged)
               (not ceiling)
               (positive? (- ceiling (open-current advances gaps staged)))))
         (append (if (and staged room) (list staged) '())
                 (if (and (expansion-residual? found) room)
                     (list (widening 'gap index #f 4 em))
                     '()))])))))

(: boundary-em (-> (Listof contribution) item item Positive-Integer))
(define (boundary-em terms before after)
  (cond
    [(null? terms) (item-em before)]
    [(eq? (contribution-owner (car terms)) 'after) (item-em after)]
    [else (item-em before)]))

(: latin-coordinate? (-> Integer Integer Boolean))
(define (latin-coordinate? before after)
  (or (and (= before 19) (= after 27)) (and (= before 27) (= after 19))))

(: latin-ceiling (-> Style Integer Integer Positive-Integer expansion (Option Integer)))
(define (latin-ceiling style before after em found)
  (cond
    [(not (latin-coordinate? before after)) (expansion-ceiling found)]
    [(answer-is? style "adjustment.japanese_latin_expansion_ceiling" "rigid") #f]
    [(answer-is? style "adjustment.japanese_latin_expansion_ceiling" "third-em") (third-em em)]
    [else (expansion-ceiling found)]))

(: closes-structure? (-> item Boolean))
(define (closes-structure? one)
  (let ([found (item-structure one)])
    (and (warichu-context? found)
         (not (warichu-context-text? found))
         (warichu-context-last? found))))

(: same-complex? (-> item item Boolean))
(define (same-complex? before after)
  (or (and (item-complex before) (equal? (item-complex before) (item-complex after)))
      (same-part? before after)))

(: collapsed-here? (-> Items Natural Natural Natural Boolean))
(define (collapsed-here? items first count index)
  (: collapsed? (-> Natural Boolean))
  (define (collapsed? offset)
    (and (or (= offset 0) (= offset (sub1 count)))
         (word-space? (vector-ref items (+ first offset)))))
  (or (and (positive? index) (collapsed? (sub1 index))) (collapsed? index)))

;;; Whether the item at `first`, standing first on its line, sets nothing at the line head: §B.2 note 13's Western word space, or §3.1.6's own one em (docs/decisions/nothing-before-the-line-head.md).
(: sets-nothing-at-line-head? (-> Items Natural Boolean))
(define (sets-nothing-at-line-head? items first)
  (or (word-space? (vector-ref items first)) (carried-one-em? items first)))

;;; Whether the boundary before offset `index` is the one *after* a space the line head collapsed, which `sets-nothing-at-line-head?` names.
;;;
;;; §B.2 note 13 takes the space itself out of the line, and at the line head it takes the boundary beside it too: what the first character of the line then has before it is the head of the line and not a space of any width.
;;; At the line end the boundary is left alone -- the character before the space still has whatever Table 1 states after it, which is how a closing bracket keeps its half em when a word space follows it onto the line end.
;;; §3.1.6's tentsuki says the same of the ideographic space its own first Note names: a line head the em was not carried to is a head, not a head plus whatever Table 1 states after a cl-14.
;;; Being the line head, the boundary is no site of either ladder: reduction takes back nothing the line never set there, which would put the line's first character before its origin, and expansion opens nothing there, which would indent a line §3.8.1 sets at its head (docs/decisions/nothing-before-the-line-head.md).
(: after-head-space? (-> Items Natural Natural Natural Boolean))
(define (after-head-space? items first count index)
  (and (> count 1)
       (= index 1)
       (sets-nothing-at-line-head? items first)))

(struct center-plan ([sign : Natural] [suffix : Integer] [start : Natural]
                     [quota : Integer] [closed : Integer]) #:transparent)

;;; While the center is pinned, two units of spacing move the end by one.
;;; Once the tab closes, each unit moves the end by one.
(: tab-expansion
   (-> paragraph Items Natural IntVector IntVector IntVector IntVector Integer Integer
       (Values Natural (Option center-plan))))
(define (tab-expansion para items first advances gaps fixed pads indent room)
  (define count (vector-length advances))
  (define signs
    (reverse (for/list : (Listof Natural)
               ([i : Natural (in-range count)]
                #:when (line-sign? para (vector-ref items (+ first i))))
               i)))
  (define sign (and (pair? signs) (car signs)))
  (define positions : IntVector (make-vector (add1 count) 0))
  (vector-set! positions 0 (+ indent (vector-ref gaps 0) (vector-ref fixed 0)))
  (for ([i : Natural (in-range count)])
    (vector-set! positions (add1 i)
                 (+ (vector-ref positions i) (vector-ref advances i)
                    (vector-ref gaps (add1 i)) (vector-ref fixed (add1 i)))))
  (: cursor-at (-> Natural Integer))
  (define (cursor-at index) (vector-ref positions index))
  (define ordered (stops-in-order para))
  (: selected (-> Integer (Option tab-stop)))
  (define (selected at)
    (findf (lambda ([s : tab-stop]) (> (tab-stop-position s) at)) ordered))
  (: marker (-> Natural tab-stop (Option Natural)))
  (define (marker index anchor)
    (define character (tab-stop-character anchor))
    (let walk : (Option Natural) ([i : Natural (add1 index)])
      (cond
        [(>= i count) #f]
        [else
         (define one (vector-ref items (+ first i)))
         (define text (source-slice (paragraph-source para) (item-start one) (item-end one)))
         (cond
           [(line-sign? para one) #f]
           [(and character (member character (string->list text))) i]
           [else (walk (add1 i))])])))
  (define cutoff
    (for/fold ([start : Natural 0]) ([i : Natural (in-list signs)])
      (define stop (selected (cursor-at i)))
      (define index
        (and stop (case (tab-stop-alignment stop)
                    [(start) (add1 i)]
                    [(character) (marker i stop)]
                    [else #f])))
      (if (and stop index (= (cursor-at index) (tab-stop-position stop)))
          (max start index) start)))
  (: prefix-start (-> Natural Natural))
  (define (prefix-start index)
    (cond
      [(or (< (cursor-at 0) 0)
           (for/or : Boolean ([i : Natural (in-range (add1 index))])
             (or (< (vector-ref advances i) 0) (< (vector-ref pads (add1 i)) 0)))) index]
      [(or (null? signs) (null? (cdr signs))) 0]
      [else
       (define previous (cadr signs))
       (define anchor (selected (cursor-at previous)))
       (cond
         [(or (not anchor) (zero? (vector-ref advances previous))
              (eq? (tab-stop-alignment anchor) 'start)) (add1 previous)]
         [(eq? (tab-stop-alignment anchor) 'character) (or (marker previous anchor) index)]
         [else index])]))
  (values cutoff
    (and sign (< (add1 sign) count)
       (let ()
         (define cursor (cursor-at sign))
         (define stop (selected cursor))
         (and stop (eq? (tab-stop-alignment stop) 'center)
              (let* ([field (string-after para items first count sign advances gaps fixed pads)]
                     [width (for/sum : Integer ([span : tab-span (in-list field)])
                              (tab-span-advance span))]
                     [gap (vector-ref advances sign)]
                     [origin (+ cursor gap (vector-ref fixed (add1 sign)))])
                (and (>= width 0) (>= gap 0) (= origin (tab-target stop field))
                     (center-plan sign (min (+ room gap) (+ (* 2 room) (if (even? width) -1 0)))
                                  (if (< cursor 0) sign (prefix-start sign))
                                  (- (tab-stop-position stop) cursor 1) (+ room gap)))))))))

(: expand
   (-> paragraph Style Items Natural Natural IntVector IntVector ContributionVector Integer Natural (Option center-plan)
       (Values IntVector IntVector)))
(define (expand para style items first last advances gaps raw-gap-terms room cutoff center)
  (define open-advances : IntVector (vector-copy advances))
  (define open-gaps : IntVector (vector-copy gaps))
  (define trailing? (answer-is? style "adjustment.remainder" "trailing"))
  (: allocate (-> (Listof widening) Integer Integer))
  (define (allocate sites budget)
    (for/fold ([left : Integer budget]) ([stage : Positive-Integer (in-range 1 5)])
      (define here : (Listof widening)
        (filter (lambda ([one : widening]) (= (widening-stage one) stage)) sites))
      (if (or (<= left 0) (null? here))
          left
          (give-out open-advances open-gaps here left trailing?))))
  (: boundary (-> widening Integer))
  (define (boundary one)
    (if (eq? (widening-where one) 'advance) (widening-index one) (sub1 (widening-index one))))
  (define all-sites
    (filter (lambda ([one : widening]) (>= (boundary one) cutoff))
            (expansion-sites para style items first last advances gaps raw-gap-terms)))
  (cond
    [center
     (define sign (center-plan-sign center))
     (define suffix (filter (lambda ([one : widening]) (> (boundary one) sign)) all-sites))
     (define left (allocate suffix (center-plan-suffix center)))
     (when (> left 0)
       (define used (- (center-plan-suffix center) left))
       (define prefix
         (filter (lambda ([one : widening]) (and (>= (boundary one) (center-plan-start center))
                                                 (< (boundary one) sign))) all-sites))
       (allocate prefix (min (center-plan-quota center) (- (center-plan-closed center) used))))]
    [else (allocate all-sites room)])
  (values open-advances open-gaps))

(: open-current (-> IntVector IntVector widening Integer))
(define (open-current advances gaps one)
  (if (eq? (widening-where one) 'advance)
      (vector-ref advances (widening-index one))
      (vector-ref gaps (widening-index one))))

(: open-set! (-> IntVector IntVector widening Integer Void))
(define (open-set! advances gaps one value)
  (if (eq? (widening-where one) 'advance)
      (vector-set! advances (widening-index one) value)
      (vector-set! gaps (widening-index one) value)))

(: give-out (-> IntVector IntVector (Listof widening) Integer Boolean Integer))
(define (give-out advances gaps sites room trailing?)
  (define capacities : (Listof Integer)
    (for/list : (Listof Integer) ([one : widening (in-list sites)])
      (define ceiling (widening-ceiling one))
      (if ceiling (max 0 (- ceiling (open-current advances gaps one))) room)))
  (define shares
    (weighted-shares room (map (lambda ([one : widening]) (widening-em one)) sites)
                     capacities trailing?))
  (for ([one : widening (in-list sites)] [share : Integer (in-list shares)])
    (open-set! advances gaps one (+ (open-current advances gaps one) share)))
  (- room (for/sum : Integer ([share : Integer (in-list shares)]) share)))


(: compose (-> paragraph (Values (Listof line) (Listof Diagnostic))))
(define (compose para)
  (define trims : TrimCollector (make-hash))
  (define contradictions : ContradictionCollector (make-hash))
  (parameterize ([current-trims trims] [current-contradictions contradictions])
    (compose-paragraph para)))

;;; The paragraph's lines and diagnostics, once every check the engine makes of the request has passed.
;;;
;;; The reader has refused what the schema and the paragraph's own shape refuse, resolving the style refuses a contradictory one, building the items reads every construct's annotation, and `validate-tabs` holds §3.6's stops to the line and §3.6.1's count.
;;; Only then is a break stated inside an indivisible construct refused, and it is refused before any line is composed (docs/decisions/construct-break-refusal.md), so a request that is invalid in any other way ends the run rather than being refused.
(: compose-paragraph (-> paragraph (Values (Listof line) (Listof Diagnostic))))
(define (compose-paragraph para)
  (define style (resolve-style (paragraph-style para)))
  (define items
    (normalize-frames para (with-ruby para style (items-of para style))))
  (validate-tabs para)
  (refuse-construct-breaks para)
  (refuse-composition-limits para)
  (define count (vector-length items))
  (cond
    [(zero? count) (values '() '())]
    [else
     (define kinds (break-kinds para items))
     (define alignment (or (paragraph-alignment para) 'justify))
     (define permitted (permitted-breaks para style items kinds))
     (define wanted (paragraph-widow-minimum para))
     (define held (clusters-held para items))
     (define kept (arrange para style items permitted kinds alignment wanted held))
     (lay-out para style items kept alignment
              (and wanted (not (widow-satisfied? kept wanted held))))]))

;;; A reached slot stores the item index, the minimum width through it and the best overrun.
;;; A forbidden start contributes one inspection and no possible predecessor.
(define-type WorkSlot (Option (Pairof Natural (Pairof Integer Integer))))
(define-type Inspection (Pairof Integer Integer))

(: inspect-regular (-> paragraph Style Items Natural Integer (Listof WorkSlot) Alignment ClusterCount Inspection))
(define (inspect-regular para style items index before starts alignment held)
  (define available (paragraph-line-extent para))
  (let: inspect : Inspection ([slots : (Listof WorkSlot) starts]
                              [best : Integer cost-ceiling] [seen : Integer 0])
    (if (null? slots)
        (cons seen best)
        (let* ([slot (car slots)] [remaining (cdr slots)] [paid (add1 seen)])
          (if slot
              (let* ([start (car slot)]
                     [low (- before (car (cdr slot)))]
                     [prior (cdr (cdr slot))]
                     [next (if (zero? best)
                               0
                               (min best
                                    (bounded+ prior
                                      (cost-overrun
                                       (line-cost para style items start index #f alignment 0 #f held)))))])
                (if (< next (line-overrun low available))
                    (cons paid next)
                    (inspect remaining next paid)))
              (inspect remaining best paid))))))

;;; The floor omits the last item.
;;; A mandatory cut starts a new list with the accumulated cost at that boundary.
(: regular-search-work (-> paragraph Style Items BreakMap BreakMap Alignment ClusterCount Integer))
(define (regular-search-work para style items permitted kinds alignment held)
  (define count (vector-length items))
  (let: visit : Integer ([index : Natural 0] [before : Integer 0]
                         [slots : (Listof WorkSlot) (list (cons 0 (cons 0 0)))] [used : Integer 0])
    (if (or (= index count) (> used 8000000))
        used
        (let* ([end (add1 index)]
               [kind (if (= end count) 'mandatory (hash-ref permitted end #f))]
               [own (if (sets-nothing-at-line-head? items index) 0 (item-advance (vector-ref items index)))]
               [through (+ before own)])
          (if kind
              (let* ([result (inspect-regular para style items index before slots alignment held)]
                     [start (cons end (cons through (cdr result)))]
                     [retained (if (eq? kind 'mandatory) (list start) (cons start slots))])
                (visit end through retained (+ used (car result))))
              (visit end through (if (hash-has-key? kinds end) (cons #f slots) slots) used))))))

;;; Sum the cluster lengths of all reachable spans and of those that contain a line tab.
;;; A mandatory break starts a fresh partition while preserving the accumulated charge.
(: paragraph-search-work (-> paragraph Style Items BreakMap BreakMap Alignment ClusterCount Integer))
(define (paragraph-search-work para style items permitted kinds alignment held)
  (define count (vector-length items))
  (define constructs (length (paragraph-constructs para)))
  (let: visit : Integer ([index : Natural 0] [raw : Integer 0] [active : Integer 1]
                         [spans : Integer 0] [tagged : Integer 0] [marked : Integer 0]
                         [used : Integer 0] [special? : Boolean (positive? constructs)])
    (if (= index count)
        (if special? used (regular-search-work para style items permitted kinds alignment held))
        (let* ([end (add1 index)]
               [kind (if (= end count) 'mandatory (hash-ref permitted end #f))]
               [starts (if (or kind (hash-has-key? kinds end)) (add1 raw) raw)]
               [width (held index index)]
               [distance (+ spans (* width active))]
               [tab? (line-sign? para (vector-ref items index))]
               [tabs (if tab? active tagged)]
               [tab-distance (if tab? distance (+ marked (* width tabs)))]
               [total (if kind (+ used starts distance (* active constructs) tabs tab-distance) used)]
               [seen? (or special? tab?)])
          (if (eq? kind 'mandatory)
              (visit end 0 1 0 0 0 total seen?)
              (visit end starts (if kind (add1 active) active) distance tabs tab-distance total seen?))))))

;;; The arrangement composed, in the two searches §3.5.4's widow minimum asks for (docs/decisions/one-geometry-and-the-widow.md).
;;; The minimum is a preference and not a constraint.
;;; The paragraph is arranged first without it, and where that arrangement's last line holds fewer than `wanted` clusters, again with the widow charge in force.
;;; A short last line is bought off by shortening the line before it, which is a paragraph of the same number of lines arranged differently, so the second arrangement is taken only where its last line holds the minimum and it has as many lines as the first.
;;; Otherwise the first one stands, and the answer says its last line is short.
(: arrange
   (-> paragraph Style Items BreakMap BreakMap Alignment (Option Positive-Integer) ClusterCount
       BreakRanges))
(define (arrange para style items permitted kinds alignment wanted held)
  (define work (paragraph-search-work para style items permitted kinds alignment held))
  (define (attempt [minimum : (Option Positive-Integer)] [amount : Integer])
    (refuse-search-work para amount)
    (choose-breaks para style items permitted kinds alignment minimum held))
  (define natural (attempt #f work))
  (define bought
    (and wanted
         (not (widow-satisfied? natural wanted held))
         (let ([found (attempt wanted (+ work work))])
           (and (widow-satisfied? found wanted held)
                (= (length found) (length natural))
                found))))
  (or bought natural))

;;; Whether the last line of an arrangement holds the `wanted` clusters the caller asked for, counted by `held`.
(: widow-satisfied? (-> BreakRanges Positive-Integer ClusterCount Boolean))
(define (widow-satisfied? breaks wanted held)
  (and (pair? breaks)
       (let ([final (last breaks)])
         (>= (held (car final) (cdr final)) wanted))))

;;; How many of the paragraph's own clusters the items `first` through `last` hold, as a procedure of the two.
;;; §3.5.4's "characters" are clusters (docs/decisions/widow-threshold.md), and a tate-chu-yoko run or a furiwake is one item over several of them.
(: clusters-held (-> paragraph Items ClusterCount))
(define (clusters-held para items)
  (define clusters (paragraph-clusters para))
  (define total (vector-length clusters))
  (define count (vector-length items))
  (define before : (Vectorof Natural) (make-vector (add1 count) total))
  (for/fold ([at : Natural 0])
            ([one : item (in-vector items)] [index : Natural (in-naturals)])
    (define reached
      (let: skip : Natural ([at : Natural at])
        (if (and (< at total) (< (cluster-start (vector-ref clusters at)) (item-start one)))
            (skip (add1 at))
            at)))
    (vector-set! before index reached)
    reached)
  (lambda ([first : Natural] [last : Natural])
    (max 0 (- (vector-ref before (add1 last)) (vector-ref before first)))))

(: ornament-members (-> ornament item Natural (Listof ornament-base)))
(define (ornament-members one found index)
  (define turned? (eq? (item-kind found) 'tate-chu-yoko))
  (define selected? (if turned?
                        (< (ornament-start one) (item-end found))
                        (<= (ornament-start one) (item-start found))))
  (cond
    [(or (not selected?) (>= (item-start found) (ornament-end one))) '()]
    [(and turned? (eq? (ornament-kind one) 'emphasis-dots))
     (for/list : (Listof ornament-base)
       ([part : piece (in-list (item-members found))]
        #:when (<= (ornament-start one) (piece-start part) (piece-end part) (ornament-end one)))
       (ornament-base index (piece-start part) (item-advance found) (piece-size part)))]
    [else (list (ornament-base index (item-start found) (item-advance found) (item-size found)))]))

(: ornament-containing (-> (Listof ornament) Natural (Option ornament)))
(define (ornament-containing ornaments offset)
  (let walk ([rest : (Listof ornament) ornaments])
    (cond
      [(null? rest) #f]
      [(and (>= offset (ornament-start (car rest))) (< offset (ornament-end (car rest))))
       (car rest)]
      [else (walk (cdr rest))])))


(struct ruby-footprint ([owner : Natural] [low : Integer] [high : Integer]) #:transparent)

(: ruby-base-advances (-> paragraph Style Items (Listof run) IntVector))
(define (ruby-base-advances para style items runs)
  (define count (vector-length items))
  (define advances : IntVector
    (for/vector : IntVector ([one : item (in-vector items)])
      (if (line-sign? para one) 0 (item-advance one))))
  (cond
    [(zero? count) advances]
    [else
     (define-values (spots _widths) (warichu-layout para style items 0 (sub1 count)))
     (for ([association : run (in-list runs)])
       (define footprints : (HashTable Natural ruby-footprint) (make-hasheqv))
       (for ([one : item (in-vector items)] [index : Natural (in-naturals)]
             #:when (and (>= (item-start one) (run-base-start association))
                         (< (item-start one) (run-base-end association))))
         (define found (hash-ref spots index #f))
         (when found
           (define low (spot-inline found))
           (define high (chk+ low (spot-advance found)))
           (hash-update! footprints (spot-run found)
                         (lambda ([previous : ruby-footprint])
                           (ruby-footprint index (min low (ruby-footprint-low previous))
                                           (max high (ruby-footprint-high previous))))
                         (lambda () (ruby-footprint index low high)))
           (vector-set! advances index 0)))
       (for ([footprint : ruby-footprint (in-hash-values footprints)])
         (vector-set! advances (ruby-footprint-owner footprint)
                      (chk- (ruby-footprint-high footprint) (ruby-footprint-low footprint)))))
     advances]))

(: with-ruby (-> paragraph Style Items Items))
(define (with-ruby para style items)
  (define constructs (ruby-constructs para style))
  (define ornaments (ornament-constructs para))
  (cond
    [(null? (paragraph-constructs para)) items]
    [else
     (define count (vector-length items))
     (define marks : (HashTable Natural ruby-mark) (make-hasheqv))
     (for ([one : ruby (in-list constructs)])
       (for ([piece : run (in-list (ruby-runs one))] [rank : Natural (in-naturals)])
         (for ([index : Natural (in-range count)])
           (define found (vector-ref items index))
           (define previous (hash-ref marks index #f))
           (when (and (>= (item-start found) (run-base-start piece))
                      (< (item-start found) (run-base-end piece))
                      (annotation-precedes? (eq? (item-kind found) 'tate-chu-yoko)
                                            (and previous (ruby-index (ruby-mark-construct previous)))
                                            (ruby-index one)))
             (hash-set! marks index (ruby-mark one rank))))))
     (define reclassified : Items
       (for/vector : Items ([one : item (in-vector items)] [index : Natural (in-naturals)])
         (define found (hash-ref marks index #f))
         (cond
           [(not found) one]
           [else
            (define construct (ruby-mark-construct found))
            (struct-copy item one
                         [class (ruby-class-of construct)]
                         [complex (if (eq? (ruby-kind construct) 'jukugo)
                                      (group 'ruby (ruby-index construct) #f)
                                      (group 'ruby (ruby-index construct) (ruby-mark-part found)))])])))
     (define ornamented
       (normalize-frames
        para
        (for/vector : Items
         ([one : item (in-vector reclassified)] [_index : Natural (in-naturals)])
         (define found (ornament-containing ornaments (item-start one)))
         (define previous (item-complex one))
         (cond
           [(or (not found)
                (not (annotation-precedes? (eq? (item-kind one) 'tate-chu-yoko)
                                          (and previous (group-index previous))
                                          (ornament-index found)))) one]
           [else
            (define name
              (if (eq? (ornament-kind found) 'emphasis-dots)
                  (group 'ornament (ornament-index found) (item-start one))
                  (group 'ornament (ornament-index found) #f)))
            (struct-copy item one
                         [class (if (eq? (ornament-kind found) 'reference-mark) 20 21)]
                         [complex name])]))))
     (define separations : (HashTable Natural Integer) (make-hasheqv))
     (define tails : (HashTable Natural Integer) (make-hasheqv))
     (define before-shares : (HashTable Natural Integer) (make-hasheqv))
     (define after-shares : (HashTable Natural Integer) (make-hasheqv))
     (define held-before : (HashTable Natural Integer) (make-hasheqv))
     (define held-after : (HashTable Natural Integer) (make-hasheqv))
     (define pending : (HashTable Natural (List Natural Natural plan)) (make-hasheqv))
     (define tabbed?
       (for/or : Boolean ([a : item (in-vector ornamented)]) (line-sign? para a)))
     (define attachments : (HashTable Natural (Listof attachment)) (make-hasheqv))
     (for ([one : ornament (in-list ornaments)])
       (define bases : (Vectorof ornament-base)
         (for*/vector : (Vectorof ornament-base)
           ([index : Natural (in-range count)]
            [base : ornament-base (in-list (ornament-members one (vector-ref ornamented index) index))])
           base))
       (when (positive? (vector-length bases))
         (for ([piece : attachment (in-list (plan-ornament one bases))])
           (hash-update! attachments (attachment-anchor piece)
                         (lambda ([standing : (Listof attachment)]) (cons piece standing))
                         (lambda () '())))))
     (for ([one : ruby (in-list constructs)])
       (define base-advances (ruby-base-advances para style ornamented (ruby-runs one)))
       (define leading : (HashTable Natural Integer) (make-hasheqv))
       (define trailing : (HashTable Natural Integer) (make-hasheqv))
       (for ([held : cluster (in-vector (paragraph-clusters para))])
         (define ordinary
           (ordinary-class (paragraph-source para) held (paragraph-frame para)
                           (paragraph-writing-mode para) style))
         (hash-set! leading (cluster-start held) ordinary)
         (hash-set! trailing (cluster-end held) ordinary))
       (define bases : (Vectorof base)
         (for/vector : (Vectorof base)
           ([index : Natural (in-range count)]
            #:when (let ([found (vector-ref ornamented index)])
                     (and (>= (item-start found) (ruby-start one))
                          (< (item-start found) (ruby-end one)))))
           (define found (vector-ref ornamented index))
           (base index (item-start found) (vector-ref base-advances index)
                 (hash-ref leading (item-start found))
                 (hash-ref trailing (item-end found)))))
       (when (positive? (vector-length bases))
         (define first-index (base-index (vector-ref bases 0)))
         (define last-index (base-index (vector-ref bases (sub1 (vector-length bases)))))
         (define ordinary
           (plan-ruby one bases
                      (lambda ([em : Positive-Integer])
                        (hang-before para style ornamented first-index em))
                      (lambda ([em : Positive-Integer])
                        (hang-after para style ornamented last-index em))
                      style (paragraph-writing-mode para)))
         (define group-index-at-start (warichu-of (vector-ref ornamented first-index)))
         (define found
           (if (and tabbed? group-index-at-start
                    (equal? group-index-at-start (warichu-of (vector-ref ornamented last-index))))
               (plan-parallel one bases ordinary)
               ordinary))
         (hash-set! pending (ruby-index one) (list first-index last-index found))
         (define (combine [standing : Integer] [amount : Integer]) : Integer
           (if (base-plan? found) (chk+ standing amount) (max standing amount)))
         (for ([(index amount) (in-hash (plan-separations found))])
           (hash-update! (if (base-plan? found) before-shares separations) index
                         (lambda ([standing : Integer]) (combine standing amount)) (lambda () 0)))
         (for ([(index amount) (in-hash (plan-tails found))])
           (hash-update! (if (base-plan? found) after-shares tails) index
                         (lambda ([standing : Integer]) (combine standing amount)) (lambda () 0)))
         (define (hold [held : (HashTable Natural Integer)] [index : Natural] [side : Side]
                       [neighbor : Integer]) : Void
           (define past (hash-ref (plan-reaches found) side #f))
           (when (and past (< -1 neighbor count))
             (define under (space-under (item-class (vector-ref ornamented neighbor)) side past))
             (hash-set! held index (max under (hash-ref held index (lambda () 0))))))
         (hold held-before first-index 'before (sub1 first-index))
         (hold held-after last-index 'after (add1 last-index))))
     (for ([(index amount) (in-hash before-shares)])
       (hash-update! separations index (lambda ([n : Integer]) (chk+ n amount)) (lambda () 0)))
     (for ([(index amount) (in-hash after-shares)])
       (hash-update! tails index (lambda ([n : Integer]) (chk+ n amount)) (lambda () 0)))
     (for ([one : ruby (in-list constructs)] #:when (hash-has-key? pending (ruby-index one)))
       (define entry (hash-ref pending (ruby-index one)))
       (define first-index (car entry))
       (define last-index (cadr entry))
       (define found (caddr entry))
       (define extra
         (if (reading-plan? found)
             (for/fold ([sum : Integer 0]) ([i : Natural (in-range first-index last-index)])
               (chk+ sum (max (hash-ref tails i (lambda () 0))
                              (hash-ref separations (add1 i) (lambda () 0)))))
             0))
       (define marks-to-place
         (if (and (reading-plan? found) (positive? extra))
             ((reading-plan-position found) extra)
             (plan-attachments found)))
       (for ([piece : attachment (in-list marks-to-place)])
         (hash-update! attachments (attachment-anchor piece)
                       (lambda ([standing : (Listof attachment)]) (cons piece standing))
                       (lambda () '()))))
     (for/vector : Items ([one : item (in-vector ornamented)] [index : Natural (in-naturals)])
       (struct-copy item one
                    [separation (hash-ref separations index (lambda () 0))]
                    [tail (hash-ref tails index (lambda () 0))]
                    [held-before (hash-ref held-before index (lambda () 0))]
                    [held-after (hash-ref held-after index (lambda () 0))]
                    [attachments (reverse (hash-ref attachments index (lambda () '())))]))]))

(: hang-before (-> paragraph Style Items Natural Positive-Integer Integer))
(define (hang-before para style items index em)
  (cond
    [(zero? index)
     (if (answer-is? style "ruby.overhang_indent" "prohibited")
         0
         (max 0 (paragraph-first-line-indent para)))]
    [else
     (define neighbor (vector-ref items (sub1 index)))
     (character-hang (item-class neighbor) (item-script para neighbor) 'before style em
                     (hang-space (pair-contributions para style neighbor (vector-ref items index))
                                 'before)
                     (item-advance neighbor))]))

(: hang-after (-> paragraph Style Items Natural Positive-Integer Integer))
(define (hang-after para style items index em)
  (cond
    [(>= (add1 index) (vector-length items)) 0]
    [else
     (define neighbor (vector-ref items (add1 index)))
     (character-hang (item-class neighbor) (item-script para neighbor) 'after style em
                     (hang-space (pair-contributions para style (vector-ref items index) neighbor)
                                 'after)
                     (item-advance neighbor))]))

(: hang-space (-> (Listof contribution) Side Integer))
(define (hang-space terms owner)
  (for/fold ([sum 0]) ([one (in-list terms)]
                       #:when (and (contribution-hang? one) (eq? (contribution-owner one) owner)))
    (chk+ sum (contribution-amount one))))

(: item-script (-> paragraph item (Option String)))
(define (item-script para one)
  (define text (source-slice (paragraph-source para) (item-start one) (item-end one)))
  (and (= (string-length text) 1) (script-of (char->integer (string-ref text 0)))))

(: permitted-breaks (-> paragraph Style Items BreakMap BreakMap))
(define (permitted-breaks para style items kinds)
  (define count (vector-length items))
  (for/hash : BreakMap
    ([index : Positive-Integer (in-range 1 count)]
     #:when (let ([kind (hash-ref kinds index #f)])
              (or
               (and (line-sign? para (vector-ref items index))
                    (not (tab-cut-blocked? para items index)))
               (and kind
                    (or (eq? kind 'mandatory)
                        (breakable? para style
                                    (vector-ref items (sub1 index))
                                    (vector-ref items index)))))))
    (values index (hash-ref kinds index (lambda () 'allowed)))))

;;; The arrangement docs/decisions/line-break-cost.md's search reads back from the last boundary: wherever no sum reaches the ceiling, the admissible one of least cost, and among equals the one whose last line begins earliest.
;;;
;;; One node per prefix length: node k means the first k items are placed, and a line runs items [start, end) ending at the boundary numbered `end`.
;;; A node is reached when some line ends at it from a reached start, and `costs` holds #f for one that is not: reaching a candidate is a flag, and no cost stands for it.
;;; Every reached start from the last mandatory boundary up is weighed for every end and none is skipped on a bound, so this is the page's search run in full, and the floor the page states for a search that prunes asks nothing of it.
;;; Relaxing each node over an ascending `start` and replacing its cost only with a strictly smaller one keeps the smallest start among those of least cost, which is the page's tie rule, the triple it compares, whatever order the starts are tried in.
;;; A paragraph whose one-line arrangement is among the cheapest is one line (docs/decisions/adjustment-preference.md).
;;; `wanted` is the widow minimum the second search charges the last line against, and #f in the first.
(: choose-breaks
   (-> paragraph Style Items BreakMap BreakMap Alignment (Option Positive-Integer) ClusterCount
       BreakRanges))
(define (choose-breaks para style items permitted kinds alignment wanted held)
  (define count (vector-length items))
  (cond
    [(zero? count) '()]
    [else
     (define costs : (Vectorof (Option cost)) (make-vector (add1 count) #f))
     (define previous : (Vectorof Natural) (make-vector (add1 count) 0))
     (vector-set! costs 0 zero-cost)
     (for ([end : Positive-Integer (in-range 1 (add1 count))])
       (define ends-here? (= end count))
       (define kind (and (not ends-here?) (hash-ref permitted end #f)))
       (when (or ends-here? kind)
         (define charged (break-charges para items end (eq? kind 'discretionary)))
         (for ([start : Natural (in-range (lowest-start kinds end) end)])
           (define prefix (vector-ref costs start))
           (when prefix
             (define here
               (cost-add prefix
                         (line-cost para style items start (sub1 end) ends-here? alignment
                                    charged wanted held)))
             (define kept (vector-ref costs end))
             (when (or (not kept) (cost<? here kept))
               (vector-set! costs end here)
               (vector-set! previous end start))))))
     (let: walk : BreakRanges ([end : Natural count] [out : BreakRanges '()])
       (cond
         [(zero? end) out]
         [else
          (define start (vector-ref previous end))
          (walk start (cons (cons start (sub1 end)) out))]))]))

;;; The lowest start a line ending at boundary `end` may have.
;;; A line may not span a break the caller made mandatory, so it begins no earlier than the last mandatory boundary before `end`.
(: lowest-start (-> BreakMap Positive-Integer Natural))
(define (lowest-start kinds end)
  (let: walk : Natural ([at : Natural (sub1 end)])
    (cond
      [(<= at 0) 0]
      [(eq? (hash-ref kinds at #f) 'mandatory) at]
      [else (walk (sub1 at))])))

;;; What the line of items `first` through `last` costs, as the pair docs/decisions/line-break-cost.md states: how far it runs past the measure, and everything else.
;;; `charged` is what the break the line ends at costs, and the last line pays the widow charge against `wanted` in the second search.
(: line-cost
   (-> paragraph Style Items Natural Natural Boolean Alignment Integer
       (Option Positive-Integer) ClusterCount cost))
(define (line-cost para style items first last last-line? alignment charged wanted held)
  (define found
    (measure-line para style items first last (= first 0) last-line? alignment))
  (define measure (paragraph-line-extent para))
  (define width (costed-width found measure))
  (define parts (shortfall-parts width measure (extent-inline (paragraph-size para))))
  (define badness
    (line-badness parts last-line? (answer-is? style "adjustment.preference" "even-texture")))
  (cost (line-overrun width measure)
        (bounded+ (bounded+ badness charged)
                  (if (and last-line? wanted) (widow-charge wanted (held first last)) 0))))

;;; The width *W* a line is costed at, or #f for a line that keeps a tab sign with no stop left and so cannot be measured.
;;; *W* is what the line comes to once the reduction it can make is spent and a full stop or comma at its end has hung, before anything is expanded: `measure-line` records it as how far past the measure the line runs, or as how far short of the measure it came before §3.8.4 opened it out.
;;; Expansion never enters it, so a line's alignment takes no part in what it costs.
(: costed-width (-> shape Integer (Option Integer)))
(define (costed-width found measure)
  (cond
    [(shape-cut found) #f]
    [(positive? (shape-overrun found)) (+ measure (shape-overrun found))]
    [else (- measure (shape-slack found))]))

;;; What a break at boundary `end` costs whichever line ends there: the discretionary charge where the caller declared it discretionary, a warichu charge for each warichu it falls strictly inside, and a formula charge where it falls strictly inside an independent formula line.
;;; The final boundary is the end of the text, which no construct holds strictly inside, and the caller cannot declare it discretionary, so the last line pays none of them.
(: break-charges (-> paragraph Items Positive-Integer Boolean Integer))
(define (break-charges para items end discretionary?)
  (define offset (boundary-offset items end))
  (bounded+ (bounded+ (if discretionary? discretionary-charge 0) (warichu-charges para offset))
            (formula-break-charge para offset)))

;;; The byte offset of boundary `end`: the start of the item after it, or the end of the last item at the final boundary.
(: boundary-offset (-> Items Positive-Integer Natural))
(define (boundary-offset items end)
  (when (zero? (vector-length items))
    (fail-input "internal.boundary: an empty item vector has no boundary"))
  (if (< end (vector-length items))
      (item-start (vector-ref items end))
      (item-end (vector-ref items (sub1 (vector-length items))))))

;;; §3.4.3's balance (docs/decisions/stacked-structure-geometry.md): for each warichu whose byte range strictly contains `offset`, the charge on how many more of its clusters stand on one side of the break than on the other.
;;; A break inside nested warichu pays once for each of them, on any line, and the charge counts clusters and not advances.
(: warichu-charges (-> paragraph Natural Integer))
(define (warichu-charges para offset)
  (for/fold ([sum : Integer 0])
            ([each : construct (in-list (paragraph-constructs para))]
             #:when (and (eq? (construct-kind each) 'warichu)
                         (< (construct-start each) offset (construct-end each))))
    (define-values (before after)
      (for/fold ([before : Natural 0] [after : Natural 0])
                ([one : cluster (in-vector (paragraph-clusters para))]
                 #:when (and (>= (cluster-start one) (construct-start each))
                             (< (cluster-start one) (construct-end each))))
        (if (< (cluster-start one) offset)
            (values (add1 before) after)
            (values before (add1 after)))))
    (bounded+ sum (warichu-charge before after))))

;;; §3.7.4's Note: "In an independent formula line, when there are more than one place where the line can be broken the first priority is before the math symbols (cl-17), and the next is before the math operators (cl-18)."
;;; A break strictly inside a formula that spans the whole paragraph is charged by the class Appendix A lists the character after it in, and a break elsewhere nothing.
;;; The character after it is the cluster that begins at the break, asked by `math-token-class`, which is the test that sets a formula's cluster one em wide, so a cluster of more than one scalar is neither, whatever its first scalar is (docs/decisions/line-break-cost.md).
(: formula-break-charge (-> paragraph Natural Integer))
(define (formula-break-charge para offset)
  (cond
    [(for/or : Boolean ([each : construct (in-list (formula-constructs para))])
       (and (display-formula? each para) (< (construct-start each) offset (construct-end each))))
     (formula-charge (math-token-class (cluster-text para (cluster-at para offset))))]
    [else 0]))

;;; The paragraph's cluster that begins at byte `offset`, which every boundary between two items is.
(: cluster-at (-> paragraph Natural cluster))
(define (cluster-at para offset)
  (define clusters (paragraph-clusters para))
  (let walk ([index : Natural 0])
    (cond
      [(= index (vector-length clusters))
       (fail-input "internal.boundary: no cluster starts at ~a" offset)]
      [(= (cluster-start (vector-ref clusters index)) offset)
       (vector-ref clusters index)]
      [else (walk (add1 index))])))


(struct strip ([first : Integer] [end : Integer] [left : Integer] [right : Integer] [heading? : Boolean]) #:transparent)
(define-type Images (Listof (Pairof picture Integer)))
(struct marked-line ([id : String] [item : line] [note : measured-note] [surplus : Integer]) #:transparent)
(struct table-part ([item : measured-table] [column : Integer] [first : Integer] [end : Integer]
                    [at : Integer] [depth : Integer] [caption? : Boolean] [header? : Boolean] [last? : Boolean])
  #:transparent)
(struct placed-picture ([item : picture] [column : Integer] [at : Integer] [label : String]) #:transparent)
(struct movable ([slot : Integer] [source : Natural] [lines : Integer]) #:transparent)
(struct page-cut ([source : Natural] [span : BreakRange] [column : Integer] [slot : Integer] [inset : Integer]
                  [measure : Positive-Integer] [images : Images]
                  [notes : (Listof (Pairof Integer marked-line))] [tables : (Listof table-part)] [charge : Integer]
                  [plates : (Listof placed-picture)] [shift : (Option (Pairof Integer Integer))]) #:transparent)
(struct span-area ([start : Integer] [end : Integer] [stop : Integer]) #:transparent)
(define-type ColumnCounts (Listof (Pairof Integer Integer)))
(struct column-history ([loose : ColumnCounts] [fixed : (Option (Pairof Integer Integer))]
                        [walls : (Listof span-area)]) #:transparent)
(define clear-columns (column-history '() #f '()))
(struct body-turn ([left : Integer] [limit : Integer] [top : Integer] [height : Integer] [count : Integer]) #:transparent)
(struct page-state ([source : Natural] [start : Natural] [column : Integer] [slot : Integer] [total : Integer]
                    [active : (Listof strip)] [pending : (Listof Integer)]
                    [taken : Integer] [advance : Integer] [keep? : Boolean] [room : (Option Integer)] [split? : Boolean]
                    [trail : (Listof movable)] [booked : (Option (Pairof Integer Integer))] [columns : column-history]
                    [sides : (Option (Pairof Integer (Listof marked-line)))]) #:transparent)
(struct page-path ([price : cost] [space : Integer] [cuts : (Listof page-cut)]) #:transparent)
(struct ticket ([state : page-state] [price : cost] [space : Integer]) #:transparent)
(struct paginated ([cuts : (Listof page-cut)] [lines : (Listof line)]
                   [reports : (Listof Diagnostic)]) #:transparent)

(: reserved-end (-> page-state Integer))
(define (reserved-end state)
  (for/fold ([edge : Integer (page-state-slot state)]) ([band (in-list (page-state-active state))])
    (max edge (strip-end band))))

(: heading-start (-> page-grid Integer String Integer))
(define (heading-start grid start boundary)
  (define capacity (page-grid-lines grid))
  (define per-page (* capacity (page-grid-columns grid)))
  (define (align [step : Integer]) : Integer
    (* step (quotient (+ start (sub1 step)) step)))
  (define first (align per-page))
  (define recto? (even? (quotient first per-page)))
  (cond
    [(string=? boundary "auto") start]
    [(string=? boundary "column") (align capacity)]
    [(or (and (string=? boundary "recto") (not recto?))
         (and (string=? boundary "verso") recto?)) (+ first per-page)]
    [else first]))

(: heading-origin (-> page-grid Integer block-heading (Option Integer)))
(define (heading-origin grid initial heading)
  (define start (heading-start grid initial (block-heading-boundary heading)))
  (define span (block-heading-span heading))
  (define capacity (page-grid-lines grid))
  (define (fits? [slot : Integer]) : Boolean
    (define remaining (- capacity (remainder slot capacity)))
    (or (< span remaining)
        (and (= span remaining) (not (block-heading-move-even? heading))
             (= (page-grid-columns grid) 1) (eq? (page-grid-mode grid) 'vertical-rl)
             (odd? (quotient slot capacity)))))
  (define first
    (if (or (fits? start) (not (string=? (block-heading-boundary heading) "auto")))
        start (+ start (- capacity (remainder start capacity)))))
  (and (fits? first) first))

(: page-depth (-> page-grid Integer))
(define (page-depth grid)
  (+ (page-grid-em grid) (* (sub1 (page-grid-lines grid)) (page-grid-line-step grid))))

(: vacancy (-> page-grid Integer (Option Integer) Integer))
(define (vacancy grid used room)
  (define step (page-grid-line-step grid))
  (define available (or room (page-depth grid)))
  (if (zero? used) available
      (+ (- available (* used step)) (if room 0 (- step (page-grid-em grid))))))

(define-type SideRows (Listof (Pairof Integer marked-line)))
(define-type SideQueue (Option (Pairof Integer (Listof marked-line))))

;;; Fill one column, charging the separator only for its first note.
(: side-prefix (-> page-grid Integer Integer (Option Integer) SideRows (Listof marked-line)
                   (Values (Option Integer) SideRows (Listof marked-line))))
(define (side-prefix grid column used left placed rows)
  (cond
    [(null? rows) (values left placed '())]
    [else
     (define row (car rows))
     (define depth (line-block-extent (marked-line-item row)))
     (define after (- (or left (page-depth grid)) depth (quotient (add1 depth) 2) (if left 0 2)))
     (if (negative? (vacancy grid used after))
         (values left placed rows)
         (side-prefix grid column used after (cons (cons column row) placed) (cdr rows)))]))

(: side-destination (-> Integer Integer Integer))
(define (side-destination columns at)
  (define page (quotient at columns))
  (sub1 (* columns (+ 1 page (remainder page 2)))))

(define-type ClosedColumns (HashTable Integer Integer))
(: release-sides (-> ClosedColumns page-grid (Listof marked-line) Integer Integer Boolean Boolean
                     page-state page-cut (Listof page-cut)
                     (Values page-state page-cut (Listof page-cut))))
(define (release-sides closed grid marks from to forced? finish? state cut history)
  (define base (page-state-column state))
  (define used (reserved-end state))
  (define columns (page-grid-columns grid))
  (define pending (page-state-sides state))
  (define target (if pending (car pending) (side-destination columns base)))
  (define fresh
    (for/list : (Listof marked-line) ([row (in-list marks)]
              #:when (let ([at (measured-note-offset (marked-line-note row))]) (and (<= from at) (< at to))))
      row))
  (define rows (if pending (append (cdr pending) fresh) fresh))
  (define shifts : (HashTable Integer Integer) (make-hash))
  (define (move [entry : page-cut]) : page-cut
    (define items
      (for/list : SideRows ([address (in-list (page-cut-notes entry))])
        (define column (car address))
        (define space (hash-ref shifts column #f))
        (if space (cons column (struct-copy marked-line (cdr address) [surplus space])) address)))
    (struct-copy page-cut entry [notes items]))
  (define (result [at : page-state] [placed : SideRows] [charge : Integer] [later : SideQueue])
    : (Values page-state page-cut (Listof page-cut))
    (define output (struct-copy page-cut cut [notes (reverse placed)] [charge charge]))
    (values (struct-copy page-state at [sides later])
            (if forced? (move output) output)
            (if forced? (map move history) history)))
  (define (carry [at : page-state] [ordinal : Integer] [remaining : (Listof marked-line)]
                 [placed : SideRows] [paid : Integer])
    : (Values page-state page-cut (Listof page-cut))
    (define-values (room next rest) (side-prefix grid ordinal 0 #f placed remaining))
    (define free (vacancy grid 0 room))
    (define cost (if forced? (+ paid (* free free)) paid))
    (when forced? (hash-set! shifts ordinal free))
    (cond
      [(pair? rest)
       (carry at (if forced? (add1 ordinal) (side-destination columns (add1 ordinal))) rest next cost)]
      [else
       (define final
         (if forced?
             (struct-copy page-state at [column ordinal] [slot (page-grid-lines grid)] [room #f] [active '()] [trail '()])
             at))
       (result final next cost #f)]))
  (let visit : (Values page-state page-cut (Listof page-cut))
      ([ordinal : Integer target] [remaining : (Listof marked-line) rows] [placed : SideRows '()])
    (cond
      [(and (< ordinal base) (pair? remaining))
       (define height (hash-ref closed ordinal (lambda () 0)))
       (define-values (_ next rest) (side-prefix grid ordinal height #f placed remaining))
       (visit (side-destination columns (add1 ordinal)) rest next)]
      [else
       (define-values (room next rest)
         (if (or forced? (= ordinal base))
             (side-prefix grid base used (page-state-room state) placed remaining)
             (values (page-state-room state) placed remaining)))
       (define free (vacancy grid used room))
       (define after (struct-copy page-state state [room room]))
       (define price (page-cut-charge cut))
       (define dest (if (> ordinal base) ordinal (side-destination columns (add1 base))))
       (when (and forced? room) (hash-set! shifts base free))
       (cond
         [(null? rest) (result after next price #f)]
         [forced? (carry after (* columns (add1 (quotient base columns))) rest next (+ price (* free free)))]
         [finish? (carry after dest rest next price)]
         [else (result after next price (cons dest rest))])])))

(: release-notes (-> page-grid (Listof marked-line) Integer Integer (Pairof page-state page-cut)
                     (Option (Pairof page-state page-cut))))
(define (release-notes grid marks from to item)
  (define state (car item))
  (define cut (cdr item))
  (define used (reserved-end state))
  (define base (page-state-column state))
  (define available (page-state-room state))
  (and (>= (vacancy grid used available) 0)
       (let reserve : (Pairof page-state page-cut)
         ([pending : (Listof marked-line) marks] [column : Integer base]
          [edge : Integer used] [left : (Option Integer) available]
          [cost : Integer 0] [placed : (Listof (Pairof Integer marked-line)) '()])
         (cond
           [(null? pending)
            (define next
              (if (= base column) (struct-copy page-state state [room left])
                  (struct-copy page-state state [room left] [slot edge] [column column] [active '()] [split? #t])))
            (cons next (struct-copy page-cut cut [notes (reverse placed)] [charge cost]))]
           [else
            (define row (car pending))
            (define mark (marked-line-note row))
            (define depth (line-block-extent (marked-line-item row)))
            (define amount (+ depth (quotient (add1 depth) 2)))
            (define after (- (or left (page-depth grid)) amount (if left 0 2)))
            (cond
              [(not (and (<= from (measured-note-offset mark)) (< (measured-note-offset mark) to)))
               (reserve (cdr pending) column edge left cost placed)]
              [(>= (vacancy grid edge after) 0)
               (reserve (cdr pending) column edge after cost (cons (cons column row) placed))]
              [else
               (define slack (vacancy grid edge left))
               (define dest (after-reserved state column edge left))
               (reserve pending dest (span-floor state dest) #f
                        (+ cost (* (- dest column) slack slack)) placed)])]))))

(: release-tables (-> ClosedColumns page-grid (Listof measured-table) Integer Integer (Pairof page-state page-cut)
                      (U measured-table (Pairof page-state page-cut))))
(define (release-tables closed grid tables from to candidate)
  (define state (car candidate))
  (define cut (cdr candidate))
  (define step (page-grid-line-step grid))
  (define gap (- step (page-grid-em grid)))
  (define marked
    (filter (lambda ([t : measured-table]) (and (<= from (measured-table-offset t)) (< (measured-table-offset t) to))) tables))
  (define (take-rows [left : Integer] [index : Integer] [rows : (Listof Integer)])
    : (Values Integer Integer (Listof Integer))
    (if (and (pair? rows) (<= (car rows) left))
        (take-rows (- left (car rows)) (add1 index) (cdr rows))
        (values index left rows)))
  (let place : (U measured-table (Pairof page-state page-cut))
    ([pending : (Listof measured-table) marked] [first : Integer 0] [rows : (Listof Integer) '()]
     [ordinal : Integer (page-state-column state)] [slot : Integer (reserved-end state)]
     [room : (Option Integer) (page-state-room state)] [cost : Integer (page-cut-charge cut)]
     [parts : (Listof table-part) '()])
    (cond
      [(and (null? pending) (null? parts)) candidate]
      [(null? pending)
       (define next
         (struct-copy page-state state [column ordinal] [slot slot] [room room] [active '()]
                      [trail '()] [split? (not (= ordinal (page-cut-column cut)))]))
       (cons next (struct-copy page-cut cut [tables (reverse parts)] [charge cost]))]
      [else
       (define item (car pending))
       (define page (add1 (quotient ordinal (page-grid-columns grid))))
       (define show? (or (zero? first) (measured-table-every? item) (even? page)
                         (eq? (page-grid-mode grid) 'horizontal-tb)))
       (define header (if show? (measured-table-header item) 0))
       (define caption (if (zero? first) (measured-table-caption item) 0))
       (define at (if (zero? slot) 0 (+ (- (* step slot) gap) (or (measured-table-gap item) gap))))
       (define edge (if room (- room gap) (page-depth grid)))
       (define-values (end rest later)
         (take-rows (- edge at caption header) first (if (zero? first) (measured-table-rows item) rows)))
       (define (move [used : Integer] [dest : Integer]) : Integer
         (define slack (max 0 (vacancy grid used room)))
         (when (eq? (page-grid-mode grid) 'vertical-rl) (hash-set! closed ordinal used))
         (+ cost (* (- dest ordinal) slack slack)))
       (cond
         [(or (= end first) (>= slot (page-grid-lines grid)))
          (if (or room (positive? slot))
              (let ([dest (after-reserved state ordinal slot room)])
                (place pending first rows dest (span-floor state dest) #f (move slot dest) parts))
              item)]
         [else
          (define depth (- edge at rest))
          (define used (quotient (+ at depth gap (sub1 step)) step))
          (define part (table-part item ordinal first end at depth (positive? caption) (positive? header) (null? later)))
          (if (null? later)
              (place (cdr pending) 0 '() ordinal used room cost (cons part parts))
              (place pending end later (add1 ordinal) (span-floor state (add1 ordinal)) #f
                     (move used (add1 ordinal)) (cons part parts)))])])))

(define-type PlateStep (Pairof page-state page-cut))

(: enter-booking (-> page-grid PlateStep PlateStep))
(define (enter-booking grid here)
  (define state (car here))
  (define cut (cdr here))
  (define booked (page-state-booked state))
  (cond
    [booked
     (define free (max 0 (vacancy grid (reserved-end state) (page-state-room state))))
     (cons (struct-copy page-state state [column (car booked)] [slot (cdr booked)]
                        [booked #f] [trail '()] [room #f] [keep? #f] [split? #t] [active '()])
           (struct-copy page-cut cut [charge (+ (page-cut-charge cut) (* free free))]))]
    [else here]))

(: place-plate (-> page-grid Boolean PlateStep picture PlateStep))
(define (place-plate grid final? candidate pic)
  (define here (enter-booking grid candidate))
  (define state (car here))
  (define cut (cdr here))
  (define ordinal (page-state-column state))
  (define used (reserved-end state))
  (define step (page-grid-line-step grid))
  (define gap (- step (page-grid-em grid)))
  (define room (page-state-room state))
  (define bottom (if room (max 0 (- room gap)) (page-depth grid)))
  (define free (max 0 (- bottom (* step used))))
  (define height (extent-block (picture-size pic)))
  (define slots (add1 (quotient (sub1 (+ height gap)) step)))
  (define trail (page-state-trail state))
  (define (draw [col : Integer] [at : Integer] [label : String]) : page-cut
    (define row (placed-picture pic col at label))
    (struct-copy page-cut cut [plates (append (page-cut-plates cut) (list row))]))
  (define floor-slot (span-floor state (add1 ordinal)))
  (define first
    (and (>= (* free (picture-outside pic)) (* (- height free) (picture-inside pic)))
         (findf (lambda ([row : movable]) (>= (- bottom (* step (movable-slot row))) height)) trail)))
  (cond
    [(<= height free)
     (define extra (- (min free (- (* slots step) gap)) height))
     (define after (+ used slots))
     (cons (struct-copy page-state state [slot after] [active '()] [trail '()]
                        [keep? (and (page-state-keep? state) (< after (page-grid-lines grid)))])
           (draw ordinal (+ (* step used) (quotient extra 2)) "after-reference"))]
    [(and first (<= (+ floor-slot (- used (movable-slot first))) (page-grid-lines grid)))
     (define at (movable-slot first))
     (define prior (movable-lines first))
     (define index (movable-source first))
     (define open? (and (= index (page-cut-source cut)) (not final?)))
     (define short?
       (< (length (filter (lambda ([row : movable]) (and (= (movable-source row) index) (>= (movable-slot row) at))) trail))
          (page-grid-widows grid)))
     (define until (+ prior (page-grid-widows grid)))
     (define limits (page-state-pending state))
     (define pending (if (and open? (> prior 0) (> until (page-state-total state))) (cons until limits) limits))
     (define orphan (if (< 0 prior (page-grid-orphans grid)) 1000000000 0))
     (define widow (if (and (positive? prior) (not open?) short?) 1000000000 0))
     (cons (struct-copy page-state state [column (add1 ordinal)] [slot (+ floor-slot (- used at))] [trail '()] [room #f] [pending pending])
           (struct-copy page-cut (draw ordinal (- bottom height) "column-foot")
                        [shift (cons at floor-slot)] [charge (+ orphan widow (page-cut-charge cut))]))]
    [else
     (let defer : (Pairof page-state page-cut) ([target : Integer (add1 ordinal)])
       (define start (span-floor state target))
       (define end (+ start slots))
       (if (and (positive? start) (> end (page-grid-lines grid)))
           (defer (after-reserved state target start #f))
           (cons (struct-copy page-state state [booked (cons target end)] [trail '()])
                 (draw target (* start step) "next-column"))))]))

(: move-suffix (-> (Listof page-cut) page-cut (Listof page-cut)))
(define (move-suffix steps cut)
  (define shift (page-cut-shift cut))
  (define rows (append steps (list cut)))
  (if shift
      (for/list : (Listof page-cut) ([row (in-list rows)])
        (if (and (= (page-cut-column row) (page-cut-column cut)) (>= (page-cut-slot row) (car shift)))
            (struct-copy page-cut row [column (add1 (page-cut-column row))] [slot (+ (cdr shift) (- (page-cut-slot row) (car shift)))])
            row))
      rows))

(: title-lines (-> inline-title paragraph Positive-Integer))
(define (title-lines title para)
  (define count (vector-length (paragraph-clusters para)))
  (cond [(or (not (inline-title-cut? title)) (<= count 6)) 1]
        [(<= count 20) 2]
        [else 3]))

(: inline-frame (-> page-grid Integer inline-title paragraph (Values Integer Integer Integer)))
(define (inline-frame grid at title para)
  (define rows (title-lines title para))
  (define spacing (inline-title-spacing title))
  (define short? (and (inline-title-compact? title) (= rows 2) (= (- (page-grid-lines grid) at) 2)))
  (if (inline-title-cut? title)
      (values (if (or (= rows 1) short?) 2 3)
              (if spacing (car spacing) (quotient (add1 (page-grid-em grid)) 2))
              (if spacing (cdr spacing) (quotient (+ (extent-block (paragraph-size para)) 3) 4)))
      (values 1 0 0)))

(: endnote-gap (-> page-grid endnote Integer))
(define (endnote-gap grid note)
  (or (endnote-gap-override note)
      (quotient (add1 (- (page-grid-line-step grid) (page-grid-em grid))) 2)))

(: endnote-slots (-> page-grid Integer Integer))
(define (endnote-slots grid depth)
  (define step (page-grid-line-step grid))
  (quotient (+ depth (- step (page-grid-em grid)) (sub1 step)) step))

(: endnote-strip (-> page-grid endnote paragraph page-state BreakRange Integer Boolean
                      (Option (Pairof page-state page-cut))))
(define (endnote-strip grid note para state span depth final?)
  (define cell (extent-inline (paragraph-size para)))
  (define measure (page-grid-measure grid))
  (define target (max 0 (- measure (* 2 (page-grid-em grid)))))
  (define lower (quotient target cell))
  (define extra (remainder target cell))
  (define nearest
    (if (and (> (* 2 extra) cell) (<= (* cell (add1 lower)) measure)) (add1 lower) (max 1 lower)))
  (define first (* cell (or (endnote-cells note) nearest)))
  (define total (add1 (page-state-total state)))
  (define width (if (= total 1) first (- first (* cell (endnote-indent note)))))
  (define prior (page-state-taken state))
  (define at (if (zero? prior) (reserved-end state) (- (page-state-slot state) (endnote-slots grid prior))))
  (define used (+ prior depth (if (zero? prior) 0 (endnote-gap grid note))))
  (define stop (+ at (endnote-slots grid used)))
  (define pending (filter (lambda ([n : Integer]) (> n total)) (page-state-pending state)))
  (and (positive? width) (<= first measure) (>= at 0) (<= stop (page-grid-lines grid))
       (>= (vacancy grid stop (page-state-room state)) 0)
       (cons (struct-copy page-state state
               [start (add1 (cdr span))] [slot stop] [total total] [pending pending]
               [active '()] [taken (if final? 0 used)] [keep? #f] [trail '()] [split? #f])
             (page-cut (page-state-source state) span (page-state-column state) at (- measure width)
                       width '() '() '() 0 '() #f))))

(: inline-strip (-> page-grid inline-title paragraph page-state BreakRange line Boolean
                    (Option (Pairof page-state page-cut))))
(define (inline-strip grid title para state span one final?)
  (define at (reserved-end state))
  (define-values (slots indent gap) (inline-frame grid at title para))
  (define stop (+ at slots))
  (define glyphs (paragraph-clusters para))
  (define count (vector-length glyphs))
  (define rows (title-lines title para))
  (define stride (quotient (+ count (sub1 rows)) rows))
  (define total (add1 (page-state-total state)))
  (define end (min (* stride total) count))
  (define cell (page-grid-em grid))
  (define used (+ (page-state-taken state) (reserved-depth para one) (if (= total 1) 0 gap)))
  (define edge (max (page-state-advance state) (+ (line-inline-origin one) (line-inline-extent one))))
  (define needed (+ indent edge (or (inline-title-gap title) cell)))
  (define width (page-grid-measure grid))
  (define occupied (if (inline-title-cut? title) (* cell (quotient (+ needed (sub1 cell)) cell)) needed))
  (define available (page-state-room state))
  (define limits (filter (lambda ([n : Integer]) (> n total)) (page-state-pending state)))
  (define col (page-state-column state))
  (and (positive? end) (= (line-end one) (cluster-end (vector-ref glyphs (sub1 end))))
       (<= stop (page-grid-lines grid)) (< occupied width)
       (<= used (+ cell (* (sub1 slots) (page-grid-line-step grid))))
       (>= (vacancy grid stop available) 0)
       (cons (struct-copy page-state state
               [start (add1 (cdr span))] [slot at] [total total] [pending limits]
               [active (if final? (list (strip at stop occupied width #t)) '())]
               [advance (if final? 0 edge)] [taken (if final? 0 used)] [keep? final?] [trail '()] [split? #f])
             (page-cut (page-state-source state) span col at 0 width '() '() '() 0 '() #f))))

(: span-floor (-> page-state Integer Integer))
(define (span-floor state col)
  (for/fold ([at : Integer 0]) ([wall (in-list (column-history-walls (page-state-columns state)))])
    (if (and (<= (span-area-start wall) col) (< col (span-area-end wall))) (max at (span-area-stop wall)) at)))

(: after-reserved (-> page-state Integer Integer (Option Integer) Integer))
(define (after-reserved state col row room)
  (cond
    [(or room (zero? row) (not (= row (span-floor state col)))) (add1 col)]
    [else
     (or (for*/fold ([edge : (Option Integer) #f])
                    ([wall (in-list (column-history-walls (page-state-columns state)))]
                     [n (in-list (list (span-area-start wall) (span-area-end wall)))] #:when (> n col))
           (if edge (min edge n) n))
         (add1 col))]))

(: below-heading (-> page-state page-state))
(define (below-heading state)
  (define col (page-state-column state))
  (define row (max (page-state-slot state) (span-floor state col)))
  (if (= row (page-state-slot state)) state (struct-copy page-state state [slot row])))

(: turn-columns (-> page-grid block-heading Positive-Integer page-state (Option body-turn)))
(define (turn-columns grid heading width state)
  (define cap (page-grid-lines grid))
  (define columns (page-grid-columns grid))
  (define policy (block-heading-boundary heading))
  (define history (page-state-columns state))
  (define start (heading-start grid (+ (* cap (page-state-column state)) (reserved-end state)) policy))
  (define natural (quotient start cap))
  (define local (remainder natural columns))
  (define base (- natural local))
  (define limit (+ base columns))
  (define earlier (if (and (positive? local) (< (* 2 (remainder start cap)) cap)) (sub1 local) local))
  (define initial (if (equal? policy "column") natural (+ base (min earlier (- columns width)))))
  (define requested (block-heading-first heading))
  (define choices (if requested (list (+ base requested)) (list initial (add1 initial) (add1 natural))))
  (define fixed (column-history-fixed history))
  (define booked (page-state-booked state))
  (define stride (if (or (equal? policy "recto") (equal? policy "verso")) (* 2 columns) columns))
  (define retry (+ base stride (or requested 0)))
  (for/or : (Option body-turn)
    ([first (in-list (append (filter (lambda ([i : Integer]) (<= (+ i width) limit)) choices)
                             (list retry (+ retry stride))))])
    (define end (+ first width))
    (define prior (if (and fixed (= first (car fixed))) (cdr fixed) 0))
    (define floor (if (and booked (<= first (car booked)) (< (car booked) end)) (max prior (cdr booked)) prior))
    (define top (for/fold ([edge : Integer floor]) ([wall (in-list (column-history-walls history))])
                  (if (and (< (span-area-start wall) end) (< first (span-area-end wall))) (max edge (span-area-stop wall)) edge)))
    (define count (for/sum : Integer ([pair (in-list (column-history-loose history))] #:when (>= (car pair) first)) (cdr pair)))
    (define height (quotient (+ count (sub1 width)) width))
    (and (or (not fixed) (<= (car fixed) first))
         (< (+ top height (block-heading-span heading)) cap)
         (or (equal? policy "auto") (and (zero? (+ top height)) (>= first natural)))
         (body-turn first end top height count))))

(: count-column (-> page-grid Integer block-heading page-state ColumnCounts ColumnCounts))
(define (count-column grid first heading state loose)
  (define col (page-state-column state))
  (define local (- col first))
  (define last (- (page-grid-columns grid) (or (block-heading-columns heading) 1)))
  (define earlier (if (< (* 2 (page-state-slot state)) (page-grid-lines grid)) (max 0 (sub1 local)) local))
  (define lower (+ first (or (block-heading-first heading) (min earlier last))))
  (define key (min col (+ first (or (block-heading-first heading) last))))
  (define prior (filter (lambda ([p : (Pairof Integer Integer)]) (>= (car p) lower)) loose))
  (cond [(< col lower) '()]
        [(and (pair? prior) (= key (caar prior))) (cons (cons key (add1 (cdar prior))) (cdr prior))]
        [else (cons (cons key 1) prior)]))

(: remember-columns (-> page-grid (Option block-heading) page-state page-state page-cut (Option body-turn) Boolean column-history))
(define (remember-columns grid upcoming before after cut turn text?)
  (define history (page-state-columns before))
  (define col (page-state-column after))
  (define first (- col (remainder col (page-grid-columns grid))))
  (define fixed (cons col (reserved-end after)))
  (define walls (filter (lambda ([area : span-area]) (> (span-area-end area) first)) (column-history-walls history)))
  (cond
    [turn (column-history '() fixed (cons (span-area (body-turn-left turn) (body-turn-limit turn) (page-state-slot after)) walls))]
    [(not upcoming) (column-history '() #f walls)]
    [(and text? (or (not (= col (page-state-column before))) (null? (page-state-active before)))
          (null? (page-state-active after)) (not (page-state-room after)) (not (page-state-booked after))
          (null? (page-cut-images cut)) (null? (page-cut-notes cut)) (null? (page-cut-plates cut)) (null? (page-cut-tables cut))
          (= col (page-cut-column cut)) (= (page-state-slot after) (add1 (page-cut-slot cut))))
     (define prior (column-history-fixed history))
     (define loose (column-history-loose history))
     (column-history (count-column grid first upcoming after loose)
                     (and prior (>= (car prior) first) prior) walls)]
    [else (column-history '() fixed walls)]))

(: fold-prefix (-> Integer body-turn (Listof page-cut) (Listof page-cut)))
(define (fold-prefix title-lines turn cuts)
  (define count (body-turn-count turn))
  (define start (- (length cuts) title-lines count))
  (define height (body-turn-height turn))
  (for/list : (Listof page-cut) ([line (in-list cuts)] [i (in-naturals)])
    (define offset (- i start))
    (if (and (<= 0 offset) (< offset count))
        (struct-copy page-cut line [column (+ (body-turn-left turn) (quotient offset height))]
                     [slot (+ (body-turn-top turn) (remainder offset height))])
        line)))

(: span-strip (-> page-grid block-heading Positive-Integer body-turn page-state BreakRange Integer Boolean (Option PlateStep)))
(define (span-strip grid heading width turn state span depth final?)
  (define col (body-turn-left turn))
  (define row (+ (body-turn-top turn) (body-turn-height turn)))
  (define step (page-grid-line-step grid))
  (define held (block-heading-span heading))
  (define used (+ (page-state-taken state) depth (- step (page-grid-em grid))))
  (define measure (+ (page-grid-measure grid) (* (sub1 width) (page-grid-column-step grid))))
  (define room (page-state-room state))
  (define moved? (and final? (> col (page-state-column state))))
  (define total (add1 (page-state-total state)))
  (define limits (page-state-pending state))
  (define due (if (and moved? (> total 1)) (cons (+ (sub1 total) (page-grid-widows grid)) limits) limits))
  (and (positive? depth) (<= used (* held step))
       (or (not (= col (page-state-column state))) (not room) (positive? (vacancy grid (+ row held) room)))
       (cons (struct-copy page-state state [start (add1 (cdr span))] [total total] [active '()] [taken (if final? 0 used)]
                          [column (if final? col (page-state-column state))] [slot (if final? (+ row held) (page-state-slot state))]
                          [pending (filter (lambda ([n : Integer]) (> n total)) due)] [keep? final?]
                          [room (and (not moved?) room)] [split? #f] [trail '()])
             (page-cut (page-state-source state) span col row 0 (assert measure exact-positive-integer?) '() '() '() 0 '() #f))))

(: title-strip (-> page-grid block-heading page-state BreakRange Integer Boolean
                   (Option (Pairof page-state page-cut))))
(define (title-strip grid heading state span depth final?)
  (define step (page-grid-line-step grid))
  (define capacity (page-grid-lines grid))
  (define initial (+ (* (page-state-column state) capacity) (reserved-end state)))
  (define held (block-heading-span heading))
  (define (available [start : Integer]) : Integer
    (define col (quotient start capacity))
    (define edge (span-floor state col))
    (cond
      [(<= edge (remainder start capacity)) start]
      [(and (string=? (block-heading-boundary heading) "auto") (< (+ edge held) capacity))
       (+ (* col capacity) edge)]
      [else (available (* (after-reserved state col edge #f) capacity))]))
  (define landing (heading-origin grid initial heading))
  (define first (and landing (available landing)))
  (define used (+ (page-state-taken state) depth (- step (page-grid-em grid))))
  (and first (positive? depth) (<= used (* step held))
       (let* ([column (quotient first capacity)]
              [slot (remainder first capacity)]
              [at (if final? (+ slot held) slot)]
              [total (add1 (page-state-total state))]
              [limits (filter (lambda ([n : Integer]) (> n total)) (page-state-pending state))]
              [room (and (= column (page-state-column state)) (page-state-room state))]
              [next (page-state (page-state-source state) (add1 (cdr span)) column at total '() limits
                                (if final? 0 used) 0 (and final? (< at capacity)) room #f '() #f (page-state-columns state) (page-state-sides state))])
         (and (or (not room) (positive? (vacancy grid (+ slot held) room)))
              (cons next (page-cut (page-state-source state) span column slot 0 (page-grid-measure grid) '() '() '() 0 '() #f))))))

(: line-strip (-> page-grid (Listof picture) page-state BreakRange Integer
                  (Option (Pairof page-state page-cut))))
(define (line-strip grid pictures state span depth)
  (define step (page-grid-line-step grid))
  (define cell (page-grid-em grid))
  (define width (page-grid-measure grid))
  (define capacity (page-grid-lines grid))
  (define (cells [height : Integer]) : Integer
    (quotient (sub1 (+ height (- step cell) step)) step))
  (define-values (bottom added images)
    (for/fold ([edge : Integer (reserved-end state)] [bands : (Listof strip) '()] [new : Images '()])
              ([pic (in-list pictures)])
      (define spec (picture-wrap pic))
      (define dimensions (picture-size pic))
      (define stop (+ edge (cells (extent-block dimensions))))
      (define room (- width (extent-inline dimensions) (or (and spec (wrap-setting-gap spec)) cell)))
      (define measure (* (quotient room cell) cell))
      (define available
        (if (and spec (>= measure (* (wrap-setting-least spec) cell)) (> (* measure 4) width))
            measure 0))
      (define band (if (and spec (string=? (wrap-setting-side spec) "inline-start"))
                       (strip edge stop (- width available) width #f)
                       (strip edge stop 0 available #f)))
      (values stop (cons band bands) (cons (cons pic edge) new))))
  (define active (append (page-state-active state) (reverse added)))
  (define col (page-state-column state))
  (and (<= bottom capacity)
       (let seek : (Option (Pairof page-state page-cut)) ([slot : Integer (page-state-slot state)])
         (define end (+ slot (cells depth)))
         (and (<= end capacity)
              (or (= slot (page-state-slot state)) (not (page-state-keep? state)) (null? (page-state-active state)))
              (let fit : (Option (Pairof page-state page-cut))
                ([bands : (Listof strip) active] [lo : Integer 0] [hi : Integer width])
                (cond
                  [(null? bands)
                   (define remaining (filter (lambda ([b : strip]) (> (strip-end b) end)) active))
                   (define next (page-state (page-state-source state) (add1 (cdr span)) col end (add1 (page-state-total state)) remaining
                                            (filter (lambda ([n : Integer]) (> n (add1 (page-state-total state))))
                                                    (page-state-pending state)) 0 0 (ormap strip-heading? remaining) (page-state-room state) #f '() #f (page-state-columns state) (page-state-sides state)))
                   (cons next (page-cut (page-state-source state) span col slot lo (assert (- hi lo) exact-positive-integer?) (reverse images) '() '() 0 '() #f))]
                  [else
                   (define band (car bands))
                   (define left (max lo (strip-left band)))
                   (define right (min hi (strip-right band)))
                   (cond
                     [(or (<= (strip-end band) slot) (<= end (strip-first band))) (fit (cdr bands) lo hi)]
                     [(< left right) (fit (cdr bands) left right)]
                     [else (seek (strip-end band))])]))))))

(: earlier-cuts? (-> (Listof page-cut) (Listof page-cut) Boolean))
(define (earlier-cuts? xs ys)
  (cond
    [(null? ys) #f]
    [(null? xs) #t]
    [else
     (define x (car xs))
     (define y (car ys))
     (define a (cdr (page-cut-span x)))
     (define b (cdr (page-cut-span y)))
     (cond
       [(not (= (page-cut-source x) (page-cut-source y))) (< (page-cut-source x) (page-cut-source y))]
       [(not (= a b)) (< a b)]
       [(not (= (page-cut-column x) (page-cut-column y))) (> (page-cut-column x) (page-cut-column y))]
       [else (earlier-cuts? (cdr xs) (cdr ys))])]))

(: earlier-pictures? (-> (Listof page-cut) (Listof page-cut) Boolean))
(define (earlier-pictures? left right)
  (define (columns [cuts : (Listof page-cut)]) : (Listof Integer)
    (for*/list : (Listof Integer) ([cut (in-list cuts)] [pic (in-list (page-cut-plates cut))])
      (placed-picture-column pic)))
  (let earlier? : Boolean ([xs : (Listof Integer) (columns left)] [ys : (Listof Integer) (columns right)])
    (cond [(null? ys) #f] [(null? xs) #t]
          [(= (car xs) (car ys)) (earlier? (cdr xs) (cdr ys))]
          [else (< (car xs) (car ys))])))

(: better-page? (-> page-path page-path Boolean Boolean Boolean))
(define (better-page? x y cap-over? cap-rest?)
  (define a (page-path-price x))
  (define b (page-path-price y))
  (cond
    [(and (not cap-over?) (not (= (cost-overrun a) (cost-overrun b)))) (< (cost-overrun a) (cost-overrun b))]
    [(and (not cap-rest?) (not (= (cost-rest a) (cost-rest b)))) (< (cost-rest a) (cost-rest b))]
    [(not (= (page-path-space x) (page-path-space y))) (< (page-path-space x) (page-path-space y))]
    [(earlier-cuts? (page-path-cuts x) (page-path-cuts y)) #t]
    [(earlier-cuts? (page-path-cuts y) (page-path-cuts x)) #f]
    [else (earlier-pictures? (page-path-cuts x) (page-path-cuts y))]))

(: keep-winners (-> page-path (Listof page-path) (Listof page-path)))
(define (keep-winners path paths)
  (remove-duplicates
   (for*/list : (Listof page-path) ([over? (in-list '(#t #f))] [rest? (in-list '(#t #f))])
     (for/fold ([best : page-path path]) ([candidate (in-list paths)])
       (if (better-page? candidate best over? rest?) candidate best)))))

(: earlier-ticket? (-> ticket ticket Boolean))
(define (earlier-ticket? x y)
  (cond
    [(not (equal? (ticket-price x) (ticket-price y))) (cost<? (ticket-price x) (ticket-price y))]
    [(not (= (ticket-space x) (ticket-space y))) (< (ticket-space x) (ticket-space y))]
    [(not (= (page-state-source (ticket-state x)) (page-state-source (ticket-state y))))
     (< (page-state-source (ticket-state x)) (page-state-source (ticket-state y)))]
    [else (< (page-state-start (ticket-state x)) (page-state-start (ticket-state y)))]))

(struct page-source ([para : paragraph] [style : Style] [items : Items] [pictures : (Listof picture)]
                     [tables : (Listof measured-table)] [heading : (Option (U block-heading inline-title))]
                     [note : (Option endnote)]
                     [kinds : BreakMap] [permitted : BreakMap] [held : ClusterCount]
                     [trims : TrimCollector] [contradictions : ContradictionCollector]) #:transparent)

;;; Check tab constraints before any earlier block can yield a refusal.
(: check-page-tabs (-> paragraph Void))
(define (check-page-tabs para)
  (when (or (pair? (paragraph-tab-stops para))
            (for/or : Boolean ([byte (in-bytes (paragraph-source para))]) (= byte 9)))
    (validate-tabs para)))

(: prepare-page-source (-> measured-block (Listof picture) (Listof measured-table) page-source))
(define (prepare-page-source block pictures tables)
  (define body (measured-block-text block))
  (define para
    (if (and (inline-title? (measured-block-heading block)) (eq? (or (paragraph-alignment body) 'justify) 'justify))
        (struct-copy paragraph body [alignment 'start]) body))
  (define trims : TrimCollector (make-hash))
  (define contradictions : ContradictionCollector (make-hash))
  (parameterize ([current-trims trims] [current-contradictions contradictions])
    (define style (resolve-style (paragraph-style para)))
    (define items (normalize-frames para (with-ruby para style (items-of para style))))
    (validate-tabs para)
    (refuse-construct-breaks para)
    (refuse-composition-limits para)
    (define own (filter (lambda ([p : picture]) (string=? (measured-block-id block) (picture-target p))) pictures))
    (define ordered (sort own (lambda ([a : picture] [b : picture]) (< (picture-offset a) (picture-offset b)))))
    (define kinds (break-kinds para items))
    (define tabular (filter (lambda ([t : measured-table]) (string=? (measured-block-id block) (measured-table-target t))) tables))
    (define records (sort tabular (lambda ([a : measured-table] [b : measured-table]) (< (measured-table-offset a) (measured-table-offset b)))))
    (page-source para style items ordered records (measured-block-heading block) (measured-block-note block) kinds (permitted-breaks para style items kinds)
                 (clusters-held para items) trims contradictions)))

(define-type PageGroups (Vectorof (Listof page-cut)))

(: page-search (-> (Vectorof page-source) page-grid (Vectorof (Listof marked-line)) (Vectorof Boolean) (U Natural measured-table PageGroups)))
(define (page-search sources grid notes retry)
  (define size (vector-length sources))
  (define side? (and (eq? (page-grid-mode grid) 'vertical-rl) (for/or : Boolean ([rows (in-vector notes)]) (pair? rows))))
  (define last-body
    (for/fold ([last : Integer -1]) ([entry (in-vector sources)] [i (in-naturals)])
      (if (positive? (vector-length (page-source-items entry))) i last)))
  (define upcoming : (Vectorof (Option block-heading)) (make-vector size #f))
  (define spans?
    (for/fold ([later : (Option block-heading) #f]) ([i (in-range (sub1 size) -1 -1)])
      (define group (page-source-heading (vector-ref sources i)))
      (define current (if (and (block-heading? group) (block-heading-columns group)) group later))
      (vector-set! upcoming i current)
      current))
  (define last-plate
    (for/fold ([last : (Pairof Integer Integer) (cons -1 -1)]) ([entry (in-vector sources)] [i (in-naturals)])
      (for/fold ([mark : (Pairof Integer Integer) last]) ([pic (in-list (page-source-pictures entry))]
                                                        #:unless (picture-wrap pic))
        (cons i (picture-offset pic)))))
  (define cache : (HashTable page-state (Listof page-path)) (make-hash))
  (define pending : (HashTable ticket True) (make-hash))
  (define failed : (HashTable (List Natural Natural String) True) (make-hash))
  (define (offer! [state : page-state] [path : page-path]) : Void
    (define winners (keep-winners path (hash-ref cache state (lambda () '()))))
    (hash-set! cache state winners)
    (when (member path winners)
      (hash-set! pending (ticket state (page-path-price path) (page-path-space path)) #t)))
  (define (advance! [state : page-state] [path : page-path]) : Void
    (define source (page-state-source state))
    (define context (vector-ref sources source))
    (define para (page-source-para context))
    (define style (page-source-style context))
    (define items (page-source-items context))
    (define count (vector-length items))
    (define kinds (page-source-kinds context))
    (define permitted (page-source-permitted context))
    (define pictures (page-source-pictures context))
    (define title (page-source-heading context))
    (define note (page-source-note context))
    (define width (and (block-heading? title) (block-heading-columns title)))
    (define turn (and (block-heading? title) width (turn-columns grid title width state)))
    (define paired?
      (or (not (inline-title? title))
          (and (< (add1 source) (vector-length sources))
               (let ([next (vector-ref sources (add1 source))])
                 (and (not (page-source-heading next)) (not (page-source-note next)) (positive? (vector-length (page-source-items next))))))))
    (define alignment (or (paragraph-alignment para) 'justify))
    (define held (page-source-held context))
    (define wanted (and (vector-ref retry source) (paragraph-widow-minimum para)))
    (define first (page-state-start state))
    (when (= first count)
      (offer! (struct-copy page-state state [source (add1 source)] [start 0] [total 0] [pending '()] [split? #f]) path))
    (define room (page-state-room state))
    (define slack (max 0 (vacancy grid (reserved-end state) room)))
    (define carried? (or (page-state-split? state) (and room (zero? (page-state-slot state)))))
    (for ([end : Positive-Integer (in-range (add1 first) (add1 count))]
          #:break (< first (lowest-start kinds end)))
      (define final? (= count end))
      (define kind (and (not final?) (hash-ref permitted end #f)))
      (when (or final? kind)
        (define last (sub1 end))
        (define span (cons first last))
        (define from (item-start (vector-ref items first)))
        (define to (item-end (vector-ref items last)))
        (define booked (page-state-booked state))
        (define adjacent? (and booked (= (car booked) (add1 (page-state-column state)))))
        (define released (filter (lambda ([pic : picture]) (and (picture-wrap pic) (<= from (picture-offset pic)) (< (picture-offset pic) to))) pictures))
        (define charges (break-charges para items end (eq? kind 'discretionary)))
        (define-values (single _notes) (lay-out para style items (list span) alignment #f))
        (define depth (reserved-depth para (car single)))
        (define total (page-state-total state))
        (define pending (page-state-pending state))
        (define limits (if (zero? total) pending (cons (+ total (page-grid-widows grid)) pending)))
        (define (attempt! [proposed : page-state]) : Void
          (define target (below-heading proposed))
          (define closed : ClosedColumns (make-hash))
          (define opened
            (cond
              [note (endnote-strip grid note para target span depth final?)]
              [(inline-title? title) (and paired? (inline-strip grid title para target span (car single) final?))]
              [(and title width) (and turn (span-strip grid title width turn proposed span depth final?))]
              [title (title-strip grid title target span depth final?)]
              [else
               (define strip (line-strip grid released target span depth))
               (and strip (release-notes grid (if side? '() (vector-ref notes source)) from to strip))]))
          (define found
            (and opened
                 (let* ([base (car opened)] [cut (cdr opened)]
                        [ordinal (page-cut-column cut)] [same? (= ordinal (page-state-column state))]
                        [waiting (and booked
                                      (if turn (or (not final?) (<= (body-turn-limit turn) (car booked)))
                                          (< ordinal (car booked)))
                                      booked)])
                   (and (or turn (not waiting) (= (page-state-column base) ordinal))
                        (or turn (not booked) (not (= ordinal (car booked))) (>= (page-cut-slot cut) (cdr booked)))
                        (let ()
                          (define movable?
                            (and (not title) (not note) (not (page-state-keep? state)) (or (not same?) (null? (page-state-active state)))
                                 (null? (page-state-active base)) (null? (page-cut-images cut)) (null? (page-cut-notes cut))
                                 (or (< source (car last-plate))
                                     (and (= source (car last-plate)) (<= from (cdr last-plate))))))
                          (define history
                            (if movable? (cons (movable (page-cut-slot cut) source total)
                                               (if same? (page-state-trail state) '())) '()))
                          (define seeded (cons (struct-copy page-state base [trail history] [booked waiting]) cut))
                          (define drawn
                            (for/fold ([here : PlateStep seeded]) ([pic (in-list pictures)]
                                      #:when (and (not (picture-wrap pic)) (or (not title) final?)
                                                  (<= (if title 0 from) (picture-offset pic)) (< (picture-offset pic) to)))
                              (place-plate grid final? here pic)))
                          (define tables (page-source-tables context))
                          (define tab? (ormap (lambda ([t : measured-table])
                                                (and (<= from (measured-table-offset t)) (< (measured-table-offset t) to))) tables))
                          (release-tables closed grid tables from to (if tab? (enter-booking grid drawn) drawn)))))))
          (when (measured-table? found)
            (hash-set! failed (list source first (measured-table-id found)) #t))
          (when (pair? found)
            (define cut (cdr found))
            (define moves? (if width (and final? (> (page-cut-column cut) (page-state-column state)))
                               (not (= (page-cut-column cut) (page-state-column state)))))
            (define previous (page-path-cuts path))
            (define folded (if (and turn final?) (fold-prefix total turn previous) previous))
            (define next (car found))
            (define after
              (if (and spans? (or (not title) final?))
                  (struct-copy page-state next [columns (remember-columns grid (vector-ref upcoming source) state next cut turn (not (or title note)))])
                  next))
            (define following (and final? (< (add1 source) size) (page-source-heading (vector-ref sources (add1 source)))))
            (define forced?
              (and (block-heading? following)
                   (let ([where (block-heading-boundary following)])
                     (or (string=? where "page") (string=? where "recto") (string=? where "verso")))))
            (define-values (output row earlier)
              (if side?
                  (release-sides closed grid (vector-ref notes source) from to forced? (and final? (= source last-body)) after cut folded)
                  (values after cut folded)))
            (define orphan (if (< 0 total (page-grid-orphans grid)) 1000000000 0))
            (define fee
              (if (and (or room (positive? (page-state-slot state)))
                       moves?)
                  (+ (* slack slack) orphan) (if carried? orphan 0)))
            (define spare (max 0 (vacancy grid (if booked (cdr booked) 0) #f)))
            (define skipped (if (and moves? booked (> (page-cut-column cut) (car booked))) (* spare spare) 0))
            (define narrow (struct-copy paragraph para [line-extent (page-cut-measure cut)]))
            (define price (line-cost narrow style items first last final? alignment charges wanted held))
            (offer! output
                    (page-path (cost-add (page-path-price path) price)
                               (+ fee skipped (page-cut-charge row) (page-path-space path)
                                 (if final? (* 1000000000 (length (page-state-pending (car found)))) 0)) (move-suffix earlier row)))))
        (attempt! (if carried? (struct-copy page-state state [pending limits]) state))
        (when (if title
                  (and (not width) (or room (positive? (reserved-end state))) (zero? (page-state-taken state))
                       (or booked (inline-title? title) (string=? (block-heading-boundary title) "auto")))
                  (and (or room (positive? (if note (reserved-end state) (page-state-slot state)))) (not (page-state-keep? state))))
          (attempt! (page-state source first (add1 (page-state-column state)) (if (and booked adjacent?) (cdr booked) 0) total '() limits 0 0 #f #f #f '() #f (page-state-columns state) (page-state-sides state))))
        (when (and adjacent? (not title) (not note) (or (not (page-state-keep? state)) (null? (page-state-active state))))
          (attempt! (page-state source first (+ 2 (page-state-column state)) 0 total '() limits 0 0 #f #f #f '() #f (page-state-columns state) (page-state-sides state)))))))
  (offer! (page-state 0 0 0 0 0 '() '() 0 0 #f #f #f '() #f clear-columns #f) (page-path zero-cost 0 '()))
  (let visit : (U Natural measured-table PageGroups) ()
    (define top
      (for/fold ([best : (Option ticket) #f]) ([entry (in-hash-keys pending)])
        (if (or (not best) (earlier-ticket? entry best)) entry best)))
    (cond
      [(not top)
       (define-values (source start)
         (for/fold ([index : Natural 0] [at : Natural 0]) ([state (in-hash-keys cache)])
           (define block (page-state-source state))
           (define first (page-state-start state))
           (if (or (> block index) (and (= block index) (> first at)))
               (values block first) (values index at))))
       (define tables (page-source-tables (vector-ref sources source)))
       (or (findf (lambda ([t : measured-table]) (hash-has-key? failed (list source start (measured-table-id t))))
                  (reverse tables))
           source)]
      [(= (page-state-source (ticket-state top)) size)
       (define best
         (for*/fold ([kept : (Option page-path) #f])
                    ([(state paths) (in-hash cache)] #:when (= size (page-state-source state))
                     [path (in-list paths)])
           (if (or (not kept) (better-page? path kept #f #f)) path kept)))
       (let ([best (assert best page-path?)])
         (let ([parts : PageGroups (make-vector size '())])
              (for ([cut (in-list (reverse (page-path-cuts best)))])
                (define i (page-cut-source cut))
                (vector-set! parts i (cons cut (vector-ref parts i))))
              parts))]
      [else
       (hash-remove! pending top)
       (define state (ticket-state top))
       (for ([path (in-list (hash-ref cache state))]
             #:when (and (equal? (ticket-price top) (page-path-price path))
                         (= (ticket-space top) (page-path-space path))))
         (define context (vector-ref sources (page-state-source state)))
         (parameterize ([current-trims (page-source-trims context)]
                        [current-contradictions (page-source-contradictions context)])
           (advance! state path)))
       (visit)])))

(: subscript-at? (-> paragraph Natural Boolean))
(define (subscript-at? para ordinal)
  (for/or : Boolean ([one : construct (in-list (paragraph-constructs para))]
                     [index : Natural (in-naturals)])
    (define payload (construct-payload one))
    (and (= ordinal index) (eq? (construct-kind one) 'script)
         (annotation-payload? payload) (annotation-payload-subscript? payload))))

(: annotation-bands (-> paragraph (Listof attached) (Values Integer Integer)))
(define (annotation-bands para marks)
  (for/fold ([before : Integer 0] [after : Integer 0]) ([mark (in-list marks)])
    (define depth (extent-block (attached-size mark)))
    (if (subscript-at? para (attached-construct mark))
        (values before (max depth after))
        (values (max depth before) after))))

(: interlinear-before (-> paragraph line Integer))
(define (interlinear-before para row)
  (define-values (before _) (annotation-bands para (line-attachments row)))
  before)

(: reserved-depth (-> paragraph line Integer))
(define (reserved-depth para row)
  (define-values (before after) (annotation-bands para (line-attachments row)))
  (clamp-i32 (- (line-block-extent row) before after)))

(define current-measures : (Parameterof (Option (Immutable-HashTable Natural Positive-Integer)))
  (make-parameter #f))

(: compose-pages (-> (Listof page-source) page-grid (Vectorof (Listof marked-line)) (U Natural measured-table (Listof paginated))))
(define (compose-pages paragraphs grid notes)
  (define sources (list->vector paragraphs))
  (define (short? [context : page-source] [cuts : (Listof page-cut)]) : Boolean
    (define wanted (paragraph-widow-minimum (page-source-para context)))
    (and wanted (pair? cuts)
         (not (widow-satisfied? (map page-cut-span cuts) wanted (page-source-held context)))))
  (define natural (page-search sources grid notes (make-vector (vector-length sources) #f)))
  (if (not (vector? natural)) natural
       (let* ([retry (for/vector : (Vectorof Boolean) ([context (in-vector sources)]
                                                       [cuts (in-vector natural)])
                       (short? context cuts))]
              [bought (and (vector-member #t retry) (page-search sources grid notes retry))]
              [chosen (if (and (vector? bought)
                               (for/and : Boolean ([context (in-vector sources)] [cuts (in-vector bought)]
                                                    [old (in-vector natural)])
                                 (and (= (length old) (length cuts)) (not (short? context cuts)))))
                          bought natural)])
         (for/list : (Listof paginated) ([context (in-vector sources)] [cuts (in-vector chosen)])
           (define para (page-source-para context))
           (define widths (for/hash : (Immutable-HashTable Natural Positive-Integer) ([cut (in-list cuts)])
                            (values (car (page-cut-span cut)) (page-cut-measure cut))))
           (parameterize ([current-measures widths]
                          [current-trims (page-source-trims context)]
                          [current-contradictions (page-source-contradictions context)])
             (define-values (lines reports)
               (lay-out para (page-source-style context) (page-source-items context) (map page-cut-span cuts)
                        (or (paragraph-alignment para) 'justify) (short? context cuts)))
             (paginated cuts lines reports))))))

(: lay-out
   (-> paragraph Style Items BreakRanges Alignment Boolean
       (Values (Listof line) (Listof Diagnostic))))
(define (lay-out para style items breaks alignment short?)
  (define widths (current-measures))
  (define writing-mode (paragraph-writing-mode para))
  (define count (length breaks))
  (define block-forward? (not (eq? writing-mode 'vertical-rl)))
  (let: walk : (Values (Listof line) (Listof Diagnostic))
    ([rest : BreakRanges breaks]
     [index : Natural 0]
     [block : Integer 0]
     [lines : (Listof line) '()]
     [notes : (Listof Diagnostic) '()])
    (cond
      [(null? rest) (values (reverse lines) (reverse notes))]
      [else
       (define first (car (car rest)))
       (define last (cdr (car rest)))
       (define last-line? (= (add1 index) count))
       (define measure (if widths (hash-ref widths first) (paragraph-line-extent para)))
       (define narrowed (if widths (struct-copy paragraph para [line-extent measure]) para))
       (define found (measure-line narrowed style items first last (= first 0) last-line? alignment))
       (define extent (shape-extent found))
       (define spare (max 0 (- measure extent)))
       (define origin
         (case alignment
           [(end) spare]
           [(center) (div-trunc spare 2)]
           [else 0]))
       (define-values (spots stack-widths)
         (warichu-layout para style items first last))
       (define span : Positive-Integer (max 1 (add1 (- last first))))
       (define body-depth
         (for/fold ([most : Integer (extent-block (paragraph-size para))]) ([offset : Natural (in-range span)])
           (define one (vector-ref items (+ first offset)))
           (define found (hash-ref spots (+ first offset) #f))
           (max most
                (cond
                  [found
                   (if (= (+ first offset) (spot-run found))
                       (extent-block (paragraph-size para))
                       0)]
                  [else (block-room one)]))))
       (define block-origin block)
       (define-values (raw-placements raw-marks)
         (place para style items first last found origin block-origin body-depth))
       (define-values (before after) (annotation-bands para raw-marks))
       (define annotation-room (chk+ before after))
       (define block-extent (chk+ body-depth annotation-room))
       (define shift (if block-forward? before (- before)))
       (define placements : (Listof placed)
         (if (zero? shift)
             raw-placements
             (for/list : (Listof placed) ([found : placed (in-list raw-placements)])
               (struct-copy placed found [block (chk+ (placed-block found) shift)]))))
       (define marks : (Listof attached)
         (if (zero? shift)
             raw-marks
             (for/list : (Listof attached) ([found : attached (in-list raw-marks)])
               (struct-copy attached found [block (chk+ (attached-block found) shift)]))))
       (define one
         (line (item-start (vector-ref items first))
               (item-end (vector-ref items last))
               origin
               block-origin
               extent
               block-extent
               placements
               (sort marks
                     (lambda ([before : attached] [after : attached])
                       (annotation-precedes? #f (attached-construct after) (attached-construct before))))
               (line-trims-of (item-start (vector-ref items first))
                              (item-end (vector-ref items last)))))
       (walk (cdr rest)
             (add1 index)
             (if block-forward? (+ block block-extent) (- block block-extent))
             (cons one lines)
             (append (reverse (line-notes items first last found (and short? last-line?)))
                     notes))])))

;;; What one line reports, in the order a layout reports it (docs/decisions/frame-normalization.md): a `layout.frame-contradicts-advance` for each of its clusters whose frame contradicts its advance, in the order they stand on it, then its own `layout.overfull` where its exact width is past the measure, and `layout.widow` where it is the short last line `widow?` says it is.
;;; Every one is decided on the exact geometry, before anything the layout reports is clamped (docs/decisions/integer-contract-edges.md).
(: line-notes (-> Items Natural Natural shape Boolean (Listof Diagnostic)))
(define (line-notes items first last found widow?)
  (define from (item-start (vector-ref items first)))
  (define to (item-end (vector-ref items last)))
  (append (line-contradictions-of from to)
          (if (positive? (shape-overrun found)) (list (overfull-diagnostic from to)) '())
          (if widow? (list (widow-diagnostic from to)) '())))

(: place
   (-> paragraph Style Items Natural Natural shape Integer Integer Integer
       (Values (Listof placed) (Listof attached))))
(define (place para style items first last found origin block-origin block-extent)
  (define writing-mode (paragraph-writing-mode para))
  (define advances (shape-advances found))
  (define gaps (shape-gaps found))
  (define fixed (shape-fixed found))
  (define count (vector-length advances))
  (define indent (if (= first 0) (paragraph-first-line-indent para) 0))
  (define-values (spots stack-widths)
    (warichu-layout para style items first last block-extent))
  (define designed : IntVector
    (for/vector : IntVector ([offset : Natural (in-range count)])
      (define one (vector-ref items (+ first offset)))
      (define found (hash-ref spots (+ first offset) #f))
      (cond
        [found (spot-advance found)]
        [else
         (define own
           (cond
             [(tab-sign? para one) (vector-ref advances offset)]
             [(collapses-at-edge? one (or (= offset 0) (= offset (sub1 count)))) 0]
             [(collapses-at-head? items first offset) 0]
             [else (item-advance one)]))
         (chk+ (chk+ own (cond
                           [(closes-structure? one) 0]
                           [(and (= (add1 offset) count) (sentence-at-wrap? items last))
                            (vector-ref gaps count)]
                           [else (designed-gap para style items first last offset count)]))
               (vector-ref fixed (add1 offset)))])))
  (let: walk : (Values (Listof placed) (Listof attached))
    ([offset : Natural 0]
     [cursor : Integer (+ origin indent (vector-ref gaps 0) (vector-ref fixed 0))]
     [out : (Listof (Listof placed)) '()]
     [marks : (Listof (Listof attached)) '()])
    (cond
      [(>= offset count) (values (reverse (append* out)) (reverse (append* marks)))]
      [else
       (define one (vector-ref items (+ first offset)))
       (walk (add1 offset)
             (chk+ (chk+ (chk+ cursor (vector-ref advances offset))
                         (vector-ref gaps (add1 offset)))
                   (vector-ref fixed (add1 offset)))
             (cons (reverse (pieces-of para one cursor block-origin block-extent
                                        (vector-ref designed offset) writing-mode
                                        (hash-ref spots (+ first offset) #f)))
                   out)
             (cons (reverse (marks-of para one cursor block-origin writing-mode designed offset count block-extent))
                   marks))])))

(: marks-of
   (-> paragraph item Integer Integer WritingMode IntVector Natural Natural Integer (Listof attached)))
(define (marks-of para one cursor block-origin writing-mode designed offset count body-depth)
  (define vertical? (eq? writing-mode 'vertical-rl))
  (for/list : (Listof attached) ([found : attachment (in-list (item-attachments one))])
    (define size (attachment-size found))
    (define span (attachment-span found))
    (define across
      (if (zero? span)
          0
          (for/fold ([sum : Integer 0]) ([step : Natural (in-range span)]
                                         #:when (< (+ offset step) count))
            (chk+ sum (vector-ref designed (+ offset step))))))
    (define end-aligned?
      (and (current-measures)
           (for/or : Boolean ([structure : construct (in-list (paragraph-constructs para))]
                              [index : Natural (in-naturals)])
             (and (= index (attachment-construct found)) (eq? (construct-kind structure) 'reference-mark)))))
    (define start
      (cond
        [(zero? span) cursor]
        [end-aligned? (max 0 (chk- (chk+ cursor across) (attachment-whole found)))]
        [else (chk+ cursor (div-trunc (chk- across (attachment-whole found)) 2))]))
    (define distance
      (if (subscript-at? para (attachment-construct found)) body-depth (- (extent-block size))))
    (attached (attachment-construct found)
              (attachment-start found)
              (attachment-end found)
              (chk+ start (attachment-offset found))
              (if vertical?
                  (chk- block-origin distance)
                  (chk+ block-origin distance))
              (attachment-advance found)
              size
              writing-mode
              (attachment-transform found)
              (attachment-symbol found))))

(: block-room (-> item Integer))
(define (block-room one)
  (case (item-kind one)
    [(cluster tab) (extent-block (item-size one))]
    [(tate-chu-yoko)
     (max (extent-block (item-size one))
          (for/fold ([sum : Integer 0]) ([found : piece (in-list (item-members one))])
            (chk+ sum (piece-advance found))))]
    [else
     (define blocks : (Listof block-range)
       (for/list : (Listof block-range) ([found : piece (in-list (item-members one))])
         (block-range (piece-block found)
                      (chk+ (piece-block found) (extent-block (piece-size found))))))
     (cond
       [(null? blocks) (extent-block (item-size one))]
       [else
        (define top
          (for/fold ([most : Integer (block-range-upper (car blocks))])
                    ([each : block-range (in-list (cdr blocks))])
            (max most (block-range-upper each))))
        (define bottom
          (for/fold ([least : Integer (block-range-lower (car blocks))])
                    ([each : block-range (in-list (cdr blocks))])
            (min least (block-range-lower each))))
        (max (extent-block (item-size one)) (chk- top bottom))])]))

(: pieces-of
   (-> paragraph item Integer Integer Integer Integer WritingMode (Option spot) (Listof placed)))
(define (pieces-of para one cursor block-origin block-extent designed writing-mode found)
  (define members (item-members one))
  (cond
    [(and found (eq? (item-kind one) 'furiwake))
     (pieces-of para one (chk+ cursor (spot-inline found)) (chk+ block-origin (spot-block found))
                (extent-block (paragraph-size para)) designed writing-mode #f)]
    [found
     (list (placed (item-index one)
                   (item-start one)
                   (item-end one)
                   (chk+ cursor (spot-inline found))
                   (chk+ block-origin (spot-block found))
                   designed
                   (item-size one)
                   (item-frame one)
                   writing-mode
                   (item-transform one)))]
    [(memq (item-kind one) '(cluster tab))
     (list (placed (item-index one)
                   (item-start one)
                   (item-end one)
                   cursor
                   block-origin
                   designed
                   (item-size one)
                   (item-frame one)
                   writing-mode
                   (item-transform one)))]
    [else
     (define em (extent-block (paragraph-size para)))
     (define vertical? (eq? writing-mode 'vertical-rl))
     (cond
       [(eq? (item-kind one) 'tate-chu-yoko)
        (define across
          (for/fold ([sum : Integer 0]) ([found : piece (in-list members)])
            (chk+ sum (piece-advance found))))
        (define surplus (div-trunc (chk- block-extent across) 2))
        (let: walk : (Listof placed)
          ([rest : (Listof piece) members]
           [edge : Integer (if vertical? (chk+ (- block-extent) surplus) surplus)]
           [out : (Listof placed) '()])
          (cond
            [(null? rest) (reverse out)]
            [else
             (define found (car rest))
             (walk (cdr rest)
                   (chk+ edge (piece-advance found))
                   (cons (placed (piece-index found)
                                 (piece-start found)
                                 (piece-end found)
                                 (chk+ cursor (piece-inline found))
                                 (chk+ block-origin
                                       (if vertical? (chk+ edge (piece-advance found)) edge))
                                 (piece-advance found)
                                 (piece-size found)
                                 (piece-frame found)
                                 (piece-writing-mode found)
                                 (piece-transform found))
                         out))]))]
       [else
        (define total (block-room one))
        (define correction
          (chk- (row-margin block-extent total vertical?)
                (row-margin em total vertical?)))
        (define shift (if vertical? (- correction) correction))
        (for/list : (Listof placed) ([found : piece (in-list members)])
          (placed (piece-index found)
                  (piece-start found)
                  (piece-end found)
                  (chk+ cursor (piece-inline found))
                  (chk+ block-origin (chk+ (piece-block found) shift))
                  (piece-advance found)
                  (piece-size found)
                  (piece-frame found)
                  (piece-writing-mode found)
                  (piece-transform found)))])]))

(: designed-gap (-> paragraph Style Items Natural Natural Natural Natural Integer))
(define (designed-gap para style items first last offset count)
  (define writing-mode (paragraph-writing-mode para))
  (cond
    [(= offset (sub1 count)) (total-of (line-end-terms items last style writing-mode))]
    [(after-head-space? items first count (add1 offset)) 0]
    [(same-part? (vector-ref items (+ first offset)) (vector-ref items (+ first offset 1))) 0]
    [else
     (total-of (pair-contributions para style (trailing-edge (vector-ref items (+ first offset)))
                                   (vector-ref items (+ first offset 1))))]))
