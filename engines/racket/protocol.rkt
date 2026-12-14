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

(define protocol : String "jlreq.conformance/1")
(define document-protocol : String "jlreq.conformance/2")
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
        [(equal? code "layout.heading-does-not-fit") (zero? start)]
        [(or (equal? code "layout.footnote-does-not-fit") (equal? code "layout.line-does-not-fit"))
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
  (for/fold ([cursor : Natural initial])
            ([col (in-list (result-array page 'columns))] [index (in-naturals)])
    (result-count col 2)
    (define-values (a b) (result-bounds col 'lines))
    (check-record (and (= (result-index col 'index) index) (= cursor a) (< a b) (<= b (vector-length rows))))
    (for ([i (in-range a b)])
      (define row (vector-ref rows i))
      (check-record (and (= (result-index row 'page) number) (= (result-index row 'column) index))))
    b))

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

(struct note-part ([id : String] [mark : Json] [end : Natural] [at : Json] [next : Json]) #:transparent)

(: record-note (-> Json Json Json (Option note-part) note-part))
(define (record-note row line at prior)
  (define note (result-value row 'footnote))
  (result-count note 4)
  (define-values (a b) (result-bounds line 'range))
  (define mark (result-value note 'anchor))
  (define back (result-value note 'previous))
  (define next (result-value note 'next))
  (define rule (result-value note 'rule))
  (define key (result-label row))
  (define moved? (not (and prior (equal? (note-part-at prior) at))))
  (check-record (and (recorded-anchor mark) (recorded-address back) (recorded-address next)))
  (if moved?
      (check-record
       (and ((recorded-fields (cons 'x recorded-length) (cons 'y recorded-length)
                              (cons 'length recorded-positive) (cons 'thickness recorded-positive)) rule)
            (<= (+ (result-index rule 'y) (result-index rule 'thickness)) (result-index row 'y))))
      (check-record (eq? rule 'null)))
  (if (and prior (equal? key (note-part-id prior)))
      (check-record (and (equal? mark (note-part-mark prior)) (= a (note-part-end prior))
                         (equal? (note-part-next prior) (if moved? at 'null))
                         (equal? back (if moved? (note-part-at prior) 'null))))
      (check-record (and (or (not prior) (eq? 'null (note-part-next prior))) (zero? a) (eq? back 'null))))
  (note-part key mark b at next))

(: record-rows (-> (Listof Json) Void))
(define (record-rows rows)
  (define marks : (Mutable-HashTable (Pairof String Natural) Boolean) (make-hash))
  (define ids : (Mutable-HashTable String Symbol) (make-hash))
  (define last
    (for/fold ([prior : (Option note-part) #f]) ([row (in-list rows)])
      (define fields (result-object row))
      (define id (result-label row))
      (define at (list (result-index row 'page) (result-index row 'column)))
      (check-record (and (recorded-length (result-value row 'x)) (recorded-length (result-value row 'y))))
      (cond
        [(hash-has-key? fields 'illustration)
         (result-count row 6)
         (check-record (recorded-picture (result-value row 'illustration))) prior]
        [(hash-has-key? fields 'table)
         (result-count row 6)
         (check-record (recorded-table (result-value row 'table))) prior]
        [else
         (define line (result-value row 'line))
         (define measure? (hash-has-key? fields 'measure))
         (define note? (hash-has-key? fields 'footnote))
         (result-count row (+ (if measure? 7 6) (if note? 1 0)))
         (check-record (and (recorded-line line) (or (not measure?) (recorded-positive (result-value row 'measure)))))
         (cond
           [note?
            (define part (record-note row line at prior))
            (define mark (note-part-mark part))
            (unless (and prior (equal? (note-part-id prior) id))
              (check-record (and (not (hash-has-key? ids id))
                                 (hash-has-key? marks (cons (result-label mark) (result-index mark 'offset)))))
              (hash-set! ids id 'footnote))
            part]
           [else
            (check-record (and (not (eq? (hash-ref ids id (lambda () 'body)) 'footnote))
                               (or (not prior) (not (equal? (note-part-at prior) at)))))
            (hash-set! ids id 'body)
            (for ([item (in-list (result-array line 'clusters))])
              (define-values (a _end) (result-bounds item 'range))
              (hash-set! marks (cons id a) #t))
            prior])])))
  (check-record (or (not last) (eq? 'null (note-part-next last)))))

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
          (equal? grid (result-geometry (measured-document-grid (parse-document request))))))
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
                                               (cons 'range (recorded-range <=))))) value)))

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

(: position-row (-> page-grid Integer Integer Integer JsonObject page-row))
(define (position-row grid ordinal start depth row)
  (position-inset-row grid ordinal start depth 0 row))

(: position-inset-row (-> page-grid Integer Integer Integer Integer JsonObject page-row))
(define (position-inset-row grid ordinal start depth inset row)
  (define columns (page-grid-columns grid))
  (define column (remainder ordinal columns))
  (define page (add1 (quotient ordinal columns)))
  (define vertical? (eq? (page-grid-mode grid) 'vertical-rl))
  (define inline (+ inset (* column (page-grid-column-step grid))))
  (define across (- (page-grid-width grid) start depth))
  (page-row ordinal
            (hash-set (hash-set (hash-set (hash-set row 'page page) 'column column)
                                'x (if vertical? across inline))
                      'y (if vertical? inline start))))

(: place-heading (-> page-grid Integer block-heading String (Listof line)
                     (Option (Pairof Integer (Listof page-row)))))
(define (place-heading grid initial heading id rows)
  (define first (heading-origin grid initial heading))
  (define span (block-heading-span heading))
  (define capacity (page-grid-lines grid))
  (define step (page-grid-line-step grid))
  (define gap (- step (page-grid-em grid)))
  (define spare
    (- (* span step) (for/sum : Integer ([one (in-list rows)]) (+ gap (line-block-extent one)))))
  (and (pair? rows) first (>= spare 0)
       (andmap (lambda ([one : line]) (positive? (line-block-extent one))) rows)
       (let-values ([(placed end)
                     (for/fold ([placed : (Listof page-row) '()]
                                [at : Integer (+ (* (remainder first capacity) step) (quotient spare 2))])
                               ([one (in-list rows)])
                       (define depth (line-block-extent one))
                       (define data : JsonObject (hasheq 'block_id id 'line (line->json one)))
                       (values (cons (position-row grid (quotient first capacity) at depth data) placed)
                               (+ at depth gap)))])
         (cons (+ first span) (reverse placed)))))

(: place-block (-> (Option page-grid) Integer measured-block (Listof line)
                   (Option (Pairof Integer (Listof page-row)))))
(define (place-block grid start block rows)
  (define id (measured-block-id block))
  (define heading (measured-block-heading block))
  (cond
    [(and grid heading) (place-heading grid start heading id rows)]
    [else
     (cons (+ start (length rows))
           (for/list : (Listof page-row) ([one (in-list rows)] [i (in-naturals)])
             (define data : JsonObject (hasheq 'block_id id 'line (line->json one)))
             (cond
               [grid
                (define capacity (page-grid-lines grid))
                (define at (+ start i))
                (position-row grid (quotient at capacity)
                              (* (remainder at capacity) (page-grid-line-step grid))
                              (page-grid-em grid) data)]
               [else (page-row 0 data)])))]))

(: balance-ending (-> (Option page-grid) Integer Integer (Listof page-row) (Listof page-row)))
(define (balance-ending grid start end rows)
  (cond
    [(or (not grid) (= start end) (= (page-grid-columns grid) 1)) rows]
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

(define-type ComposedBlocks (HashTable String (Listof line)))

(: footnote-events (-> measured-document ComposedBlocks (Listof marked-line)))
(define (footnote-events document layouts)
  (define marks : (HashTable String (Listof measured-note)) (make-hash))
  (for ([note (in-list (reverse (measured-document-notes document)))])
    (define key (measured-note-target note))
    (hash-set! marks key (cons note (hash-ref marks key (lambda () '())))))
  (define (before? [a : measured-note] [b : measured-note]) : Boolean
    (< (measured-note-offset a) (measured-note-offset b)))
  (reverse
   (for/fold ([rows : (Listof marked-line) '()]) ([block (in-list (measured-document-blocks document))])
     (define id (measured-block-id block))
     (define pending (sort (hash-ref marks id (lambda () '())) before?))
     (let body : (Listof marked-line) ([lines : (Listof line) (hash-ref layouts id)]
                                        [refs : (Listof measured-note) pending]
                                        [done : (Listof marked-line) rows])
       (cond
         [(null? lines) (if (null? refs) done (fail "unplaced footnote mark"))]
         [else
          (define one (car lines))
          (let attach : (Listof marked-line) ([left : (Listof measured-note) refs]
                                               [acc : (Listof marked-line) (cons (marked-line id one #f) done)])
            (cond
              [(or (null? left) (>= (measured-note-offset (car left)) (line-end one)))
               (body (cdr lines) left acc)]
              [else
               (define note (car left))
               (define key (measured-block-id (measured-note-block note)))
               (attach (cdr left)
                       (for/fold ([next : (Listof marked-line) acc]) ([row (in-list (hash-ref layouts key))])
                         (cons (marked-line key row note) next)))]))])))))

(: note-gap (-> marked-line Integer))
(define (note-gap row) (quotient (add1 (line-block-extent (marked-line-item row))) 2))

(: body-depth (-> page-grid marked-line Integer))
(define (body-depth grid row)
  (max (page-grid-em grid) (line-block-extent (marked-line-item row))))

(: column-address (-> page-grid Integer Json))
(define (column-address grid ordinal)
  (define columns (page-grid-columns grid))
  (list (add1 (quotient ordinal columns)) (remainder ordinal columns)))

(: marked-data (-> marked-line JsonObject))
(define (marked-data row)
  (hasheq 'block_id (marked-line-id row) 'line (line->json (marked-line-item row))))

(: bottom-notes (-> page-grid Integer (Listof marked-line) (Listof page-row)))
(define (bottom-notes grid ordinal backwards)
  (define final (and (pair? backwards) (car backwards)))
  (define left (* (remainder ordinal (page-grid-columns grid)) (page-grid-column-step grid)))
  (let loop : (Listof page-row) ([items : (Listof marked-line) backwards]
                                  [edge : Integer (page-grid-height grid)]
                                  [done : (Listof page-row) '()])
    (cond
      [(null? items) done]
      [else
       (define row (car items))
       (define note (marked-line-note row))
       (unless note (fail "missing note"))
       (define line (marked-line-item row))
       (define first? (null? (cdr items)))
       (define top (- edge (line-block-extent line)))
       (define rule-at (- top (note-gap row) 2))
       (define end (bytes-length (paragraph-source (measured-block-text (measured-note-block note)))))
       (define metadata : JsonObject
         (hasheq 'anchor (hasheq 'block_id (measured-note-target note) 'offset (measured-note-offset note))
                 'previous (if (and first? (positive? (line-start line))) (column-address grid (sub1 ordinal)) 'null)
                 'next (if (and (eq? final row) (< (line-end line) end)) (column-address grid (add1 ordinal)) 'null)
                 'rule (if first?
                           (hasheq 'x left 'y rule-at 'length (max 1 (quotient (page-grid-measure grid) 3)) 'thickness 1)
                           'null)))
       (define fields (hash-set (marked-data row) 'footnote metadata))
       (define placed (position-row grid ordinal top (line-block-extent line) fields))
       (define adjusted (page-row ordinal (hash-set (page-row-data placed) 'x (+ left (measured-note-inset note)))))
       (loop (cdr items) (- top (note-gap row)) (cons adjusted done))])))

(: noted-columns (-> page-grid (Listof marked-line) (U marked-line (Listof page-row))))
(define (noted-columns grid events)
  (define space (- (page-grid-line-step grid) (page-grid-em grid)))
  (define full (page-grid-height grid))
  (let loop : (U marked-line (Listof page-row))
    ([pending : (Listof marked-line) events] [ordinal : Integer 0]
     [top : Integer 0] [foot : Integer 0] [notes : (Listof marked-line) '()]
     [done : (Listof page-row) '()])
    (define item (and (pair? pending) (car pending)))
    (define note (and item (marked-line-note item)))
    (define depth (cond [(not item) 0]
                        [note (line-block-extent (marked-line-item item))]
                        [else (body-depth grid item)]))
    (define upper (if note top (+ top depth (if (zero? top) 0 space))))
    (define lower (if (and item note) (+ foot depth (note-gap item) (if (null? notes) 2 0)) foot))
    (define used (+ upper lower (if (and (> upper 0) (> lower 0)) space 0)))
    (cond
      [(or (not item) (null? pending) (> used full))
       (define previous (append (reverse (bottom-notes grid ordinal notes)) done))
       (cond [(not item) (reverse previous)]
             [(and (zero? top) (zero? foot)) item]
             [else (loop pending (add1 ordinal) 0 0 '() previous)])]
      [note
       (if (or (>= (measured-note-inset note) (page-grid-measure grid)) (<= depth 0))
           item (loop (cdr pending) ordinal upper lower (cons item notes) done))]
      [else
       (define placed (position-row grid ordinal (- upper depth) depth (marked-data item)))
       (loop (cdr pending) ordinal upper lower notes (cons placed done))])))

(define-type PictureMarks (Listof (Pairof Integer picture)))

(: picture-marks (-> (Listof marked-line) (Listof picture) PictureMarks))
(define (picture-marks rows pictures)
  (define pending : (HashTable String (Listof picture)) (make-hash))
  (define (before? [a : picture] [b : picture]) : Boolean
    (< (picture-offset a) (picture-offset b)))
  (for ([pic (in-list (reverse (sort pictures before?)))])
    (define key (picture-target pic))
    (hash-set! pending key (cons pic (hash-ref pending key (lambda () '())))))
  (define marks
    (for/fold ([acc : PictureMarks '()]) ([row (in-list rows)] [i (in-naturals)])
      (define key (marked-line-id row))
      (define end (line-end (marked-line-item row)))
      (let attach : PictureMarks ([left : (Listof picture) (hash-ref pending key (lambda () '()))]
                                  [done : PictureMarks acc])
        (cond
          [(and (pair? left) (< (picture-offset (car left)) end))
           (attach (cdr left) (cons (cons i (car left)) done))]
          [else (hash-set! pending key left) done]))))
  (unless (= (length marks) (length pictures)) (fail "unplaced illustration mark"))
  (reverse marks))

(: illustrated-rows (-> page-grid (Listof marked-line) (Listof picture) (U picture (Listof page-row))))
(define (illustrated-rows grid rows pictures)
  (define count (page-grid-lines grid))
  (define step (page-grid-line-step grid))
  (define gap (- step (page-grid-em grid)))
  (define height (- (* step count) gap))
  (define (body [slot : Integer] [limit : Integer] [used : Integer] [pending : (Listof marked-line)]
                [result : (Listof page-row)]) : (Values Integer (Listof marked-line) (Listof page-row))
    (cond
      [(and (< slot limit) (pair? pending))
       (define row (position-row grid (quotient slot count) (* (remainder slot count) step)
                                 (page-grid-em grid) (marked-data (car pending))))
       (body (add1 slot) limit (add1 used) (cdr pending) (cons row result))]
      [else (values used pending result)]))
  (define total (length rows))
  (let place : (U picture (Listof page-row)) ([slot : Integer 0] [used : Integer 0]
                                               [waiting : (Listof marked-line) rows]
                                               [marks : PictureMarks (picture-marks rows pictures)]
                                               [done : (Listof page-row) '()])
    (cond
      [(null? marks)
       (define-values (_ rest acc) (body slot (+ slot total) used waiting done))
       (reverse acc)]
      [else
       (define pic (cdar marks))
       (define width (extent-inline (picture-size pic)))
       (define depth (extent-block (picture-size pic)))
       (define after (+ slot (max 0 (- (add1 (caar marks)) used))))
       (define edge (* count (add1 (quotient (sub1 after) count))))
       (define room (max 0 (- (* (- edge after) step) gap)))
       (define cells (add1 (quotient (sub1 (+ depth gap)) step)))
       (define-values (first at label)
         (cond
           [(<= depth room)
            (values after (+ (* (remainder after count) step) (quotient (- (* cells step) gap depth) 2))
                    "after-reference")]
           [(and (>= (- edge cells) slot)
                 (>= (* room (picture-outside pic)) (* (- depth room) (picture-inside pic))))
            (values (- edge cells) (- height depth) "column-foot")]
           [else (values edge 0 "next-column")]))
       (cond
         [(or (> depth height) (> width (page-grid-measure grid))) pic]
         [else
          (define-values (taken rest prior) (body slot first used waiting done))
          (define anchor : Json (hasheq 'block_id (picture-target pic) 'offset (picture-offset pic)))
          (define data : Json (hasheq 'size (hasheq 'inline width 'block depth) 'anchor anchor 'placement label))
          (define fields : JsonObject (hasheq 'block_id (picture-id pic) 'illustration data))
          (define inset (quotient (- (page-grid-measure grid) width) 2))
          (define placed (position-inset-row grid (quotient first count) at depth inset fields))
          (place (+ first cells) taken rest (cdr marks) (cons placed prior))])])))

(define-type PageItem (U measured-block marked-line measured-table picture))
(define-type PageMarks (Listof (Pairof Natural (Listof PageItem))))

(: combined-items (-> measured-document ComposedBlocks (Listof PageItem)))
(define (combined-items doc layouts)
  (define marks : (HashTable String PageMarks) (make-hash))
  (define (add! [key : String] [index : Natural] [items : (Listof PageItem)]) : Void
    (define entry : (Pairof Natural (Listof PageItem)) (cons index items))
    (define prior : PageMarks (hash-ref marks key (lambda () '())))
    (hash-set! marks key (cons entry prior)))
  (for ([note (in-list (measured-document-notes doc))])
    (define id (measured-block-id (measured-note-block note)))
    (add! (measured-note-target note) (measured-note-offset note)
          (for/list : (Listof PageItem) ([one (in-list (hash-ref layouts id))]) (marked-line id one note))))
  (for ([pic (in-list (measured-document-pictures doc))])
    (add! (picture-target pic) (picture-offset pic) (list pic)))
  (for ([item (in-list (measured-document-tables doc))])
    (add! (measured-table-target item) (measured-table-offset item) (list item)))
  (define (earlier? [a : (Pairof Natural (Listof PageItem))] [b : (Pairof Natural (Listof PageItem))]) : Boolean
    (< (car a) (car b)))
  (reverse
   (for/fold ([acc : (Listof PageItem) '()]) ([block (in-list (measured-document-blocks doc))])
     (define key (measured-block-id block))
     (define refs (sort (reverse (hash-ref marks key (lambda () '()))) earlier?))
     (cond
       [(measured-block-heading block)
        (for/fold ([result : (Listof PageItem) (cons block acc)]) ([entry (in-list refs)])
          (append (reverse (cdr entry)) result))]
       [else
        (let body : (Listof PageItem) ([rows : (Listof line) (hash-ref layouts key)]
                                        [pending : PageMarks refs] [done : (Listof PageItem) acc])
          (cond
            [(null? rows) (if (null? pending) done (fail "unplaced reference"))]
            [else
             (define one (car rows))
             (let attach : (Listof PageItem) ([items : PageMarks pending]
                                             [out : (Listof PageItem) (cons (marked-line key one #f) done)])
               (if (and (pair? items) (< (caar items) (line-end one)))
                   (attach (cdr items) (append (reverse (cdar items)) out))
                   (body (cdr rows) items out)))]))]))))

(struct previous-line ([slot : Integer] [row : marked-line]) #:transparent)
(struct working-column ([ordinal : Integer] [slot : Integer] [free : Integer] [foot : (Listof marked-line)]
                        [rows : (Listof page-row)] [pending : (Option picture)]) #:transparent)
(struct unplaced ([id : String] [code : String] [start : Integer] [end : Integer]) #:transparent)
(define-type PageAnswer (U unplaced (Listof page-row)))

(: picture-row (-> page-grid Integer Integer picture String page-row))
(define (picture-row grid ordinal at pic label)
  (define width (extent-inline (picture-size pic)))
  (define depth (extent-block (picture-size pic)))
  (define mark : Json (hasheq 'block_id (picture-target pic) 'offset (picture-offset pic)))
  (define data : Json (hasheq 'anchor mark 'placement label 'size (hasheq 'inline width 'block depth)))
  (define fields : JsonObject (hasheq 'block_id (picture-id pic) 'illustration data))
  (position-inset-row grid ordinal at depth (quotient (- (page-grid-measure grid) width) 2) fields))

(: combined-rows (-> page-grid ComposedBlocks (Listof PageItem) PageAnswer))
(define (combined-rows grid layouts items)
  (define count (page-grid-lines grid))
  (define step (page-grid-line-step grid))
  (define gap (- step (page-grid-em grid)))
  (define capacity (- (* count step) gap))
  (define (cells [depth : Integer]) : Integer (add1 (quotient (sub1 (+ depth gap)) step)))
  (define (used [n : Integer]) : Integer (if (zero? n) 0 (- (* n step) gap)))
  (define (limit [col : working-column]) : Integer
    (- (working-column-free col) (if (null? (working-column-foot col)) 0 gap)))
  (define (finish [col : working-column]) : (Listof page-row)
    (append (reverse (bottom-notes grid (working-column-ordinal col) (working-column-foot col)))
            (working-column-rows col)))
  (define (move [col : working-column]) : working-column
    (define n (add1 (working-column-ordinal col)))
    (define pic (working-column-pending col))
    (if pic
        (working-column n (cells (extent-block (picture-size pic))) capacity '()
                        (cons (picture-row grid n 0 pic "next-column") (finish col)) #f)
        (working-column n 0 capacity '() (finish col) #f)))
  (define (take-rows [left : Integer] [index : Integer] [rows : (Listof Integer)])
    : (Values Integer Integer (Listof Integer))
    (if (and (pair? rows) (<= (car rows) left))
        (take-rows (- left (car rows)) (add1 index) (cdr rows))
        (values index left rows)))
  (define (fragment [item : measured-table] [col : working-column] [first : Integer] [rows : (Listof Integer)])
    : (Option working-column)
    (define ordinal (working-column-ordinal col))
    (define slot (working-column-slot col))
    (define page (add1 (quotient ordinal (page-grid-columns grid))))
    (define width (measured-table-width item))
    (define show? (or (zero? first) (measured-table-every? item) (even? page)
                      (eq? (page-grid-mode grid) 'horizontal-tb)))
    (define header (if show? (measured-table-header item) 0))
    (define caption (if (zero? first) (measured-table-caption item) 0))
    (define at (if (zero? slot) 0 (+ (used slot) (or (measured-table-gap item) gap))))
    (define-values (end rest later) (take-rows (- (limit col) at caption header) first rows))
    (cond
      [(or (> width (page-grid-measure grid))
           (and (= end first) (zero? slot) (null? (working-column-foot col)))) #f]
      [(or (= end first) (>= slot count)) (fragment item (move col) first rows)]
      [else
       (define depth (- (limit col) at rest))
       (define mark : Json (hasheq 'block_id (measured-table-target item) 'offset (measured-table-offset item)))
       (define data : Json
         (hasheq 'anchor mark 'rows (list first end) 'size (hasheq 'inline width 'block depth)
                 'caption (positive? caption) 'header (positive? header)
                 'leading_rule #t 'trailing_rule (or (measured-table-both? item) (null? later))
                 'previous (if (zero? first) 'null (column-address grid (sub1 ordinal)))
                 'next (if (null? later) 'null (column-address grid (add1 ordinal)))))
       (define fields : JsonObject (hasheq 'block_id (measured-table-id item) 'table data))
       (define placed (cons (position-row grid ordinal at depth fields) (working-column-rows col)))
       (define after (working-column ordinal (cells (+ at depth)) (working-column-free col)
                                     (working-column-foot col) placed #f))
       (if (null? later) after (fragment item (move after) end later))]))
  (define (walk [col : working-column] [left : (Listof PageItem)]) : PageAnswer
    (scan-items col '() left))
  (define (scan-items [col : working-column] [trail : (Listof previous-line)] [left : (Listof PageItem)]) : PageAnswer
    (define ordinal (working-column-ordinal col))
    (define slot (working-column-slot col))
    (define free (working-column-free col))
    (define foot (working-column-foot col))
    (define rows (working-column-rows col))
    (define pending (working-column-pending col))
    (cond
      [(null? left) (reverse (finish (if pending (move col) col)))]
      [else
       (define event (car left))
       (define rest (cdr left))
       (cond
         [(marked-line? event)
          (define text (marked-line-item event))
          (define note (marked-line-note event))
          (define depth (line-block-extent text))
          (define id (marked-line-id event))
          (cond
            [note
             (define cost (+ depth (note-gap event)))
             (define after (- free cost (if (null? foot) 2 0)))
             (cond
               [(or (<= depth 0) (> (+ cost 2) capacity)
                    (>= (measured-note-inset note) (page-grid-measure grid)))
                (unplaced id "layout.footnote-does-not-fit" (line-start text) (line-end text))]
               [(< after (* slot step)) (walk (move col) left)]
               [else (walk (working-column ordinal slot after (cons event foot) rows pending) rest)])]
            [else
             (define after (+ slot (cells depth)))
             (cond
               [(or (<= depth 0) (> depth capacity))
                (unplaced id "layout.line-does-not-fit" (line-start text) (line-end text))]
               [(or (> after count) (> (used after) (limit col))) (walk (move col) left)]
               [else
                (define row (position-row grid ordinal (* slot step) depth (marked-data event)))
                (scan-items (working-column ordinal after free foot (cons row rows) pending)
                            (cons (previous-line slot event) trail) rest)])])]
         [pending (walk (move col) left)]
         [(measured-block? event)
          (define id (measured-block-id event))
          (define title (measured-block-heading event))
          (unless title (fail "missing heading"))
          (define placed (place-heading grid (+ (* ordinal count) slot) title id (hash-ref layouts id)))
          (cond
            [(not placed)
             (unplaced id "layout.heading-does-not-fit" 0 (bytes-length (paragraph-source (measured-block-text event))))]
            [else
             (define dest (quotient (sub1 (car placed)) count))
             (define after (- (car placed) (* count dest)))
             (define reversed (reverse (cdr placed)))
             (cond
               [(not (= dest ordinal))
                (walk (working-column dest after capacity '() (append reversed (finish col)) #f) rest)]
               [(and (pair? foot) (>= (used after) (limit col))) (walk (move col) left)]
               [else (walk (working-column ordinal after free foot (append reversed rows) #f) rest)])])]
         [(picture? event)
          (define depth (extent-block (picture-size event)))
          (define room (- (limit col) (* slot step)))
          (cond
            [(or (> depth capacity) (> (extent-inline (picture-size event)) (page-grid-measure grid)))
             (unplaced (picture-id event) "layout.illustration-does-not-fit" 0 0)]
            [(and (> depth room) (positive? room)
                  (>= (* room (picture-outside event)) (* (- depth room) (picture-inside event))))
             (define at (- (limit col) depth))
             (let displace : PageAnswer ([remaining : (Listof previous-line) trail]
                                        [prior : (Listof page-row) rows]
                                        [moved : (Listof PageItem) rest])
               (cond
                 [(or (null? remaining) (null? prior))
                  (walk (working-column ordinal slot free foot rows event) rest)]
                 [else
                  (define before (previous-line-slot (car remaining)))
                  (define later (cons (previous-line-row (car remaining)) moved))
                  (cond
                    [(> (* before step) at) (displace (cdr remaining) (cdr prior) later)]
                    [else
                     (define row (picture-row grid ordinal at event "column-foot"))
                     (walk (move (working-column ordinal before free foot (cons row (cdr prior)) #f)) later)])]))]
            [(> depth room) (walk (working-column ordinal slot free foot rows event) rest)]
            [else
             (define slots (cells depth))
             (define at (+ (* slot step) (quotient (- (min room (used slots)) depth) 2)))
             (define row (picture-row grid ordinal at event "after-reference"))
             (walk (working-column ordinal (+ slot slots) free foot (cons row rows) #f) rest)])]
         [else
          (define after (fragment event col 0 (measured-table-rows event)))
          (if after (walk after rest)
              (unplaced (measured-table-id event) "layout.table-does-not-fit" 0 0))])]))
  (walk (working-column 0 0 capacity '() '() #f) items))

(: footnote-answer (-> measured-document page-grid Json JsonObject))
(define (footnote-answer doc grid geometry)
  (define layouts : ComposedBlocks (make-hash))
  (define all (append (measured-document-blocks doc) (map measured-note-block (measured-document-notes doc))))
  (let loop : JsonObject ([remaining : (Listof measured-block) all] [reports : (Listof Json) '()])
    (cond
      [(null? remaining)
       (define events (footnote-events doc layouts))
       (define pictures (measured-document-pictures doc))
       (define tables (measured-document-tables doc))
       (define heading? (ormap measured-block-heading (measured-document-blocks doc)))
       (define ordered
         (cond [(or (pair? tables) heading? (and (pair? pictures) (pair? (measured-document-notes doc))))
                (combined-rows grid layouts (combined-items doc layouts))]
               [(pair? pictures) (illustrated-rows grid events pictures)]
               [else (noted-columns grid events)]))
       (cond
         [(unplaced? ordered)
          (hasheq 'refusal (hasheq 'block_id (unplaced-id ordered) 'code (unplaced-code ordered)
                                   'range (list (unplaced-start ordered) (unplaced-end ordered))))]
         [(picture? ordered)
          (hasheq 'refusal (hasheq 'block_id (picture-id ordered) 'code "layout.illustration-does-not-fit"
                                   'range '(0 0)))]
         [(marked-line? ordered)
          (define line (marked-line-item ordered))
          (hasheq 'refusal (hasheq 'block_id (marked-line-id ordered) 'code "layout.footnote-does-not-fit"
                                   'range (list (line-start line) (line-end line))))]
         [else
          (hasheq 'grid geometry 'diagnostics (reverse reports)
                  'lines (map page-row-data ordered) 'spreads (document-spreads grid ordered))])]
      [else
       (define block (car remaining))
       (define key (measured-block-id block))
       (define result (compose-paragraph (measured-block-text block)))
       (cond
         [(refusal? result)
          (define at (refusal-offset result))
          (hasheq 'refusal (hasheq 'block_id key 'code (refusal-code result) 'range (list at at)))]
         [else
          (hash-set! layouts key (car result))
          (loop (cdr remaining)
                (for/fold ([acc : (Listof Json) reports]) ([report (in-list (cdr result))])
                  (cons (hasheq 'block_id key 'diagnostic (diagnostic->json report)) acc)))])])))

(define-type NotePlan (Pairof (Vectorof (Listof marked-line)) (Listof Json)))

(: prepare-notes (-> measured-document page-grid (U JsonObject NotePlan)))
(define (prepare-notes doc grid)
  (define by-source : (HashTable String (Listof marked-line)) (make-hash))
  (define (mark [row : marked-line]) : measured-note
    (or (marked-line-note row) (fail "missing mark")))
  (define (earlier? [a : marked-line] [b : marked-line]) : Boolean
    (< (measured-note-offset (mark a)) (measured-note-offset (mark b))))
  (define (outside? [row : marked-line]) : Boolean
    (or (>= (measured-note-inset (mark row)) (page-grid-measure grid))
        (> (+ (line-block-extent (marked-line-item row)) (note-gap row) 2) (page-grid-height grid))))
  (let register : (U JsonObject NotePlan)
    ([notes : (Listof measured-note) (measured-document-notes doc)] [reports : (Listof Json) '()])
    (cond
      [(null? notes)
       (define blocks (measured-document-blocks doc))
       (define entries
         (for/vector : (Vectorof (Listof marked-line)) ([block (in-list blocks)])
           (define rows (hash-ref by-source (measured-block-id block) (lambda () '())))
           (sort (reverse rows) earlier?)))
       (define problem
         (or (findf outside? (apply append (vector->list entries)))
             (for/fold ([found : (Option marked-line) #f])
                       ([block (in-list blocks)] [rows (in-vector entries)])
               (or found (and (measured-block-heading block) (pair? rows) (car rows))))))
       (cond
         [problem
          (define one (marked-line-item problem))
          (hasheq 'refusal (hasheq 'block_id (marked-line-id problem) 'code "layout.footnote-does-not-fit"
                                    'range (list (line-start one) (line-end one))))]
         [else (cons entries (reverse reports))])]
      [else
       (define note (car notes))
       (define block (measured-note-block note))
       (define key (measured-block-id block))
       (define answer (compose-paragraph (measured-block-text block)))
       (cond
         [(refusal? answer)
          (define at (refusal-offset answer))
          (hasheq 'refusal (hasheq 'block_id key 'code (refusal-code answer) 'range (list at at)))]
         [else
          (define target (measured-note-target note))
          (define prior (hash-ref by-source target (lambda () '())))
          (hash-set! by-source target
                     (for/fold ([kept : (Listof marked-line) prior]) ([one (in-list (car answer))])
                       (cons (marked-line key one note) kept)))
          (register (cdr notes)
                    (for/fold ([acc : (Listof Json) reports]) ([d (in-list (cdr answer))])
                      (cons (hasheq 'block_id key 'diagnostic (diagnostic->json d)) acc)))])])))

(: page-notes (-> page-grid (Listof paginated) (Listof page-row) (Listof page-row)))
(define (page-notes grid results rows)
  (define grouped : (HashTable Integer (Listof marked-line)) (make-hash))
  (for* ([result (in-list results)] [cut (in-list (paginated-cuts result))]
         [entry (in-list (page-cut-notes cut))])
    (define i (car entry))
    (hash-set! grouped i (cons (cdr entry) (hash-ref grouped i (lambda () '())))))
  (define notes
    (for/fold ([kept : (Listof page-row) '()]) ([(i backwards) (in-hash grouped)])
      (append (bottom-notes grid i backwards) kept)))
  (sort (append rows notes) (lambda ([x : page-row] [y : page-row]) (< (page-row-ordinal x) (page-row-ordinal y)))))

(: table-row (-> page-grid table-part page-row))
(define (table-row grid part)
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
            'previous (if (zero? first) 'null (column-address grid (sub1 ordinal)))
            'next (if (table-part-last? part) 'null (column-address grid (add1 ordinal)))))
  (define fields : JsonObject (hasheq 'block_id (measured-table-id item) 'table data))
  (position-row grid ordinal (table-part-at part) depth fields))

(: paginated-answer (-> measured-document page-grid Json (Listof picture) JsonObject))
(define (paginated-answer doc grid geometry pictures)
  (define blocks (measured-document-blocks doc))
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
       (define id (measured-block-id block))
       (reverse
        (for/fold ([acc : (Listof page-row) '()]) ([cut (in-list (paginated-cuts result))]
                                                  [one (in-list (paginated-lines result))])
          (define col (page-cut-column cut))
          (define fields : JsonObject
            (if (not (ormap picture-wrap pictures))
               (hasheq 'line (line->json one) 'block_id id)
               (hasheq 'line (line->json one) 'block_id id 'measure (page-cut-measure cut))))
          (define body (position-inset-row grid col (* step (page-cut-slot cut)) em (page-cut-inset cut) fields))
          (define with-images
            (for/fold ([prior : (Listof page-row) acc]) ([image (in-list (page-cut-images cut))])
              (cons (graphic col image) prior)))
          (for/fold ([rows : (Listof page-row) (plates cut (cons body with-images))]) ([part (in-list (page-cut-tables cut))])
            (cons (table-row grid part) rows)))))
     (define (at [cut : page-cut]) : Integer
       (+ (* (page-grid-lines grid) (page-cut-column cut)) (page-cut-slot cut)))
     (define (finish [start : (Option Integer)] [count : Integer] [shallow? : Boolean]
                     [rows : (Listof page-row)]) : (Listof page-row)
       (if (and start shallow? (null? pictures) (null? tables) (null? (measured-document-notes doc)) (= 1 (page-grid-orphans grid) (page-grid-widows grid)))
           (balance-ending grid start (+ start count) rows)
           rows))
     (define (assemble [results : (Listof paginated)]) : (Listof page-row)
       (define-values (start count shallow? placed)
         (for/fold ([first : (Option Integer) #f] [size : Integer 0]
                    [fits? : Boolean #t] [rows : (Listof page-row) '()])
                   ([block (in-list blocks)] [result (in-list results)])
           (define title (measured-block-heading block))
           (define cuts (paginated-cuts result))
           (define lines (paginated-lines result))
           (cond
             [title
              (unless (pair? cuts) (fail "missing heading"))
              (define dest (place-heading grid (at (car cuts)) title (measured-block-id block) lines))
              (unless dest (fail "invalid heading positions"))
              (define previous
                (if (member (block-heading-boundary title) '("page" "recto" "verso"))
                    (finish first size fits? rows) rows))
              (values #f 0 #t (for/fold ([acc : (Listof page-row) (append (reverse (cdr dest)) previous)])
                                          ([cut (in-list cuts)]) (plates cut acc)))]
             [else
              (values (or first (and (pair? cuts) (at (car cuts)))) (+ size (length cuts))
                      (and fits? (andmap (lambda ([one : line]) (<= (line-block-extent one) em)) lines))
                      (append (reverse (body-rows block result)) rows))])))
       (reverse (finish start count shallow? placed)))
     (define (reported [block : measured-block] [result : paginated]) : (Listof Json)
       (for/list : (Listof Json) ([d (in-list (paginated-reports result))])
         (hasheq 'block_id (measured-block-id block) 'diagnostic (diagnostic->json d))))
     (let prepare : JsonObject ([rest : (Listof measured-block) blocks] [inputs : (Listof page-source) '()])
       (cond
         [(pair? rest)
          (define block (car rest))
          (define item
            (with-handlers ([refusal? (lambda ([e : refusal]) e)])
              (prepare-page-source block pictures tables)))
          (cond
            [(refusal? item)
             (define at (refusal-offset item))
             (hasheq 'refusal (hasheq 'block_id (measured-block-id block) 'code (refusal-code item) 'range (list at at)))]
            [(and (measured-block-heading block) (zero? (bytes-length (paragraph-source (measured-block-text block)))))
             (hasheq 'refusal (hasheq 'block_id (measured-block-id block)
                                       'code "layout.heading-does-not-fit" 'range (list 0 0)))]
            [else (prepare (cdr rest) (cons item inputs))])]
         [else
          (define plan (prepare-notes doc grid))
          (cond
            [(not (pair? plan)) plan]
            [(findf invalid-table? tables) => refuse-table]
            [else
             (define results (compose-pages (reverse inputs) grid (car plan)))
             (cond
            [(list? results)
             (define rows (page-notes grid results (assemble results)))
             (define reports (apply append (map reported blocks results)))
             (hasheq 'grid geometry 'lines (map page-row-data rows)
                     'spreads (document-spreads grid rows) 'diagnostics (append reports (cdr plan)))]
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
      (define title (hash-ref copy (if (odd? number) 'odd_head 'even_head) (lambda () #f)))
      (define folio (hash-ref copy 'page_number (lambda () #f)))
      (define head (hash-ref copy 'head_position (lambda () "top-outer")))
      (define foot (hash-ref copy 'number_position (lambda () "bottom-outer")))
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
   (cond
    [(and grid (pair? (measured-document-blocks document)))
     (paginated-answer document grid geometry pictures)]
    [(and grid (or (pair? (measured-document-notes document)) (pair? pictures)
                   (pair? (measured-document-tables document)))) (footnote-answer document grid geometry)]
    [else (block-answer document grid geometry)]))
  (define copy (and grid (page-grid-labels grid)))
  (if (and grid copy (hash-has-key? result 'spreads)) (label-pages grid copy result) result))

(: block-answer (-> measured-document (Option page-grid) Json JsonObject))
(define (block-answer document grid geometry)
  (let loop : JsonObject ([remaining : (Listof measured-block) (measured-document-blocks document)]
                          [slot : Integer 0] [start : Integer 0]
                          [rows : (Listof page-row) '()] [notes : (Listof Json) '()])
    (cond
      [(null? remaining)
       (define ordered (reverse (balance-ending grid start slot rows)))
       (hasheq 'grid geometry 'diagnostics (reverse notes)
               'lines (map page-row-data ordered)
               'spreads (if grid (document-spreads grid ordered) '()))]
      [else
       (define block (car remaining))
       (define id (measured-block-id block))
       (define result (compose-paragraph (measured-block-text block)))
       (cond
         [(refusal? result)
          (define at (refusal-offset result))
          (hasheq 'refusal (hasheq 'block_id id 'code (refusal-code result) 'range (list at at)))]
         [else
          (define placement (place-block grid slot block (car result)))
          (define heading (measured-block-heading block))
          (define previous
            (if (and heading (member (block-heading-boundary heading) '("recto" "verso" "page")))
                (balance-ending grid start slot rows) rows))
          (if placement
              (loop (cdr remaining) (car placement) (if heading (car placement) start)
                    (append (reverse (cdr placement)) previous)
                    (for/fold ([acc : (Listof Json) notes]) ([note (in-list (cdr result))])
                      (cons (hasheq 'block_id id 'diagnostic (diagnostic->json note)) acc)))
              (hasheq 'refusal
                      (hasheq 'block_id id 'code "layout.heading-does-not-fit"
                              'range (list 0 (bytes-length (paragraph-source (measured-block-text block)))))))])])))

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
                  'range (list (refusal-offset one) (refusal-offset one)))))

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
