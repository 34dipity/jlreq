#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require typed/rackunit racket/port "../json.rkt" "../protocol.rkt")

(define empty-request : JsonObject
  (hasheq 'source ""
          'size (hasheq 'inline 1000 'block 1000)
          'frame "full-em"
          'clusters '()
          'line_extent 1000))
(define empty-object : JsonObject (hasheq))

(define (envelope #:protocol [wire : String protocol]
                  #:spec [revision : String specification]
                  #:id [id : String "case/one"]
                  #:request [body : JsonObject empty-request]) : JsonObject
  (hasheq 'protocol wire 'spec revision 'id id 'request body))

(: line-of (-> Json String))
(define (line-of value)
  (with-output-to-string (lambda () (write-json value (current-output-port)))))

(: json-ref (-> JsonObject Symbol Json))
(define (json-ref object name)
  (hash-ref object name (lambda () (error 'json-ref "missing ~a" name))))

(: want-object (-> Json JsonObject))
(define (want-object value)
  (if (json-object? value) value (error 'want-object "not an object")))

(: want-array (-> Json (Listof Json)))
(define (want-array value)
  (if (list? value) value (error 'want-array "not an array")))

(: want-integer (-> Json Integer))
(define (want-integer value)
  (if (integer? value) value (error 'want-integer "not an integer")))

(: want-string (-> Json String))
(define (want-string value)
  (if (string? value) value (error 'want-string "not a string")))

(module+ test

  (check-equal? protocol "jlreq.conformance.paragraph/1")
  (check-equal? specification "jlreq-2020-08-11+unicode-17.0.0")


  (define one (assert (line->request (line-of (envelope))) request?))
  (check-equal? (request-id one) "case/one")
  (check-equal? (request-body one) empty-request)

  (check-false (line->request ""))
  (check-false (line->request "   "))

  (check-exn exn:fail? (lambda () (line->request (line-of (envelope #:protocol "jlreq.conformance.paragraph/999")))))
  (check-exn exn:fail? (lambda () (line->request (line-of (envelope #:spec "jlreq-2020-08-11")))))
  (check-exn exn:fail? (lambda () (line->request (line-of (hasheq 'spec specification 'id "x" 'request empty-object)))))
  (check-exn exn:fail? (lambda () (line->request (line-of (hasheq 'protocol protocol 'id "x" 'request empty-object)))))

  (check-exn exn:fail? (lambda () (line->request (line-of (envelope #:id "")))))
  (check-exn exn:fail? (lambda () (line->request (line-of (hasheq 'protocol protocol 'spec specification 'id 7 'request empty-object)))))
  (check-exn exn:fail? (lambda () (line->request (line-of (hasheq 'protocol protocol 'spec specification 'id "x" 'request '())))))
  (check-exn exn:fail? (lambda () (line->request (line-of (hasheq 'protocol protocol 'spec specification 'id "x")))))

  (check-exn exn:fail? (lambda () (line->request (line-of (hash-set (envelope) 'extra 1)))))
  (check-exn exn:fail? (lambda () (line->request (line-of (hash-set (envelope) 'expected empty-object)))))
  (check-exn exn:fail? (lambda () (line->request (line-of (hash-set (envelope) 'rules '("3.1.10"))))))

  (check-exn exn:fail? (lambda () (line->request "nope")))
  (check-exn exn:fail? (lambda () (line->request "[1,2]")))
  (check-exn exn:fail? (lambda () (line->request "{\"a\":1} {\"b\":2}")))


  (check-equal? (empty-layout) (hasheq 'lines '() 'diagnostics '()))
  (check-true (json-object? (answer one)))

  (define written (answer one))
  (check-equal? (hash-ref written 'protocol) protocol)
  (check-equal? (hash-ref written 'spec) specification)
  (check-equal? (hash-ref written 'id) "case/one" "the id is echoed verbatim")
  (check-equal? (hash-ref written 'response) (empty-layout))
  (check-equal? (sort (map symbol->string (hash-keys written)) string<?)
                '("id" "protocol" "response" "spec")
                "the response envelope carries these four fields and no others")

  (define emitted (with-output-to-string (lambda () (write-response (answer one) (current-output-port)))))
  (check-true (regexp-match? #rx"\n$" emitted))
  (check-false (regexp-match? #rx"\r" emitted))
  (check-equal? (length (regexp-match* #rx"\n" emitted)) 1)

  (check-equal? (parse-json emitted) (answer one))

  (check-equal? (parse-json (with-output-to-string
                              (lambda () (write-json (hasheq 'advance 1000) (current-output-port)))))
                (hasheq 'advance 1000))
  (check-true (integer? (json-ref (want-object (parse-json "{\"advance\":1000}")) 'advance)))
  (check-equal? (line-of (hasheq 'z 0 'a 1)) "{\"a\":1,\"z\":0}")
  (check-equal? (parse-json "\"\\u0041\\u00Af\\uD83d\\udE00\\uffff\"") "A\u00af\U0001f600\uffff")
  (for ([token (in-list '("+041" "-000" "#x41" "#b11" "2/01" "1+0i" "#e41" "1@00" "００４１"))])
    (check-exn #rx"line 7: invalid JSON"
               (lambda () (parse-json (string-append "\"\\u" token "\"") 7))))

  (check-equal? (parse-json "\"\\uD834\\uDD1E\"") "𝄞")
  (check-exn exn:fail? (lambda () (parse-json "{\"a\":1,\"a\":2}")))
  (check-exn exn:fail? (lambda () (parse-json "1.0")))
  (check-exn exn:fail? (lambda () (parse-json "[1,]")))
  (check-exn exn:fail? (lambda () (parse-json "{\"a\":1,}"))))

(define-type ReportedCluster (List Integer Integer Integer))
(define-type ReportedLine (List Integer Integer (Listof ReportedCluster)))

(: reported-lines (-> JsonObject (Listof ReportedLine)))
(define (reported-lines body)
  (define response (want-object (json-ref (answer (request "case/edge" body)) 'response)))
  (for/list : (Listof ReportedLine) ([value : Json (in-list (want-array (json-ref response 'lines)))])
    (define one (want-object value))
    (list (want-integer (json-ref one 'inline_extent))
          (want-integer (json-ref one 'block_origin))
          (for/list : (Listof ReportedCluster)
            ([cluster : Json (in-list (want-array (json-ref one 'clusters)))])
            (define each (want-object cluster))
            (list (want-integer (json-ref each 'inline))
                  (want-integer (json-ref each 'block))
                  (want-integer (json-ref each 'advance)))))))

(: reported-codes (-> JsonObject (Listof String)))
(define (reported-codes body)
  (define response (want-object (json-ref (answer (request "case/edge" body)) 'response)))
  (for/list : (Listof String)
    ([value : Json (in-list (want-array (json-ref response 'diagnostics)))])
    (want-string (json-ref (want-object value) 'code))))

(define (ideographs [advances : (Listof Integer)] [measure : Integer]
                    #:block [block : Integer 1000]
                    #:writing-mode [writing-mode : String "horizontal-tb"]
                    #:breaks? [breaks? : Boolean #f]) : JsonObject
  (define count (length advances))
  (hasheq 'source (make-string count #\日)
          'size (hasheq 'inline 1000 'block block)
          'frame "full-em"
          'clusters
          (for/list : (Listof Json)
            ([one : Integer (in-list advances)] [at : Natural (in-naturals)])
            (hasheq 'range (list (* 3 at) (* 3 (add1 at))) 'advance one))
          'line_extent measure
          'breaks
          (if breaks?
              (for/list : (Listof Json) ([at : Natural (in-range 1 count)])
                (hasheq 'offset (* 3 at) 'kind "allowed"))
              '())
          'alignment "start"
          'writing_mode writing-mode))

(module+ test
  (check-equal? (reported-lines (ideographs '(2147482647 1000 1000 1000) 2147483647))
                '((2147483647 0 ((0 0 2147482647) (2147482647 0 1000) (2147483647 0 1000) (2147483647 0 1000))))
                "each position is its exact value clamped, the last one's exact 2,147,484,647 included, and so is the extent")
  (check-equal? (reported-codes (ideographs '(2147482647 1000 1000 1000) 2147483647)) '("layout.overfull")
                "and the line is overfull by its exact width, not by the extent it reports")
  (check-equal? (reported-lines (ideographs '(2147483000 648) 2147483647))
                '((2147483647 0 ((0 0 2147483000) (2147483000 0 648))))
                "a line one unit wider than the largest measure reports that measure as its extent")
  (check-equal? (reported-codes (ideographs '(2147483000 648) 2147483647)) '("layout.overfull")
                "and is overfull")
  (check-equal? (reported-codes (ideographs '(2147483000 647) 2147483647)) '()
                "a line exactly as wide as the largest measure is not")
  (check-equal? (map (lambda ([one : ReportedLine]) (cadr one))
                     (reported-lines (ideographs '(1000 1000 1000) 1000 #:block 2000000000 #:breaks? #t)))
                '(0 2000000000 2147483647)
                "a block origin is the exact sum of the block extents before it, clamped")
  (check-equal? (map (lambda ([one : ReportedLine]) (cadr one))
                     (reported-lines (ideographs '(1000 1000 1000) 1000 #:block 2000000000
                                                 #:writing-mode "vertical-rl" #:breaks? #t)))
                '(0 -2000000000 -2147483648)
                "and in vertical writing the same sum negated, clamped at the other end of the range"))
