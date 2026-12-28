#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require "arith.rkt"
         (only-in "style.rkt" resolve-style)
         "json.rkt"
         "model.rkt"
         "compose.rkt"
         "refusal.rkt")

(provide protocol
         specification
         (struct-out request)
         line->request
         envelope->request
         answer
         empty-layout
         response-envelope
         write-response)

(define protocol : String "jlreq.conformance.paragraph/1")
(define document-protocol : String "jlreq.conformance.document/1")
(define specification : String "jlreq-2020-08-11+unicode-17.0.0")

(struct request ([id : String] [body : JsonObject]) #:transparent)
(struct wire-request request ([number : Positive-Integer]) #:transparent)
(struct document-request wire-request () #:transparent)
(struct missing () #:transparent)
(define absent (missing))
(define-type OutputTransform (U 'identity 'rotate-clockwise 'tate-chu-yoko))

(: fail (-> String Any * Nothing))
(define (fail template . arguments)
  (raise (exn:fail (apply format template arguments) (current-continuation-marks))))

(: member* (-> JsonObject Symbol (U Json missing)))
(define (member* object name)
  (hash-ref object name (lambda () absent)))

;;; Check suite metadata separately from the request used for layout.
(define-type OutputCheck (-> Json Boolean))

(: recorded-fields (-> (Pairof Symbol OutputCheck) * OutputCheck))
(define (recorded-fields . checks)
  (lambda ([value : Json])
    (and (json-object? value)
         (= (hash-count value) (length checks))
         (for/and : Boolean ([check (in-list checks)])
           (define field (member* value (car check)))
           (and (not (missing? field)) ((cdr check) field))))))

(: recorded-items (-> OutputCheck OutputCheck))
(define (recorded-items check)
  (lambda ([value : Json]) (and (list? value) (andmap check value))))

(: recorded-choice (-> String * OutputCheck))
(define (recorded-choice . names)
  (lambda ([value : Json]) (and (string? value) (if (member value names) #t #f))))

(: recorded-text? OutputCheck)
(define (recorded-text? value)
  (and (string? value) (positive? (string-length value))))

(: suite-rules? OutputCheck)
(define (suite-rules? value)
  (and (list? value) (pair? value)
       (let ([seen : (Mutable-HashTable String Boolean) (make-hash)])
         (for/and : Boolean ([label (in-list value)])
           (and (string? label) (positive? (string-length label))
                (not (hash-has-key? seen label))
                (begin (hash-set! seen label #t) #t))))))

(: recorded-range (-> (-> Integer Integer Boolean) OutputCheck))
(define (recorded-range order)
  (lambda ([value : Json])
    (and (list? value) (pair? value) (pair? (cdr value)) (null? (cddr value))
         (exact-nonnegative-integer? (car value))
         (exact-nonnegative-integer? (cadr value))
         (order (car value) (cadr value)))))

(: recorded-int OutputCheck)
(define (recorded-int v) (and (exact-integer? v) (<= -2147483648 v 2147483647)))

(: recorded-length OutputCheck)
(define (recorded-length v) (and (exact-integer? v) (<= 0 v 2147483647)))

(: recorded-positive OutputCheck)
(define (recorded-positive v) (and (exact-integer? v) (<= 1 v 2147483647)))

(: recorded-ordinal OutputCheck)
(define (recorded-ordinal v) (exact-nonnegative-integer? v))

(: recorded-size OutputCheck)
(define recorded-size
  (recorded-fields (cons 'inline recorded-positive) (cons 'block recorded-positive)))

(: recorded-origin OutputCheck)
(define (recorded-origin value)
  (or ((recorded-fields (cons 'cluster recorded-ordinal)) value)
      ((recorded-fields (cons 'construct recorded-ordinal)) value)))

(: recorded-mode OutputCheck)
(define recorded-mode (recorded-choice "horizontal-tb" "vertical-rl"))

(: recorded-transform OutputCheck)
(define recorded-transform (recorded-choice "identity" "rotate-clockwise" "tate-chu-yoko"))

(: recorded-cluster OutputCheck)
(define recorded-cluster
  (recorded-fields (cons 'origin recorded-origin) (cons 'range (recorded-range <))
                   (cons 'inline recorded-int) (cons 'block recorded-int)
                   (cons 'advance recorded-length) (cons 'size recorded-size)
                   (cons 'frame (recorded-choice "full-em" "half-em" "proportional"))
                   (cons 'writing_mode recorded-mode) (cons 'transform recorded-transform)))

(: recorded-mark OutputCheck)
(define (recorded-mark v)
  (or (eq? v 'null) (and (string? v) (= 1 (string-length v)))))

(: recorded-attachment OutputCheck)
(define (recorded-attachment v)
  (and (json-object? v)
       (let ([offsets (if (eq? (member* v 'symbol) 'null) (recorded-range <) (recorded-range =))])
         ((recorded-fields (cons 'construct recorded-ordinal) (cons 'range offsets)
                           (cons 'inline recorded-int) (cons 'block recorded-int)
                           (cons 'advance recorded-length) (cons 'size recorded-size)
                           (cons 'writing_mode recorded-mode) (cons 'transform recorded-transform)
                           (cons 'symbol recorded-mark)) v))))

(: recorded-trim OutputCheck)
(define recorded-trim
  (recorded-fields (cons 'cluster recorded-ordinal) (cons 'amount recorded-length)
                   (cons 'side (recorded-choice "before" "after")) (cons 'rule recorded-text?)))

(: recorded-line OutputCheck)
(define recorded-line
  (recorded-fields (cons 'range (recorded-range <))
                   (cons 'inline_origin recorded-int) (cons 'block_origin recorded-int)
                   (cons 'inline_extent recorded-length) (cons 'block_extent recorded-length)
                   (cons 'clusters (recorded-items recorded-cluster))
                   (cons 'attachments (recorded-items recorded-attachment))
                   (cons 'trims (recorded-items recorded-trim))))

(: recorded-diagnostic OutputCheck)
(define recorded-diagnostic
  (recorded-fields (cons 'code recorded-text?) (cons 'jlreq recorded-text?)
                   (cons 'severity (recorded-choice "info" "warning" "error"))
                   (cons 'range (lambda ([v : Json]) (or (eq? v 'null) ((recorded-range <) v))))))

(struct bad-record exn:fail () #:transparent)

(: reject-record (-> Nothing))
(define (reject-record)
  (raise (bad-record "invalid expected response" (current-continuation-marks))))

(: check-record (-> Boolean Void))
(define (check-record ok?) (unless ok? (reject-record)))

(: result-object (-> Json JsonObject))
(define (result-object value)
  (if (json-object? value) value (reject-record)))

(: result-value (-> Json Symbol Json))
(define (result-value item key)
  (hash-ref (result-object item) key (lambda () (reject-record))))

(: result-array (-> Json Symbol (Listof Json)))
(define (result-array item key)
  (define field (result-value item key))
  (if (list? field) field (reject-record)))

(: result-label (-> Json String))
(define (result-label value)
  (define id (result-value value 'block_id))
  (if (and (string? id) (positive? (string-length id))) id (reject-record)))

(: result-index (-> Json Symbol Natural))
(define (result-index item key)
  (define field (result-value item key))
  (if (exact-nonnegative-integer? field) field (reject-record)))

(: result-bounds (-> Json Symbol (Values Natural Natural)))
(define (result-bounds item key)
  (define xs (result-array item key))
  (unless (and (pair? xs) (pair? (cdr xs)) (null? (cddr xs))
               (exact-nonnegative-integer? (car xs)) (exact-nonnegative-integer? (cadr xs)))
    (reject-record))
  (values (car xs) (cadr xs)))

(: result-count (-> Json Integer Void))
(define (result-count item count)
  (check-record (= (hash-count (result-object item)) count)))

(: document-refusal? OutputCheck)
(define (document-refusal? value)
  (result-count value 3)
  (result-label value)
  (define code (result-value value 'code))
  (define-values (start end) (result-bounds value 'range))
  (cond [(equal? code "input.break-inside-construct") (<= start end)]
        [(or (equal? code "compose.transition-limit")
             (equal? code "compose.construct-limit") (equal? code "compose.tab-stop-limit")
             (equal? code "layout.heading-does-not-fit")) (zero? start)]
        [(or (equal? code "layout.footnote-does-not-fit") (equal? code "layout.sidenote-does-not-fit") (equal? code "layout.line-does-not-fit"))
         (< start end)]
        [(or (equal? code "layout.label-does-not-fit") (equal? code "layout.table-does-not-fit") (equal? code "layout.illustration-does-not-fit"))
         (= 0 start end)]
        [else #f]))

(: recorded-anchor OutputCheck)
(define recorded-anchor (recorded-fields (cons 'block_id recorded-text?) (cons 'offset recorded-ordinal)))

(: recorded-picture OutputCheck)
(define recorded-picture
  (recorded-fields
   (cons 'anchor recorded-anchor) (cons 'size recorded-size)
   (cons 'placement (recorded-choice "after-reference" "column-foot" "next-column" "inline-start" "inline-end"))))

(: recorded-address OutputCheck)
(define (recorded-address value)
  (or (eq? value 'null)
      ((recorded-range (lambda ([a : Integer] [b : Integer]) (and (>= a 0) (>= b 0)))) value)))

(: recorded-table OutputCheck)
(define (recorded-table value)
  (define first? (eq? 'null (result-value value 'previous)))
  (define last? (eq? 'null (result-value value 'next)))
  ((recorded-fields
    (cons 'anchor recorded-anchor) (cons 'size recorded-size)
    (cons 'rows (recorded-range (lambda ([a : Integer] [b : Integer]) (and (< a b) (eq? first? (zero? a))))))
    (cons 'previous recorded-address) (cons 'next recorded-address)
    (cons 'header boolean?)
    (cons 'caption (lambda ([v : Json]) (and (boolean? v) (or first? (not v)))))
    (cons 'leading_rule (lambda ([v : Json]) (eq? #t v)))
    (cons 'trailing_rule (lambda ([v : Json]) (and (boolean? v) (or (not last?) v))))) value))

(: record-columns (-> Json Natural Natural (Vectorof Json) Natural))
(define (record-columns page number initial rows)
  (define-values (_ final)
    (for/fold ([lower : Natural 0] [cursor : Natural initial])
              ([col (in-list (result-array page 'columns))])
      (result-count col 2)
      (define index (result-index col 'index))
      (define-values (a b) (result-bounds col 'lines))
      (check-record (and (<= lower index) (= cursor a) (< a b) (<= b (vector-length rows))))
      (for ([i (in-range a b)])
        (define row (vector-ref rows i))
        (check-record (and (= (result-index row 'page) number) (= (result-index row 'column) index))))
      (values (add1 index) b)))
  final)

(: record-spreads (-> (Listof Json) (Listof Json) Void))
(define (record-spreads spreads lines)
  (define rows : (Vectorof Json) (list->vector lines))
  (define-values (_number _side last)
    (for/fold ([n : Natural 1] [prior : Json 'null] [cursor : Natural 0])
              ([spread (in-list spreads)] [index (in-naturals)])
      (result-count spread 2)
      (define pages (result-array spread 'pages))
      (check-record (and (= (result-index spread 'index) index) (pair? pages)))
      (for/fold ([number : Natural n] [previous : Json prior] [start : Natural cursor])
                ([page (in-list pages)])
        (define label? (recorded-fields (cons 'text recorded-text?) (cons 'size recorded-size)
                         (cons 'writing_mode (recorded-choice "vertical-rl" "horizontal-tb"))
                         (cons 'x recorded-int) (cons 'y recorded-int)))
        (define labels (for/list : (Listof Json) ([key (in-list '(running_head page_number))]
                             #:when (hash-has-key? (result-object page) key))
                         (result-value page key)))
        (result-count page (+ 3 (length labels)))
        (check-record (and (or (null? labels) (pair? (result-array page 'columns))) (andmap label? labels)))
        (define side (result-value page 'side))
        (check-record (and (= (result-index page 'number) number) (= (quotient number 2) index)
                           ((recorded-choice "left" "right") side) (not (equal? side previous))))
        (values (add1 number) side (record-columns page number start rows)))))
  (check-record (= last (vector-length rows))))

(struct note-part ([id : String] [mark : Json] [end : Natural] [at : Json] [next : Json] [side : Boolean]) #:transparent)

(: record-note (-> Json Json Json (Option note-part) note-part))
(define (record-note row line at prior)
  (define side? (and (json-object? row) (hash-has-key? row 'sidenote)))
  (define band? (hash-has-key? (result-object row) 'parallel_note))
  (define end? (or band? (hash-has-key? (result-object row) 'endnote)))
  (define note (result-value row (cond [band? 'parallel_note] [end? 'endnote] [side? 'sidenote] [else 'footnote])))
  (result-count note (if end? 3 4))
  (define-values (a b) (result-bounds line 'range))
  (define mark (result-value note 'anchor))
  (define back (result-value note 'previous))
  (define next (result-value note 'next))
  (define rule (if end? 'null (result-value note 'rule)))
  (define key (result-label row))
  (define moved? (not (and prior (equal? (note-part-at prior) at))))
  (check-record (or end? (not prior) (eq? (note-part-side prior) side?)))
  (check-record (and (recorded-anchor mark) (recorded-address back) (recorded-address next)))
  (when side?
    (define depth (result-index line 'block_extent))
    (check-record (and (positive? depth) (<= (+ (result-index row 'x) depth) 2147483647))))
  (if (and moved? (not end?))
      (check-record
       (and ((recorded-fields (cons 'x recorded-length) (cons 'y recorded-length)
                              (cons 'length recorded-positive) (cons 'thickness recorded-positive)) rule)
            (if side?
                (and (<= (+ (result-index row 'x) (result-index line 'block_extent)) (result-index rule 'x))
                     (<= (+ (result-index rule 'x) (result-index rule 'thickness)) 2147483647))
                (<= (+ (result-index rule 'y) (result-index rule 'thickness)) (result-index row 'y)))))
      (check-record (eq? rule 'null)))
  (if (and prior (equal? key (note-part-id prior)))
      (check-record (and (equal? mark (note-part-mark prior)) (= a (note-part-end prior))
                         (equal? (note-part-next prior) (if moved? at 'null))
                         (equal? back (if moved? (note-part-at prior) 'null))))
      (check-record (and (or (not prior) (eq? 'null (note-part-next prior))) (zero? a) (eq? back 'null))))
  (note-part key mark b at next side?))

(: record-rows (-> (Listof Json) Void))
(define (record-rows rows)
  (define marks : (Mutable-HashTable (Pairof String Natural) Boolean) (make-hash))
  (define ids : (Mutable-HashTable String Symbol) (make-hash))
  (define pending : (Mutable-HashTable (List Natural String Natural) Boolean) (make-hash))
  (define-values (final-margin final-endnote final-parallel)
    (for/fold ([margin : (Option note-part) #f] [ending : (Option note-part) #f]
               [parallel : (Option note-part) #f]) ([row (in-list rows)])
      (define fields (result-object row))
      (define id (result-label row))
      (define at (list (result-index row 'page) (result-index row 'column)))
      (check-record (and (recorded-length (result-value row 'x)) (recorded-length (result-value row 'y))))
      (cond
        [(hash-has-key? fields 'illustration)
         (result-count row 6)
         (check-record (recorded-picture (result-value row 'illustration))) (values margin ending parallel)]
        [(hash-has-key? fields 'table)
         (result-count row 6)
         (check-record (recorded-table (result-value row 'table))) (values margin ending parallel)]
        [else
         (define line (result-value row 'line))
         (define measure? (hash-has-key? fields 'measure))
         (define before? (hash-has-key? fields 'interlinear_before))
         (define end? (hash-has-key? fields 'endnote))
         (define band? (hash-has-key? fields 'parallel_note))
         (define prior (if band? parallel (if end? ending margin)))
         (define body-open? (or (not margin) (not (equal? (note-part-at margin) at))))
         (define note? (or band? end? (hash-has-key? fields 'footnote) (hash-has-key? fields 'sidenote)))
         (check-record (or band? (not parallel) (not (equal? (note-part-at parallel) at))))
         (result-count row (+ (if measure? 7 6) (if note? 1 0) (if before? 1 0)))
         (check-record (and (recorded-line line)
                            (or (not measure?) (recorded-positive (result-value row 'measure)))
                            (or (not before?) (recorded-positive (result-value row 'interlinear_before)))))
         (cond
           [note?
            (when end? (check-record (and measure? body-open?)))
            (when band? (check-record (and measure? (recorded-positive (result-value line 'block_extent)))))
            (define part (record-note row line at prior))
            (define mark (note-part-mark part))
            (unless (and prior (equal? (note-part-id prior) id))
              (define target (result-label mark))
              (define start (result-index mark 'offset))
              (check-record (not (hash-has-key? ids id)))
              (unless (hash-has-key? marks (cons target start))
                (define page (result-index row 'page))
                (check-record (and band? (even? page)))
                (hash-set! pending (list (add1 page) target start) #t))
              (hash-set! ids id 'footnote))
            (if band? (values margin ending part)
                (if end? (values margin part parallel) (values part ending parallel)))]
           [else
            (check-record (and (not (eq? (hash-ref ids id (lambda () 'body)) 'footnote)) body-open?
                               (or (not ending) (eq? 'null (note-part-next ending)))))
            (hash-set! ids id 'body)
            (for ([item (in-list (result-array line 'clusters))])
              (define-values (a _end) (result-bounds item 'range))
              (hash-set! marks (cons id a) #t)
              (hash-remove! pending (list (result-index row 'page) id a)))
            (values margin #f parallel)])])))
  (check-record (zero? (hash-count pending)))
  (for ([part (in-list (list final-margin final-endnote final-parallel))])
    (check-record (or (not part) (eq? 'null (note-part-next part))))))

(: result-geometry (-> (Option page-grid) Json))
(define (result-geometry grid)
  (if grid
      (hasheq 'width (page-grid-width grid) 'height (page-grid-height grid) 'line_extent (page-grid-measure grid))
      'null))

(: suite-document? (-> JsonObject Json Boolean))
(define (suite-document? request value)
  (with-handlers ([bad-record? (lambda ([_ : bad-record]) #f)])
    (cond
      [(hash-has-key? (result-object value) 'refusal)
       (result-count value 1)
       (document-refusal? (result-value value 'refusal))]
      [else
       (result-count value 4)
       (define grid (result-value value 'grid))
       (define lines (result-array value 'lines))
       (define spreads (result-array value 'spreads))
       (define message (recorded-fields (cons 'block_id recorded-text?) (cons 'diagnostic recorded-diagnostic)))
       (check-record ((recorded-items message) (result-value value 'diagnostics)))
       (check-record
        (with-handlers ([exn:fail? (lambda ([_ : exn:fail]) #t)])
          (define layout (recorded-page request))
          (and (equal? grid (result-geometry layout))
               (or (not layout)
                   (for/and : Boolean ([row (in-list lines)])
                     (< (result-index row 'column) (page-grid-columns layout)))))))
       (cond
         [(eq? grid 'null)
          (and (null? spreads) (andmap (recorded-fields (cons 'block_id recorded-text?) (cons 'line recorded-line)) lines))]
         [else
          (check-record ((recorded-fields (cons 'width recorded-positive) (cons 'height recorded-positive)
                                          (cons 'line_extent recorded-positive)) grid))
          (record-spreads spreads lines)
          (record-rows lines)
          #t])])))

(: suite-response? OutputCheck)
(define (suite-response? value)
  (or ((recorded-fields (cons 'lines (recorded-items recorded-line))
                        (cons 'diagnostics (recorded-items recorded-diagnostic))) value)
      ((recorded-fields (cons 'refusal
                              (recorded-fields (cons 'code (recorded-choice "input.break-inside-construct"))
                                               (cons 'range (recorded-range <=))))) value)
      ((recorded-fields
        (cons 'refusal
              (recorded-fields
               (cons 'code (recorded-choice "compose.construct-limit" "compose.tab-stop-limit" "compose.transition-limit"))
               (cons 'range (recorded-range (lambda ([first : Integer] [_ : Integer]) (zero? first))))))) value)))

(: line->request (->* (String) (Boolean Positive-Integer) (Option request)))
(define (line->request line [at-limit? #f] [number 1])
  (cond
    [(json-blank? line) #f]
    [at-limit? (fail "input exceeds the 200000 message limit")]
    [else (envelope->request (parse-json line number) number)]))


(: envelope->request (->* (Json) (Positive-Integer) request))
(define (envelope->request envelope [number 1])
  (unless (json-object? envelope) (fail "line ~a: message must be an object" number))
  (define version (member* envelope 'protocol))
  (define document? (equal? version document-protocol))
  (unless (or document? (equal? version protocol)) (fail "line ~a: unsupported protocol" number))
  (unless (equal? (member* envelope 'spec) specification) (fail "line ~a: unsupported specification" number))
  (define id (member* envelope 'id))
  (unless (and (string? id) (positive? (string-length id)))
    (fail "line ~a: id must be a non-empty string" number))
  (define body (member* envelope 'request))
  (when (missing? body) (fail "line ~a: request is required" number))
  (unless (json-object? body) (fail "line ~a: request must be an object" number))
  (for ([name (in-list (hash-keys envelope))])
    (case name
      [(protocol spec id request expected rules) (void)]
      [else (fail "line ~a: unexpected envelope field" number)]))
  (define expected? (hash-has-key? envelope 'expected))
  (unless (equal? expected? (hash-has-key? envelope 'rules))
    (fail "line ~a: expected and rules must occur together" number))
  (when expected?
    (unless (suite-rules? (hash-ref envelope 'rules)) (fail "line ~a: invalid suite rules" number))
    (define expected (hash-ref envelope 'expected))
    (unless (if document? (suite-document? body expected) (suite-response? expected))
      (fail "line ~a: invalid expected response" number)))
  (if document? (document-request id body number) (wire-request id body number)))

(: empty-layout (-> JsonObject))
(define (empty-layout)
  (hasheq 'lines '() 'diagnostics '()))

(: answer (-> request JsonObject))
(define (answer one)
  (if (document-request? one)
      (hasheq 'protocol document-protocol 'spec specification 'id (request-id one)
              'response (document-answer
                         (parse-document (request-body one) (wire-request-number one)
                                         (lambda ([st : StyleInput]) (void (resolve-style st)))
                                         check-page-tabs)))
      (paragraph-answer one)))

(struct page-row ([ordinal : Integer] [data : JsonObject]) #:transparent)

(: column-origin (-> page-grid Integer Integer))
(define (column-origin grid ordinal)
  (define columns (page-grid-columns grid))
  (define area (page-grid-band grid))
  (define shift
    (if (and area
             (or (equal? (parallel-area-edge area) "head")
                 (and (equal? (parallel-area-edge area) "fore-edge") (odd? (quotient ordinal columns)))))
        (parallel-width area) 0))
  (+ (* (remainder ordinal columns) (page-grid-column-step grid)) shift))

(: position-row (-> page-grid Integer Integer Integer JsonObject page-row))
(define (position-row grid ordinal start depth row)
  (position-inset-row grid ordinal start depth 0 row))

(: position-inset-row (-> page-grid Integer Integer Integer Integer JsonObject page-row))
(define (position-inset-row grid ordinal start depth inset row)
  (define columns (page-grid-columns grid))
  (define column (remainder ordinal columns))
  (define page (add1 (quotient ordinal columns)))
  (define vertical? (eq? (page-grid-mode grid) 'vertical-rl))
  (define inline (+ inset (column-origin grid ordinal)))
  (define across (- (page-grid-width grid) start depth))
  (page-row ordinal
            (hash-set (hash-set (hash-set (hash-set row 'page page) 'column column)
                                'x (if vertical? across inline))
                      'y (if vertical? inline start))))

(: page-text-fields (-> measured-block line JsonObject))
(define (page-text-fields block row)
  (define prior (interlinear-before (measured-block-text block) row))
  (define fields : JsonObject (hasheq 'block_id (measured-block-id block) 'line (line->json row)))
  (if (positive? prior) (hash-set fields 'interlinear_before prior) fields))

(: place-heading (-> page-grid Integer (U block-heading inline-title) measured-block (Listof line)
                     (Option (Pairof Integer (Listof page-row)))))
(define (place-heading grid initial heading block rows)
  (define width (and (block-heading? heading) (block-heading-columns heading)))
  (define first (if (and (block-heading? heading) (not width)) (heading-origin grid initial heading) initial))
  (define para (measured-block-text block))
  (define capacity (page-grid-lines grid))
  (define step (page-grid-line-step grid))
  (define leading (- step (page-grid-em grid)))
  (define-values (span inset gap)
    (if (inline-title? heading)
        (inline-frame grid (remainder initial capacity) heading (measured-block-text block))
        (values (block-heading-span heading) 0 leading)))
  (define spare
    (- (+ (* span step) gap) leading (for/sum : Integer ([one (in-list rows)]) (+ gap (reserved-depth para one)))))
  (and (pair? rows) first (>= spare 0)
       (andmap (lambda ([one : line]) (positive? (reserved-depth para one))) rows)
       (let-values ([(placed end)
                     (for/fold ([placed : (Listof page-row) '()]
                                [at : Integer (+ (* (remainder first capacity) step) (quotient spare 2))])
                               ([one (in-list rows)])
                       (define depth (reserved-depth para one))
                       (define fields (page-text-fields block one))
                        (define data : JsonObject
                          (if width
                              (hash-set fields 'measure (+ (page-grid-measure grid) (* (sub1 width) (page-grid-column-step grid))))
                              fields))
                       (values (cons (position-inset-row grid (quotient first capacity) at depth inset data) placed)
                               (+ at depth gap)))])
         (cons (+ first span) (reverse placed)))))


(: balance-ending (-> page-grid Integer Integer (Listof page-row) (Listof page-row)))
(define (balance-ending grid start end rows)
  (cond
    [(or (= start end) (= (page-grid-columns grid) 1)) rows]
    [else
     (define columns (page-grid-columns grid))
     (define capacity (page-grid-lines grid))
     (define per-page (* capacity columns))
     (define first (max start (* per-page (quotient (sub1 end) per-page))))
     (define ordinal (quotient first capacity))
     (define prefix (remainder first capacity))
     (define available (- columns (remainder ordinal columns)))
     (define size (+ prefix (- end first)))
     (define height (max (add1 prefix) (quotient (+ size (sub1 available)) available)))
     (let adjust : (Listof page-row) ([remaining : (Listof page-row) rows]
                                       [at : Integer (sub1 end)]
                                       [done : (Listof page-row) '()])
       (cond
         [(< at start) (append (reverse done) remaining)]
         [(null? remaining) (fail "Missing closing line")]
         [else
          (define sequential? (or (< at first) (eq? (page-grid-mode grid) 'vertical-rl)))
          (define index (if sequential? at (+ prefix (- at first))))
          (define step (if sequential? capacity height))
          (define placed
            (position-row grid (+ (if sequential? 0 ordinal) (quotient index step))
                          (* (remainder index step) (page-grid-line-step grid))
                          (page-grid-em grid) (page-row-data (car remaining))))
          (adjust (cdr remaining) (sub1 at) (cons placed done))]))]))

(: document-spreads (-> page-grid (Listof page-row) (Listof Json)))
(define (document-spreads grid rows)
  (define cols (page-grid-columns grid))
  (define spans : (HashTable Integer (Pairof Integer Integer)) (make-hash))
  (define last-column
    (for/fold ([last : Integer -1]) ([row (in-list rows)] [i (in-naturals)])
      (define k (page-row-ordinal row))
      (define start (car (hash-ref spans k (lambda () (cons i i)))))
      (hash-set! spans k (cons start (add1 i)))
      k))
  (define total (if (null? rows) 0 (add1 (quotient last-column cols))))
  (define by-page : (HashTable Integer (Listof Json)) (make-hash))
  (for ([k (in-list (sort (hash-keys spans) >))])
    (define number (add1 (quotient k cols)))
    (define span (hash-ref spans k))
    (define entry : Json (hasheq 'index (remainder k cols) 'lines (list (car span) (cdr span))))
    (hash-set! by-page number (cons entry (hash-ref by-page number (lambda () '())))))
  (define (page [number : Integer]) : Json
    (define left? (eq? (odd? number) (eq? (page-grid-mode grid) 'vertical-rl)))
    (define columns (hash-ref by-page number (lambda () '())))
    (hasheq 'number number 'side (if left? "left" "right") 'columns columns))
  (if (zero? total) '()
      (for/list : (Listof Json) ([spread (in-range (add1 (quotient total 2)))])
        (define first (* spread 2))
        (define pages
          (for/list : (Listof Json) ([i (in-range (max 1 first) (min (+ first 2) (add1 total)))])
            (page i)))
        (hasheq 'index spread 'pages pages))))

(: compose-paragraph (-> paragraph (U refusal (Pairof (Listof line) (Listof Diagnostic)))))
(define (compose-paragraph para)
  (with-handlers ([refusal? (lambda ([raised : refusal]) raised)])
    (define-values (lines diagnostics) (compose para))
    (cons lines diagnostics)))


(: note-gap (-> marked-line Integer))
(define (note-gap row) (quotient (add1 (line-block-extent (marked-line-item row))) 2))


(: column-address (-> page-grid Integer Json))
(define (column-address grid ordinal)
  (define columns (page-grid-columns grid))
  (list (add1 (quotient ordinal columns)) (remainder ordinal columns)))

(: marked-data (-> marked-line JsonObject))
(define (marked-data row)
  (hasheq 'block_id (marked-line-id row) 'line (line->json (marked-line-item row))))

(: bottom-notes (-> page-grid Integer Integer Integer (Listof marked-line) (Listof page-row)))
(define (bottom-notes grid ordinal before after backwards)
  (define side? (eq? (page-grid-mode grid) 'vertical-rl))
  (define cap (if side? (page-grid-width grid) (page-grid-height grid)))
  (define final (and (pair? backwards) (car backwards)))
  (define left (column-origin grid ordinal))
  (let loop : (Listof page-row) ([items : (Listof marked-line) backwards]
                                  [edge : Integer cap]
                                  [done : (Listof page-row) '()])
    (cond
      [(null? items) done]
      [else
       (define row (car items))
       (define note (marked-line-note row))

       (define line (marked-line-item row))
       (define first? (null? (cdr items)))
       (define top (- edge (line-block-extent line)))
       (define rule-at (- top (note-gap row) 2))
       (define origin (+ cap (marked-line-surplus row)))
       (define end (bytes-length (paragraph-source (measured-block-text (measured-note-block note)))))
       (define metadata : JsonObject
         (hasheq 'anchor (hasheq 'block_id (measured-note-target note) 'offset (measured-note-offset note))
                 'previous (if (and first? (positive? (line-start line))) (column-address grid before) 'null)
                 'next (if (and (eq? final row) (< (line-end line) end)) (column-address grid after) 'null)
                 'rule (if first?
                           (hasheq 'x (if side? (- origin rule-at 1) left) 'y (if side? left rule-at) 'length (max 1 (quotient (page-grid-measure grid) 3)) 'thickness 1)
                           'null)))
       (define fields (hash-set (marked-data row) (if side? 'sidenote 'footnote) metadata))
       (define placed (position-row grid ordinal top (line-block-extent line) fields))
       (define along (+ left (measured-note-inset note)))
       (define data (page-row-data placed))
       (define adjusted
         (page-row ordinal (if side? (hash-set (hash-set data 'x (- origin edge)) 'y along)
                               (hash-set data 'x along))))
       (loop (cdr items) (- top (note-gap row)) (cons adjusted done))])))


(: picture-row (-> page-grid Integer Integer picture String page-row))
(define (picture-row grid ordinal at pic label)
  (define width (extent-inline (picture-size pic)))
  (define depth (extent-block (picture-size pic)))
  (define mark : Json (hasheq 'block_id (picture-target pic) 'offset (picture-offset pic)))
  (define data : Json (hasheq 'anchor mark 'placement label 'size (hasheq 'inline width 'block depth)))
  (define fields : JsonObject (hasheq 'block_id (picture-id pic) 'illustration data))
  (position-inset-row grid ordinal at depth (quotient (- (page-grid-measure grid) width) 2) fields))


(struct note-plan ([margin : (Vectorof (Listof marked-line))] [band : (Listof marked-line)]
                   [reports : (Listof Json)]) #:transparent)

(: prepare-notes (-> measured-document page-grid (U JsonObject note-plan)))
(define (prepare-notes doc grid)
  (define by-source : (HashTable String (Listof marked-line)) (make-hash))
  (define side? (eq? (page-grid-mode grid) 'vertical-rl))
  (define mark marked-line-note)
  (define (earlier? [a : marked-line] [b : marked-line]) : Boolean
    (< (measured-note-offset (mark a)) (measured-note-offset (mark b))))
  (define (outside? [row : marked-line]) : Boolean
    (or (>= (measured-note-inset (mark row)) (page-grid-measure grid))
        (> (+ (line-block-extent (marked-line-item row)) (note-gap row) 2) (if side? (page-grid-width grid) (page-grid-height grid)))))
  (let register : (U JsonObject note-plan)
    ([notes : (Listof measured-note) (measured-document-notes doc)] [reports : (Listof Json) '()])
    (cond
      [(null? notes)
       (define blocks (measured-document-blocks doc))
       (define entries
         (for/vector : (Vectorof (Listof marked-line)) ([block (in-list blocks)])
           (define rows (hash-ref by-source (measured-block-id block) (lambda () '())))
           (sort (reverse rows) earlier?)))
       (define (in-band? [r : marked-line]) : Boolean (measured-note-parallel? (mark r)))
       (define band (filter in-band? (apply append (vector->list entries))))
       (define margin
         (for/vector : (Vectorof (Listof marked-line)) ([group (in-vector entries)])
           (filter (lambda ([r : marked-line]) (not (in-band? r))) group)))
       (define cap (if side? (page-grid-width grid) (page-grid-height grid)))
       (define problem
         (or (findf (lambda ([r : marked-line]) (> (line-block-extent (marked-line-item r)) cap)) band)
             (findf outside? (apply append (vector->list margin)))
             (for/fold ([found : (Option marked-line) #f])
                       ([block (in-list blocks)] [rows (in-vector entries)])
               (or found (and (measured-block-heading block) (pair? rows) (car rows))))))
       (cond
         [problem
          (define one (marked-line-item problem))
          (define code (cond [(in-band? problem) "layout.line-does-not-fit"]
                             [side? "layout.sidenote-does-not-fit"]
                             [else "layout.footnote-does-not-fit"]))
          (hasheq 'refusal (hasheq 'block_id (marked-line-id problem) 'code code
                                    'range (list (line-start one) (line-end one))))]
         [else (note-plan margin band (reverse reports))])]
      [else
       (define note (car notes))
       (define block (measured-note-block note))
       (define key (measured-block-id block))
       (define answer (compose-paragraph (measured-block-text block)))
       (cond
         [(refusal? answer)
          (define at (refusal-offset answer))
          (hasheq 'refusal (hasheq 'block_id key 'code (refusal-code answer) 'range (list at (refusal-end answer))))]
         [else
          (define target (measured-note-target note))
          (define prior (hash-ref by-source target (lambda () '())))
          (hash-set! by-source target
                     (for/fold ([kept : (Listof marked-line) prior]) ([one (in-list (car answer))])
                       (cons (marked-line key one note 0) kept)))
          (register (cdr notes)
                    (for/fold ([acc : (Listof Json) reports]) ([d (in-list (cdr answer))])
                      (cons (hasheq 'block_id key 'diagnostic (diagnostic->json d)) acc)))])])))

(struct band-line ([page : Integer] [target : Integer] [depth : Integer] [gap : Integer]
                   [row : marked-line]) #:transparent)

(: band-targets (-> page-grid parallel-area (Listof page-row) (Listof marked-line) (Vectorof band-line)))
(define (band-targets grid area body rows)
  (define vertical? (eq? (page-grid-mode grid) 'vertical-rl))
  (define (contains? [data : JsonObject] [mark : measured-note]) : Boolean
    (and (equal? (result-label data) (measured-note-target mark))
         (hash-has-key? data 'line)
         (let-values ([(lo hi) (result-bounds (result-value data 'line) 'range)])
           (and (<= lo (measured-note-offset mark)) (< (measured-note-offset mark) hi)))))
  (define (placed [row : marked-line] [ref : JsonObject]) : band-line
    (define item (marked-line-item row))
    (define first? (zero? (line-start item)))
    (define target (if vertical? (- (page-grid-width grid) (result-index ref 'x) (page-grid-em grid))
                       (result-index ref 'y)))
    (band-line (result-index ref 'page) (if first? target 0) (line-block-extent item)
               (if first? (parallel-area-note-gap area) (parallel-area-line-gap area)) row))
  (let scan : (Vectorof band-line) ([pending : (Listof page-row) body] [items : (Listof marked-line) rows]
                                    [done : (Listof band-line) '()])
    (cond
      [(null? items) (list->vector (reverse done))]
      [(null? pending) (fail "missing parallel reference")]
      [else
       (define data (page-row-data (car pending)))
       (if (contains? data (marked-line-note (car items)))
           (scan pending (cdr items) (cons (placed (car items) data) done))
           (scan (cdr pending) items done))])))


(: adjust-band (-> (Vectorof band-line) Integer Boolean (Vectorof (Pairof Integer Integer))))
(define (adjust-band lines limit spread?)
  (define size (vector-length lines))
  (define positions : (Vectorof (Pairof Integer Integer)) (make-vector size (cons 0 0)))
  (define (page [i : Integer]) : Integer (band-line-page (vector-ref lines i)))
  (define (need [first : Integer] [i : Integer]) : Integer
    (define row (vector-ref lines i))
    (+ (band-line-depth row) (if (= i first) 0 (band-line-gap row))))
  (define (fit [first : Integer] [last-page : Integer]) : Integer
    (let pack : Integer ([i : Integer first] [free : Integer limit])
      (if (and (< i size) (<= (page i) last-page) (<= (need first i) free))
          (pack (add1 i) (- free (need first i))) i)))
  (define (required-front [first : Integer] [end : Integer]) : Integer
    (let scan : Integer ([i : Integer end] [free : Integer limit] [gap : Integer 0])
      (cond
        [(= i first) i]
        [else
         (define row (vector-ref lines (sub1 i)))
         (define left (- free gap (band-line-depth row)))
         (if (negative? left) i (scan (sub1 i) left (band-line-gap row)))])))
  (define (fill! [first : Integer] [end : Integer] [p : Integer] [packed? : Boolean]) : Void
    (define slack (- limit (for/sum : Integer ([i (in-range first end)]) (need first i))))
    (let align : Void ([i : Integer first] [used : Integer 0] [delta : Integer 0])
      (when (< i end)
        (define row (vector-ref lines i))
        (define desired (cond [(or packed? (< (page i) p)) 0] [(> (page i) p) limit]
                              [else (band-line-target row)]))
        (define total (+ used (need first i)))
        (define start (- total (band-line-depth row)))
        (define shift (min slack (max delta (- desired start))))
        (vector-set! positions i (cons p (+ start shift)))
        (align (add1 i) total shift))))
  (let place : Void ([i : Integer 0] [previous : Integer 0])
    (when (< i size)
      (define next (max (page i) (add1 previous)))
      (define both? (and spread? (> next 1)))
      (define left (if both? (- next (remainder next 2)) next))
      (define right (if both? (add1 left) left))
      (define front (fit i right))
      (define stop (if both? (fit front right) front))
      (define packed? (and (< stop size) (<= (page stop) right)))
      (define local
        (let keep : Integer ([j : Integer i])
          (if (and (< j front) (<= (page j) left)) (keep (add1 j)) j)))
      (define cut (if (and both? (not packed?)) (max local (required-front i stop)) front))
      (fill! i cut left packed?)
      (fill! cut stop right packed?)
      (place stop right)))
  positions)

(: parallel-rows (-> page-grid (Listof page-row) (Listof marked-line) (Listof page-row)))
(define (parallel-rows grid body rows)
  (cond
    [(null? rows) '()]
    [else
     (define area (page-grid-band grid))
     (unless area (fail "missing parallel area"))
     (define vertical? (eq? (page-grid-mode grid) 'vertical-rl))
     (define limit (if vertical? (page-grid-width grid) (page-grid-height grid)))
     (define span (if vertical? (page-grid-height grid) (page-grid-width grid)))
     (define width (parallel-area-measure area))
     (define edge (parallel-area-edge area))
     (define column (sub1 (page-grid-columns grid)))
     (define lines (band-targets grid area body rows))
     (define points (adjust-band lines limit (parallel-area-spread? area)))
     (for/list : (Listof page-row) ([row (in-list rows)] [i (in-naturals)] [point (in-vector points)])
       (define page (car point))
       (define along (if (or (equal? edge "head") (and (equal? edge "fore-edge") (even? page))) 0 (- span width)))
       (define item (marked-line-item row))
       (define note (marked-line-note row))
       (define length (bytes-length (paragraph-source (measured-block-text (measured-note-block note)))))
       (define (link [j : Integer]) : Json
         (define neighbor (car (vector-ref points j)))
         (if (= neighbor page) 'null (list neighbor column)))
       (define meta : JsonObject
         (hasheq 'anchor (hasheq 'block_id (measured-note-target note) 'offset (measured-note-offset note))
                 'previous (if (positive? (line-start item)) (link (sub1 i)) 'null)
                 'next (if (< (line-end item) length) (link (add1 i)) 'null)))
       (define ordinal (sub1 (* page (page-grid-columns grid))))
       (define data (hash-set (hash-set (marked-data row) 'parallel_note meta) 'measure width))
       (define positioned (position-row grid ordinal (cdr point) (line-block-extent item) data))
       (page-row ordinal (hash-set (page-row-data positioned) (if vertical? 'y 'x) along)))]))

(: page-notes (-> page-grid (Listof paginated) (Listof page-row) (Listof marked-line) (Listof page-row)))
(define (page-notes grid results rows band)
  (define grouped : (HashTable Integer (Listof marked-line)) (make-hash))
  (for* ([result (in-list results)] [cut (in-list (paginated-cuts result))]
         [entry (in-list (page-cut-notes cut))])
    (define i (car entry))
    (hash-set! grouped i (cons (cdr entry) (hash-ref grouped i (lambda () '())))))
  (define notes
    (let place : (Listof page-row) ([keys : (Listof Integer) (sort (hash-keys grouped) <)]
                                    [before : Integer 0] [kept : (Listof page-row) '()])
      (cond
        [(null? keys) kept]
        [else
         (define i (car keys))
         (define rest (cdr keys))
         (define after (if (pair? rest) (car rest) i))
         (place rest i (append (bottom-notes grid i before after (hash-ref grouped i)) kept))])))
  (sort (append rows notes (parallel-rows grid rows band)) (lambda ([x : page-row] [y : page-row]) (< (page-row-ordinal x) (page-row-ordinal y)))))

(: table-row (-> page-grid table-part Json Json page-row))
(define (table-row grid part previous following)
  (define item (table-part-item part))
  (define ordinal (table-part-column part))
  (define first (table-part-first part))
  (define end (table-part-end part))
  (define depth (table-part-depth part))
  (define width (measured-table-width item))
  (define mark : Json (hasheq 'block_id (measured-table-target item) 'offset (measured-table-offset item)))
  (define data : Json
    (hasheq 'anchor mark 'rows (list first end) 'size (hasheq 'inline width 'block depth)
            'caption (table-part-caption? part) 'header (table-part-header? part)
            'leading_rule #t 'trailing_rule (or (measured-table-both? item) (table-part-last? part))
            'previous (if (zero? first) 'null previous)
            'next (if (table-part-last? part) 'null following)))
  (define fields : JsonObject (hasheq 'block_id (measured-table-id item) 'table data))
  (position-row grid ordinal (table-part-at part) depth fields))

(: endnote-rows (-> page-grid endnote measured-block paginated (Listof page-row)
                    (Listof page-row)))
(define (endnote-rows grid note block result prior)
  (define cuts (paginated-cuts result))
  (define lines (paginated-lines result))
  (unless (= (length cuts) (length lines)) (fail "incomplete endnote"))
  (define gap (endnote-gap grid note))
  (define step (page-grid-line-step grid))
  (define para (measured-block-text block))
  (define height (+ (* (sub1 (page-grid-lines grid)) step) (page-grid-em grid)))
  (define depths : (HashTable Integer Integer) (make-hash))
  (for ([cut (in-list cuts)] [one (in-list lines)])
    (define col (page-cut-column cut))
    (hash-set! depths col (+ (hash-ref depths col (lambda () (- gap))) gap (reserved-depth para one))))
  (define mark : JsonObject (hasheq 'block_id (endnote-target note) 'offset (endnote-offset note)))
  (define following : (Listof (Option page-cut)) (if (pair? cuts) (append (cdr cuts) '(#f)) '()))
  (define-values (rows _last _edge)
    (for/fold ([acc : (Listof page-row) prior] [last : (Option Integer) #f] [edge : Integer 0])
              ([cut (in-list cuts)] [one (in-list lines)] [after (in-list following)])
      (define col (page-cut-column cut))
      (define slot (page-cut-slot cut))
      (define total (hash-ref depths col))
      (define top (if (= (+ slot (endnote-slots grid total)) (page-grid-lines grid))
                      (- height total) (* slot step)))
      (define at (if (equal? last col) edge top))
      (define depth (reserved-depth para one))
      (define link : JsonObject
        (hasheq 'anchor mark
                'previous (if (and last (not (= last col))) (column-address grid last) 'null)
                'next (if (and after (not (= col (page-cut-column after))))
                          (column-address grid (page-cut-column after)) 'null)))
      (define fields : JsonObject
        (hash-set (hash-set (page-text-fields block one) 'measure (page-cut-measure cut)) 'endnote link))
      (define row (position-inset-row grid col at depth (page-cut-inset cut) fields))
      (values (cons row acc) col (+ at depth gap))))
  rows)

(: paginated-answer (-> measured-document page-grid Json (Listof picture) JsonObject))
(define (paginated-answer doc grid geometry pictures)
  (define blocks (measured-document-blocks doc))
  (define shared? (ormap (lambda ([block : measured-block]) (inline-title? (measured-block-heading block))) blocks))
  (define ends? (ormap measured-block-note blocks))
  (define step (page-grid-line-step grid))
  (define width (page-grid-measure grid))
  (define em (page-grid-em grid))
  (define depth (+ (* (sub1 (page-grid-lines grid)) step) em))
  (define titles
    (for/hash : (Immutable-HashTable String Boolean) ([block (in-list blocks)] #:when (measured-block-heading block))
      (values (measured-block-id block) #t)))
  (define invalid
    (findf (lambda ([pic : picture]) (or (> (extent-inline (picture-size pic)) width)
                                          (> (extent-block (picture-size pic)) depth)
                                          (and (picture-wrap pic) (hash-has-key? titles (picture-target pic))))) pictures))
  (define (plates [cut : page-cut] [acc : (Listof page-row)]) : (Listof page-row)
    (for/fold ([prior : (Listof page-row) acc]) ([p (in-list (page-cut-plates cut))])
      (cons (picture-row grid (placed-picture-column p) (placed-picture-at p) (placed-picture-item p) (placed-picture-label p)) prior)))
  (define (graphic [column : Integer] [image : (Pairof picture Integer)]) : page-row
    (define pic (car image))
    (define shape (picture-size pic))
    (define w (extent-inline shape))
    (define d (extent-block shape))
    (define spec (picture-wrap pic))
    (unless spec (fail "missing illustration side"))
    (define side (wrap-setting-side spec))
    (define mark : Json (hasheq 'block_id (picture-target pic) 'offset (picture-offset pic)))
    (define data : Json (hasheq 'anchor mark 'placement side 'size (hasheq 'inline w 'block d)))
    (position-inset-row grid column (* step (cdr image)) d (if (string=? side "inline-start") 0 (- width w))
                        (hasheq 'block_id (picture-id pic) 'illustration data)))
  (define tables (measured-document-tables doc))
  (define (invalid-table? [item : measured-table]) : Boolean
    (define rows (measured-table-rows item))
    (or (hash-has-key? titles (measured-table-target item)) (> (measured-table-width item) width)
        (ormap (lambda ([height : Integer]) (> height depth)) rows)
        (null? rows) (> (+ (measured-table-caption item) (measured-table-header item) (car rows)) depth)))
  (define (refuse-table [item : measured-table]) : JsonObject
    (hasheq 'refusal (hasheq 'block_id (measured-table-id item) 'code "layout.table-does-not-fit" 'range (list 0 0))))
  (cond
    [(and (not invalid) (pair? blocks))
     (define (body-rows [block : measured-block] [result : paginated]) : (Listof page-row)
       (reverse
        (for/fold ([acc : (Listof page-row) '()]) ([cut (in-list (paginated-cuts result))]
                                                  [one (in-list (paginated-lines result))])
          (define col (page-cut-column cut))
          (define plain (page-text-fields block one))
          (define fields : JsonObject
            (if (or shared? (ormap picture-wrap pictures))
                (hash-set plain 'measure (page-cut-measure cut))
                plain))
          (define body (position-inset-row grid col (* step (page-cut-slot cut)) em (page-cut-inset cut) fields))
          (define with-images
            (for/fold ([prior : (Listof page-row) acc]) ([image (in-list (page-cut-images cut))])
              (cons (graphic col image) prior)))
          (let include : (Listof page-row)
            ([parts : (Listof table-part) (page-cut-tables cut)] [previous : Json 'null]
             [rows : (Listof page-row) (plates cut (cons body with-images))])
            (cond
              [(null? parts) rows]
              [else
               (define part (car parts))
               (define tail (cdr parts))
               (define following (if (pair? tail) (column-address grid (table-part-column (car tail))) 'null))
               (include tail (column-address grid (table-part-column part))
                        (cons (table-row grid part previous following) rows))])))))
     (define (at [cut : page-cut]) : Integer
       (+ (* (page-grid-lines grid) (page-cut-column cut)) (page-cut-slot cut)))
     (define (finish [start : (Option Integer)] [count : Integer] [shallow? : Boolean]
                     [rows : (Listof page-row)]) : (Listof page-row)
       (if (and start shallow? (not shared?) (not ends?) (null? pictures) (null? tables) (andmap measured-note-parallel? (measured-document-notes doc)) (= 1 (page-grid-orphans grid) (page-grid-widows grid)))
           (balance-ending grid start (+ start count) rows)
           rows))
     (define (assemble [results : (Listof paginated)]) : (Listof page-row)
       (define-values (start count shallow? placed _protected)
         (for/fold ([first : (Option Integer) #f] [size : Integer 0]
                    [fits? : Boolean #t] [rows : (Listof page-row) '()] [protected : Integer 0])
                   ([block (in-list blocks)] [result (in-list results)])
           (define title (measured-block-heading block))
           (define note (measured-block-note block))
           (define cuts (paginated-cuts result))
           (define lines (paginated-lines result))
           (cond
             [note (values #f 0 #t (endnote-rows grid note block result rows) protected)]
             [title
              (unless (pair? cuts) (fail "missing heading"))
              (define dest (place-heading grid (at (car cuts)) title block lines))
              (unless dest (fail "invalid heading positions"))
              (define width (and (block-heading? title) (block-heading-columns title)))
              (define columns (page-grid-columns grid))
              (define full? (and width (= columns width) (zero? (page-cut-slot (car cuts)))))
              (define previous
                (if (or full? (and (block-heading? title) (member (block-heading-boundary title) '("page" "recto" "verso"))))
                    (finish first size fits? rows) rows))
              (define limit (if width (* columns (add1 (quotient (page-cut-column (car cuts)) columns))) protected))
              (values #f 0 #t (for/fold ([acc : (Listof page-row) (append (reverse (cdr dest)) previous)])
                                          ([cut (in-list cuts)]) (plates cut acc)) limit)]
             [else
              (define eligible (filter (lambda ([cut : page-cut]) (>= (page-cut-column cut) protected)) cuts))
              (values (or first (and (pair? eligible) (at (car eligible)))) (+ size (length eligible))
                      (and fits? (andmap (lambda ([one : line]) (<= (reserved-depth (measured-block-text block) one) em)) lines))
                      (append (reverse (body-rows block result)) rows) protected)])))
       (reverse (finish start count shallow? placed)))
     (define (reported [block : measured-block] [result : paginated]) : (Listof Json)
       (for/list : (Listof Json) ([d (in-list (paginated-reports result))])
         (hasheq 'block_id (measured-block-id block) 'diagnostic (diagnostic->json d))))
     (let prepare : JsonObject ([rest : (Listof measured-block) blocks] [inputs : (Listof page-source) '()])
       (cond
         [(pair? rest)
          (define block (car rest))
          (define title (measured-block-heading block))
          (define size (bytes-length (paragraph-source (measured-block-text block))))
          (define outside?
            (and (block-heading? title) (block-heading-columns title)
                 (> (+ (or (block-heading-first title) 0) (or (block-heading-columns title) 0)) (page-grid-columns grid))))
          (define item
            (with-handlers ([refusal? (lambda ([e : refusal]) e)])
              (prepare-page-source block pictures tables)))
          (cond
            [(refusal? item)
             (define at (refusal-offset item))
             (hasheq 'refusal (hasheq 'block_id (measured-block-id block) 'code (refusal-code item) 'range (list at (refusal-end item))))]
            [(and title (or outside? (zero? size)))
             (hasheq 'refusal (hasheq 'block_id (measured-block-id block)
                                       'code "layout.heading-does-not-fit" 'range (list 0 size)))]
            [else (prepare (cdr rest) (cons item inputs))])]
         [else
          (define plan (prepare-notes doc grid))
          (cond
            [(not (note-plan? plan)) plan]
            [(findf invalid-table? tables) => refuse-table]
            [else
             (define results (compose-pages (reverse inputs) grid (note-plan-margin plan)))
             (cond
            [(list? results)
             (define rows (page-notes grid results (assemble results) (note-plan-band plan)))
             (define reports (apply append (map reported blocks results)))
             (hasheq 'grid geometry 'lines (map page-row-data rows)
                     'spreads (document-spreads grid rows) 'diagnostics (append reports (note-plan-reports plan)))]
            [(measured-table? results) (refuse-table results)]
            [else
             (define block (vector-ref (list->vector blocks) results))
             (define end (bytes-length (paragraph-source (measured-block-text block))))
             (hasheq 'refusal (hasheq 'block_id (measured-block-id block)
                                      'code (if (measured-block-heading block)
                                                "layout.heading-does-not-fit" "layout.line-does-not-fit")
                                      'range (list 0 end)))])])]))]
    [else
     (hasheq 'refusal (hasheq 'block_id (picture-id (or invalid (and (pair? pictures) (car pictures)) (fail "missing illustration")))
                              'code "layout.illustration-does-not-fit" 'range (list 0 0)))]))

(: label-pages (-> page-grid JsonObject JsonObject JsonObject))
(define (label-pages grid copy result)
  (define vertical? (eq? (page-grid-mode grid) 'vertical-rl))
  (define em (page-grid-em grid))
  (define inset (if (hash-ref copy 'inset (lambda () vertical?)) em 0))
  (define (selected [key : Symbol]) : (Mutable-HashTable Natural Boolean)
    (define seen : (Mutable-HashTable Natural Boolean) (make-hash))
    (when (hash-has-key? copy key)
      (for ([page (in-list (result-array copy key))])
        (unless (exact-positive-integer? page) (reject-record))
        (hash-set! seen page #t)))
    seen)
  (define no-head (selected 'omit_heads_on))
  (define no-number (selected 'omit_numbers_on))
  (define at-foot (selected 'bottom_center_numbers_on))
  (define by-page : (Mutable-HashTable Natural (Listof JsonObject)) (make-hash))
  (for ([value (in-list (result-array result 'lines))])
    (define row (result-object value))
    (when (or (hash-has-key? row 'illustration) (hash-has-key? row 'table))
      (define n (result-index row 'page))
      (hash-set! by-page n (cons row (hash-ref by-page n (lambda () '()))))))
  (let/ec stop : JsonObject
    (define (reject [number : Natural]) : Nothing
      (define first
        (for/or : (Option String) ([row (in-list (result-array result 'lines))])
          (and (= (result-index row 'page) number) (result-label row))))
      (unless first (fail-input "missing printed page"))
      (stop (hasheq 'refusal (hasheq 'block_id first 'code "layout.label-does-not-fit" 'range '(0 0)))))
    (define (print-page [page : JsonObject]) : JsonObject
      (define number (result-index page 'number))
      (define left? (eq? (odd? number) vertical?))
      (define title
        (and (not (hash-has-key? no-head number))
             (hash-ref copy (if (odd? number) 'odd_head 'even_head) (lambda () #f))))
      (define (place [title : Json] [folio : Json]) : JsonObject
        (define head (hash-ref copy 'head_position (lambda () "top-outer")))
        (define foot
          (if (hash-has-key? at-foot number) "bottom-center"
              (hash-ref copy 'number_position (lambda () "bottom-outer"))))
        (define (upper? [p : Json]) : Boolean (or (equal? p "top-outer") (equal? p "top-center")))
        (define (center? [p : Json]) : Boolean (or (equal? p "bottom-center") (equal? p "top-center")))
        (define fore? (or (and title (equal? head "fore-edge")) (and folio (equal? foot "fore-edge"))))
        (define line-gap (- (page-grid-line-step grid) em))
        (define gap (cond [(hash-has-key? copy 'gap) (result-index copy 'gap)]
                          [fore? line-gap] [vertical? em] [else (+ em (quotient (add1 em) 2))]))
        (define width (page-grid-width grid))
        (define height (page-grid-height grid))
        (define shift
          (cond
            [(and title folio)
             (define dims (result-value title 'size))
             (define w (result-index dims 'inline))
             (define h (result-index dims 'block))
             (define m (result-index folio 'inline))
             (cond
               [fore? (when (> (+ (* 9 em) w m) height) (reject number)) 0]
               [(not (eq? (upper? head) (upper? foot))) 0]
               [(center? head)
                (when (or (center? foot) (> (+ inset m) (quotient (- width w) 2))) (reject number)) 0]
               [(center? foot) (when (> (+ inset w) (quotient (- width m) 2)) (reject number)) 0]
               [else (+ m h (if (equal? (hash-ref copy 'pair_spacing (lambda () #f)) "one-and-half")
                               (quotient (add1 h) 2) h))])]
            [else 0]))
        (define (box [head? : Boolean] [text : Json] [size : Json]) : JsonObject
          (define w (result-index size 'inline))
          (define h (result-index size 'block))
          (define p (if head? head foot))
          (define margin (cond [fore? (* (if head? 4 5) em)]
                               [(center? p) (quotient (- width w) 2)]
                               [else (+ inset (if head? shift 0))]))
          (define limit (if fore? height width))
          (define along (if (if fore? head? left?) margin (- limit margin w)))
          (define across (if (if fore? left? (upper? p)) (- 0 gap h) (+ (if fore? width height) gap)))
          (unless (and (eq? fore? (equal? p "fore-edge"))
                       (if fore? (and vertical? (>= gap line-gap)) (if vertical? (>= gap em) (> gap em)))
                       (>= margin 0) (<= (+ margin w) limit) (i32? gap) (i32? across) (i32? (+ across h)))
            (reject number))
          (hasheq 'text text 'size size 'writing_mode (if fore? "vertical-rl" "horizontal-tb")
                  'x (if fore? across along) 'y (if fore? along across)))
        (define numbered
          (if folio (hash-set page 'page_number (box #f (number->string number) folio)) page))
        (if title
            (hash-set numbered 'running_head (box #t (result-value title 'text) (result-value title 'size)))
            numbered))
      (define folio
        (and (not (hash-has-key? no-number number))
             (hash-ref copy 'page_number (lambda () #f))))
      (define objects (hash-ref by-page number (lambda () '())))
      (define omit?
        (and folio (pair? objects)
             (not (equal? (hash-ref copy 'number_clearance (lambda () #f)) "overlap"))
             (let* ([only (place #f folio)]
                    [box (result-value only 'page_number)]
                    [fore? (equal? (result-value box 'writing_mode) "vertical-rl")]
                    [along (result-index box (if fore? 'y 'x))]
                    [across (result-value box (if fore? 'x 'y))]
                    [end (+ along (result-index folio 'inline))])
               (unless (exact-integer? across) (reject-record))
               (for/or : Boolean ([row (in-list objects)])
                 (define item (if (hash-has-key? row 'table) 'table 'illustration))
                 (define dims (result-value (result-value row item) 'size))
                 (define span (result-index dims (if (eq? fore? vertical?) 'inline 'block)))
                 (define depth (result-index dims (if (eq? fore? vertical?) 'block 'inline)))
                 (define u (result-index row (if fore? 'y 'x)))
                 (define v (result-index row (if fore? 'x 'y)))
                 (define edge (cond [(negative? across) 0]
                                    [fore? (sub1 (page-grid-width grid))]
                                    [else (sub1 (page-grid-height grid))]))
                 (and (< u end) (< along (+ u span)) (<= v edge) (< edge (+ v depth)))))))
      (place title (and (not omit?) folio)))
    (hash-set result 'spreads
      (for/list : (Listof Json) ([spread (in-list (result-array result 'spreads))])
        (hash-set (result-object spread) 'pages
          (for/list : (Listof Json) ([page (in-list (result-array spread 'pages))])
            (if (null? (result-array page 'columns)) page (print-page (result-object page)))))))))

(: document-answer (-> measured-document JsonObject))
(define (document-answer document)
  (define grid (measured-document-grid document))
  (define geometry : Json
    (if grid
        (hasheq 'width (page-grid-width grid) 'height (page-grid-height grid)
                'line_extent (page-grid-measure grid))
        'null))
  (define pictures (measured-document-pictures document))
  (define result
    (if (and grid (pair? (measured-document-blocks document)))
        (paginated-answer document grid geometry pictures)
        (continuous-answer (measured-document-blocks document) geometry)))
  (define copy (and grid (page-grid-labels grid)))
  (if (and grid copy (hash-has-key? result 'spreads)) (label-pages grid copy result) result))

(: continuous-answer (-> (Listof measured-block) Json JsonObject))
(define (continuous-answer blocks geometry)
  (let loop : JsonObject ([remaining : (Listof measured-block) blocks]
                          [rows : (Listof Json) '()] [notes : (Listof Json) '()])
    (cond
      [(null? remaining)
       (hasheq 'grid geometry 'diagnostics (reverse notes) 'lines (reverse rows) 'spreads '())]
      [else
       (define block (car remaining))
       (define id (measured-block-id block))
       (define result (compose-paragraph (measured-block-text block)))
       (cond
         [(refusal? result)
          (define at (refusal-offset result))
          (hasheq 'refusal (hasheq 'block_id id 'code (refusal-code result) 'range (list at (refusal-end result))))]
         [else
          (loop (cdr remaining)
                (for/fold ([acc : (Listof Json) rows]) ([one (in-list (car result))])
                  (cons (hasheq 'block_id id 'line (line->json one)) acc))
                (for/fold ([acc : (Listof Json) notes]) ([note (in-list (cdr result))])
                  (cons (hasheq 'block_id id 'diagnostic (diagnostic->json note)) acc)))])])))

(: paragraph-answer (-> request JsonObject))
(define (paragraph-answer one)
  (define number (and (wire-request? one) (wire-request-number one)))
  (define para (parse-request (request-body one) number
                              (lambda ([settings : StyleInput]) (void (resolve-style settings)))))
  (define result (compose-paragraph para))
  (response-envelope (request-id one)
                     (if (refusal? result)
                         (refusal->json result)
                         (layout->json (car result) (cdr result)))))

(: refusal->json (-> refusal JsonObject))
(define (refusal->json one)
  (hasheq 'refusal
          (hasheq 'code (refusal-code one)
                  'range (list (refusal-offset one) (refusal-end one)))))

(: layout->json (-> (Listof line) (Listof Diagnostic) JsonObject))
(define (layout->json lines diagnostics)
  (hasheq 'lines (for/list : (Listof Json) ([one : line (in-list lines)]) (line->json one))
          'diagnostics
          (for/list : (Listof Json) ([one : Diagnostic (in-list diagnostics)])
            (diagnostic->json one))))

(: line->json (-> line JsonObject))
(define (line->json one)
  (hasheq 'range (list (line-start one) (line-end one))
          'inline_origin (clamp-i32 (line-inline-origin one))
          'block_origin (clamp-i32 (line-block-origin one))
          'inline_extent (clamp-i32 (line-inline-extent one))
          'block_extent (clamp-i32 (line-block-extent one))
          'clusters
          (for/list : (Listof Json) ([each : placed (in-list (line-clusters one))])
            (placement->json each))
          'attachments
          (for/list : (Listof Json) ([each : attached (in-list (line-attachments one))])
            (attachment->json each))
          'trims
          (for/list : (Listof Json) ([each : trimmed (in-list (line-trims one))])
            (trim->json each))))

(: trim->json (-> trimmed JsonObject))
(define (trim->json one)
  (hasheq 'cluster (trimmed-cluster one)
          'amount (clamp-i32 (trimmed-amount one))
          'side (if (trimmed-before? one) "before" "after")
          'rule (trimmed-rule one)))

(: attachment->json (-> attached JsonObject))
(define (attachment->json one)
  (hasheq 'construct (attached-construct one)
          'range (list (attached-start one) (attached-end one))
          'inline (clamp-i32 (attached-inline one))
          'block (clamp-i32 (attached-block one))
          'advance (clamp-i32 (attached-advance one))
          'size (hasheq 'inline (extent-inline (attached-size one))
                        'block (extent-block (attached-size one)))
          'writing_mode (writing-mode->json (attached-writing-mode one))
          'transform (transform->json (attached-transform one))
          'symbol (let ([found (attached-symbol one)])
                    (if found (string found) 'null))))

(: placement->json (-> placed JsonObject))
(define (placement->json one)
  (hasheq 'origin (hasheq 'cluster (placed-index one))
          'range (list (placed-start one) (placed-end one))
          'inline (clamp-i32 (placed-inline one))
          'block (clamp-i32 (placed-block one))
          'advance (clamp-i32 (placed-advance one))
          'size (hasheq 'inline (extent-inline (placed-size one))
                        'block (extent-block (placed-size one)))
          'frame (frame->json (placed-frame one))
          'writing_mode (writing-mode->json (placed-writing-mode one))
          'transform (transform->json (placed-transform one))))

(: diagnostic->json (-> Diagnostic JsonObject))
(define (diagnostic->json one)
  (cond
    [(frame-advance-diagnostic? one)
     (hasheq 'code "layout.frame-contradicts-advance"
             'severity "warning"
             'range (list (frame-advance-diagnostic-start one) (frame-advance-diagnostic-end one))
             'jlreq "3.1.2")]
    [(overfull-diagnostic? one)
     (hasheq 'code "layout.overfull"
             'severity "warning"
             'range (list (overfull-diagnostic-start one) (overfull-diagnostic-end one))
             'jlreq "3.8.1")]
    [else
     (hasheq 'code "layout.widow"
             'severity "warning"
             'range (list (widow-diagnostic-start one) (widow-diagnostic-end one))
             'jlreq "3.5.4")]))

(: frame->json (-> Frame String))
(define (frame->json value)
  (case value
    [(full-em) "full-em"]
    [(proportional) "proportional"]
    [else "half-em"]))

(: writing-mode->json (-> WritingMode String))
(define (writing-mode->json value)
  (if (eq? value 'vertical-rl) "vertical-rl" "horizontal-tb"))

(: transform->json (-> OutputTransform String))
(define (transform->json value)
  (case value
    [(rotate-clockwise) "rotate-clockwise"]
    [(tate-chu-yoko) "tate-chu-yoko"]
    [else "identity"]))

(: response-envelope (-> String JsonObject JsonObject))
(define (response-envelope id response)
  (hasheq 'protocol protocol 'spec specification 'id id 'response response))

(: write-response (-> JsonObject Output-Port Void))
(define (write-response envelope out)
  (write-json envelope out)
  (write-char #\newline out))
