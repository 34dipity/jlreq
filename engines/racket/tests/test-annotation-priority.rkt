#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit racket/list racket/port racket/runtime-path
         "../json.rkt" (prefix-in protocol: "../protocol.rkt"))

(struct fixture ([name : String] [body : JsonObject] [width : Integer]
                 [inlines : (Listof Integer)] [transforms : (Listof String)]
                 [owners : (Listof Natural)]) #:transparent)

(: clusters (-> String Natural (Listof Json)))
(define (clusters source advance)
  (define-values (out finish)
    (for/fold ([out : (Listof Json) '()] [start : Natural 0]) ([character (in-string source)])
      (define end (+ start (bytes-length (string->bytes/utf-8 (string character)))))
      (values (cons (hasheq 'range (list start end) 'advance advance) out) end)))
  (reverse out))

(: reading (-> String JsonObject))
(define (reading source)
  (hasheq 'source source 'size (hasheq 'inline 500 'block 500) 'frame "full-em"
          'clusters (clusters source 500)))

(: ruby (-> Natural Natural String JsonObject))
(define (ruby start end text)
  (hasheq 'kind "ruby" 'range (list start end) 'ruby_kind "group" 'annotation (reading text)
          'runs (list (hasheq 'base (list start end)
                             'annotation (list 0 (bytes-length (string->bytes/utf-8 text)))))))

(: emphasis (-> Natural Natural JsonObject))
(define (emphasis start end)
  (hasheq 'kind "emphasis-dots" 'range (list start end) 'mark "•"))

(: body (->* (String (Listof Json)) (#:mode String #:block Positive-Integer
                                   #:frame String #:advance Natural
                                   #:clusters (Option (Listof Json))) JsonObject))
(define (body source constructs #:mode [mode "horizontal-tb"] #:block [block 1000]
              #:frame [frame "full-em"] #:advance [advance 1000] #:clusters [held #f])
  (hasheq 'source source 'size (hasheq 'inline 1000 'block block) 'frame frame
          'clusters (or held (clusters source advance)) 'line_extent 10000 'alignment "start"
          'writing_mode mode 'constructs constructs 'style "jlreq-2020"))

(define anchors : (Listof fixture)
  (list
   (fixture "The first declared Ruby keeps its class before overlapping emphasis."
            (body "日日" (list (ruby 3 6 "に") (emphasis 3 6)))
            2000 '(0 1000) '("identity" "identity") '(0 1))
   (fixture "Earlier emphasis keeps its class before overlapping Ruby."
            (body "日日" (list (emphasis 3 6) (ruby 3 6 "に")))
            2250 '(0 1250) '("identity" "identity") '(0 1))
   (fixture "A horizontal TCY declaration preserves ordinary advances and transforms."
            (body "12" (list (hasheq 'kind "tate-chu-yoko" 'range '(0 2)))
                  #:block 1500 #:frame "proportional" #:advance 500)
            1000 '(0 500) '("identity" "identity") '())))

(define overlaps : (Listof fixture)
  (list
   (fixture "Annotation ordinals retain non-annotation declarations before the first owner."
            (body "日日" (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 1)
                                (emphasis 3 6) (ruby 3 6 "に")))
            2250 '(0 1250) '("identity" "identity") '(1 2))
   (fixture "The earliest Ruby survives another Ruby after intervening emphasis."
            (body "日日日" (list (ruby 3 9 "に") (emphasis 3 6) (ruby 3 9 "ほ")))
            3000 '(0 1000 2000) '("identity" "identity" "identity") '(0 1 2))
   (fixture "Earlier outer Ruby keeps its class over nested emphasis."
            (body "日日日" (list (ruby 0 9 "に") (emphasis 3 6)))
            3000 '(0 1000 2000) '("identity" "identity" "identity") '(0 1))
   (fixture "Earlier nested emphasis keeps its class inside later outer Ruby."
            (body "日日日" (list (emphasis 3 6) (ruby 0 9 "に")))
            3500 '(0 1250 2500) '("identity" "identity" "identity") '(0 1))
   (fixture "Earlier script keeps its class before later Ruby."
            (body "日日" (list (hasheq 'kind "script" 'range '(3 6) 'annotation (reading "※"))
                                (ruby 3 6 "に")))
            2250 '(0 1250) '("identity" "identity") '(0 1))
   (fixture "Earlier Ruby keeps its class before later script."
            (body "日日" (list (ruby 3 6 "に")
                                (hasheq 'kind "script" 'range '(3 6) 'annotation (reading "※"))))
            2000 '(0 1000) '("identity" "identity") '(0 1))
   (fixture "Earlier reference mark keeps its class before later emphasis and Ruby."
            (body "日日" (list (hasheq 'kind "reference-mark" 'range '(3 6) 'annotation (reading "※"))
                                (emphasis 3 6) (ruby 3 6 "に")))
            2000 '(0 1000) '("identity" "identity") '(0 1 2))))

(define frames : (Listof fixture)
  (append*
   (for/list : (Listof (Listof fixture)) ([mode : String '("horizontal-tb" "vertical-rl")])
     (define transforms : (Listof String)
       (if (string=? mode "vertical-rl") '("identity" "rotate-clockwise") '("identity" "identity")))
     (define held : (Listof Json)
       (list (hasheq 'range '(0 3) 'advance 1000)
             (hasheq 'range '(3 4) 'advance 500 'frame "proportional" 'role "unit-symbol")))
     (list
      (fixture (string-append "Ruby priority retains effective base frame and ordinary role/" mode)
               (body "日a" (list (ruby 3 4 "に") (emphasis 3 4)) #:mode mode #:clusters held)
               1500 '(0 1000) transforms '(0 1))
      (fixture (string-append "Earlier emphasis retains effective base frame and ordinary role/" mode)
               (body "日a" (list (emphasis 3 4) (ruby 3 4 "に")) #:mode mode #:clusters held)
               1750 '(0 1250) transforms '(0 1))
      (fixture (string-append "No annotation leaves effective frame and ordinary role intact/" mode)
               (body "日a" '() #:mode mode #:clusters held)
               1750 '(0 1250) transforms '())))))

(define tcy-overlaps : (Listof fixture)
  (for/list : (Listof fixture)
    ([order : (Listof Symbol) (in-list '((tcy ruby emphasis) (tcy emphasis ruby)
                                        (ruby tcy emphasis) (ruby emphasis tcy)
                                        (emphasis tcy ruby) (emphasis ruby tcy)))])
    (define constructs : (Listof Json)
      (for/list : (Listof Json) ([kind (in-list order)])
        (case kind [(tcy) (hasheq 'kind "tate-chu-yoko" 'range '(3 4))]
          [(ruby) (ruby 3 4 "に")] [else (emphasis 3 4)])))
    (define owners : (Listof Natural)
      (for/list : (Listof Natural) ([kind (in-list order)] [index : Natural (in-naturals)]
                                   #:unless (eq? kind 'tcy)) index))
    (fixture (format "An actual vertical TCY group retains class priority in order ~a." order)
             (body "日1日" constructs #:mode "vertical-rl" #:block 1500
                   #:clusters (list (hasheq 'range '(0 3) 'advance 1000)
                                    (hasheq 'range '(3 4) 'advance 500 'frame "proportional")
                                    (hasheq 'range '(4 7) 'advance 1000)))
             3500 '(0 1000 2500) '("identity" "tate-chu-yoko" "identity") owners)))

(define cases : (Listof fixture) (append anchors overlaps frames tcy-overlaps))

(: object (-> Json JsonObject))
(define (object value)
  (unless (json-object? value) (error 'annotation-priority "expected a JSON object"))
  value)

(: array (-> Json (Listof Json)))
(define (array value)
  (unless (list? value) (error 'annotation-priority "expected a JSON array"))
  value)

(: check-fixture (-> fixture Json Void))
(define (check-fixture one envelope)
  (define frame (object envelope))
  (check-equal? (hash-ref frame 'protocol) protocol:protocol)
  (check-equal? (hash-ref frame 'spec) protocol:specification)
  (check-equal? (hash-ref frame 'id) (fixture-name one))
  (define response (object (hash-ref frame 'response)))
  (check-equal? (hash-ref response 'diagnostics) '() (fixture-name one))
  (define lines (array (hash-ref response 'lines)))
  (check-equal? (length lines) 1 (fixture-name one))
  (when (pair? lines)
    (define line (object (car lines)))
    (define placed (map object (array (hash-ref line 'clusters))))
    (define annotations (map object (array (hash-ref line 'attachments))))
    (check-equal? (hash-ref line 'inline_extent) (fixture-width one) (fixture-name one))
    (check-equal? (map (lambda ([held : JsonObject]) (hash-ref held 'inline)) placed)
                  (fixture-inlines one) (fixture-name one))
    (check-equal? (map (lambda ([held : JsonObject]) (hash-ref held 'transform)) placed)
                  (fixture-transforms one) (fixture-name one))
    (define owners
      (for/list : (Listof Natural) ([held (in-list annotations)])
        (define owner (hash-ref held 'construct))
        (unless (exact-nonnegative-integer? owner)
          (error 'annotation-priority "annotation construct is not a natural number"))
        owner))
    (check-equal? owners (fixture-owners one) (fixture-name one))))

(define-runtime-path executable "../bin/jlreq-engine-racket")

(: native-check (-> Void))
(define (native-check)
  (define-values (child stdout stdin stderr) (subprocess #f #f #f executable))
  (unless (and stdout stdin stderr) (error 'annotation-priority "missing process ports"))
  (define writer
    (thread
     (lambda ()
       (for ([one (in-list cases)])
         (write-json (hasheq 'protocol protocol:protocol 'spec protocol:specification
                            'id (fixture-name one) 'request (fixture-body one)) stdin)
         (newline stdin))
       (close-output-port stdin))))
  (dynamic-wind
   void
   (lambda ()
     (for ([one (in-list cases)])
       (unless (sync/timeout 10 stdout) (error 'annotation-priority "engine response timed out"))
       (define result (read-line stdout))
       (unless (string? result) (error 'annotation-priority "engine returned no response"))
       (check-fixture one (parse-json result)))
     (unless (sync/timeout 10 writer) (error 'annotation-priority "engine input timed out"))
     (unless (sync/timeout 10 child) (error 'annotation-priority "engine exit timed out"))
     (check-equal? (subprocess-status child) 0)
     (check-equal? (port->string stderr) "")
     (check-true (eof-object? (read-line stdout))))
   (lambda ()
     (when (eq? (subprocess-status child) 'running) (subprocess-kill child #t))
     (kill-thread writer)
     (unless (port-closed? stdin) (close-output-port stdin))
     (close-input-port stdout)
     (close-input-port stderr))))

(module+ test
  (for ([one (in-list cases)])
    (check-fixture one (protocol:answer (protocol:request (fixture-name one) (fixture-body one))))))

(module+ native (native-check))

(module+ main
  (for ([one (in-list cases)])
    (write-json (hasheq 'protocol protocol:protocol 'spec protocol:specification
                       'id (fixture-name one) 'request (fixture-body one)) (current-output-port))
    (newline)))
