#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require "arith.rkt"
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
(struct document-request request () #:transparent)
(struct missing () #:transparent)
(define absent (missing))
(define-type OutputTransform (U 'identity 'rotate-clockwise 'tate-chu-yoko))

(: fail (-> String Any * Nothing))
(define (fail template . arguments)
  (raise (exn:fail (apply format template arguments) (current-continuation-marks))))

(: member* (-> JsonObject Symbol (U Json missing)))
(define (member* object name)
  (hash-ref object name (lambda () absent)))

(: line->request (-> String (Option request)))
(define (line->request line)
  (if (json-blank? line)
      #f
      (envelope->request (parse-one-json line))))

(: parse-one-json (-> String Json))
(define (parse-one-json text)
  (with-handlers ([exn:fail?
                   (lambda ([raised : exn:fail])
                     (fail "the line is not JSON: ~a" (exn-message raised)))])
    (parse-json text)))

(: exact-string (-> JsonObject Symbol String Void))
(define (exact-string envelope name wanted)
  (define found (member* envelope name))
  (cond
    [(missing? found) (fail "the envelope does not state ~a" name)]
    [(not (string? found)) (fail "~a is not a string" name)]
    [(not (string=? found wanted))
     (fail "~a is `~a`, and this engine speaks `~a`" name found wanted)]
    [else (void)]))

(: envelope->request (-> Json request))
(define (envelope->request envelope)
  (unless (json-object? envelope)
    (fail "the message is not a JSON object"))
  (define document? (equal? (member* envelope 'protocol) document-protocol))
  (unless document? (exact-string envelope 'protocol protocol))
  (exact-string envelope 'spec specification)
  (define id
    (let ([found (member* envelope 'id)])
      (cond
        [(missing? found) (fail "the envelope does not state id")]
        [(not (string? found)) (fail "id is not a string")]
        [(string=? found "") (fail "id is empty")]
        [else found])))
  (define body
    (let ([found (member* envelope 'request)])
      (cond
        [(missing? found) (fail "the envelope does not state request")]
        [(not (json-object? found)) (fail "request is not a JSON object")]
        [else found])))
  (for ([name (in-list (hash-keys envelope))])
    (case name
      [(protocol spec id request) (void)]
      [(expected) (fail "the envelope states expected, which the runner strips before sending")]
      [else (fail "the envelope states `~a`, which protocol v1 does not carry" name)]))
  (if document? (document-request id body) (request id body)))

(: empty-layout (-> JsonObject))
(define (empty-layout)
  (hasheq 'lines '() 'diagnostics '()))

(: answer (-> request JsonObject))
(define (answer one)
  (if (document-request? one)
      (hasheq 'protocol document-protocol 'spec specification 'id (request-id one)
              'response (document-answer (parse-document (request-body one))))
      (paragraph-answer one)))

(: page-rows (-> page-grid (Listof JsonObject) (Listof JsonObject)))
(define (page-rows grid rows)
  (define capacity (page-grid-lines grid))
  (define columns (page-grid-columns grid))
  (define vertical? (eq? (page-grid-mode grid) 'vertical-rl))
  (for/list : (Listof JsonObject) ([row (in-list rows)] [i (in-naturals)])
    (define ordinal (quotient i capacity))
    (define column (remainder ordinal columns))
    (define page (add1 (quotient ordinal columns)))
    (define slot (remainder i capacity))
    (define inline (* column (page-grid-column-step grid)))
    (define block (* (if vertical? (- capacity 1 slot) slot) (page-grid-line-step grid)))
    (hash-set (hash-set (hash-set (hash-set row 'page page) 'column column)
                        'x (if vertical? block inline))
              'y (if vertical? inline block))))

(: document-spreads (-> page-grid Natural (Listof Json)))
(define (document-spreads grid n)
  (define capacity (page-grid-lines grid))
  (define page-size (* capacity (page-grid-columns grid)))
  (define total (quotient (+ n (sub1 page-size)) page-size))
  (define (page [number : Integer]) : Json
    (define start (* (sub1 number) page-size))
    (define end (min n (+ start page-size)))
    (define left? (eq? (odd? number) (eq? (page-grid-mode grid) 'vertical-rl)))
    (define columns
      (for/list : (Listof Json) ([first (in-range start end capacity)] [column (in-naturals)])
        (hasheq 'index column 'lines (list first (min end (+ first capacity))))))
    (hasheq 'number number 'side (if left? "left" "right") 'columns columns))
  (if (zero? n) '()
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

(: document-answer (-> measured-document JsonObject))
(define (document-answer document)
  (define grid (measured-document-grid document))
  (define geometry : Json
    (if grid
        (hasheq 'width (page-grid-width grid) 'height (page-grid-height grid)
                'line_extent (page-grid-measure grid))
        'null))
  (let loop : JsonObject ([remaining : (Listof measured-block) (measured-document-blocks document)]
                          [rows : (Listof JsonObject) '()] [notes : (Listof Json) '()])
    (cond
      [(null? remaining)
       (define ordered (reverse rows))
       (hasheq 'grid geometry 'diagnostics (reverse notes)
               'lines (if grid (page-rows grid ordered) ordered)
               'spreads (if grid (document-spreads grid (length rows)) '()))]
      [else
       (define block (car remaining))
       (define id (measured-block-id block))
       (define result (compose-paragraph (measured-block-text block)))
       (cond
         [(refusal? result)
          (define at (refusal-offset result))
          (hasheq 'refusal (hasheq 'block_id id 'code (refusal-code result) 'range (list at at)))]
         [else
          (loop (cdr remaining)
                (for/fold ([acc : (Listof JsonObject) rows]) ([row (in-list (car result))])
                  (cons (hasheq 'block_id id 'line (line->json row)) acc))
                (for/fold ([acc : (Listof Json) notes]) ([note (in-list (cdr result))])
                  (cons (hasheq 'block_id id 'diagnostic (diagnostic->json note)) acc)))])])))

(: paragraph-answer (-> request JsonObject))
(define (paragraph-answer one)
  (define result (compose-paragraph (parse-request (request-body one))))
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
