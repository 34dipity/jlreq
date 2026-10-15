#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit racket/list racket/port racket/runtime-path
         "../json.rkt" "../character-tabs.rkt" (prefix-in protocol: "../protocol.rkt"))

(struct fixture ([name : String] [body : JsonObject]
                 [inlines : (Listof Integer)] [advances : (Listof Integer)] [extent : Integer])
  #:transparent)

(: clusters (-> String (Listof Natural) (Listof Json)))
(define (clusters source widths)
  (define-values (out end)
    (for/fold ([out : (Listof Json) '()] [start : Natural 0])
              ([letter (in-string source)] [width (in-list widths)])
      (define end (+ start (bytes-length (string->bytes/utf-8 (string letter)))))
      (values (cons (hasheq 'range (list start end) 'advance width) out) end)))
  (reverse out))

(: stop (-> Natural String JsonObject))
(define (stop position marker)
  (hasheq 'position position 'alignment "character" 'character marker))

(: body (-> String (Listof Json) String (Listof Json) (Listof Json) JsonObject))
(define (body source held mode stops constructs)
  (hasheq 'source source 'size (hasheq 'inline 1000 'block 1000) 'frame "proportional"
          'clusters held 'line_extent 20000 'alignment "start" 'writing_mode mode
          'tab_stops stops 'constructs constructs 'style (hasheq 'profile "jlreq-2020")))

(: plain (-> String String (Listof Natural) String (Listof Integer) (Listof Integer) Integer String fixture))
(define (plain name source widths marker inlines advances extent mode)
  (fixture (string-append name "/" mode)
           (body source (clusters source widths) mode (list (stop 3000 marker)) '())
           inlines advances extent))

(: jidori (-> String String String String (Listof Natural) Natural
              (Listof Integer) (Listof Integer) Integer String fixture))
(define (jidori name source marker mode widths position inlines advances extent frame)
  (define request
    (hash-set (body source (clusters source widths) mode (list (stop position marker))
                    (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 6)))
              'frame frame))
  (fixture (string-append name "/" mode) request inlines advances extent))

(define cases : (Listof fixture)
  (append*
   (for/list : (Listof (Listof fixture)) ([mode : String '("horizontal-tb" "vertical-rl")])
     (list
      (plain "missing marker uses field end" "A\tBC" '(500 10 500 500) "."
             '(0 500 2000 2500) '(500 1500 500 500) 3000 mode)
      (plain "zero offset remains found" "A\tBC" '(500 10 500 500) "B"
             '(0 500 3000 3500) '(500 2500 500 500) 4000 mode)
      (plain "first repeated marker" "A\tCBC" '(500 10 500 500 500) "C"
             '(0 500 3000 3500 4000) '(500 2500 500 500 500) 4500 mode)
      (plain "non-ASCII scalar marker" "A\tBéC" '(500 10 500 500 500) "é"
             '(0 500 2500 3000 3500) '(500 2000 500 500 500) 4000 mode)
      (plain "empty field" "A\t" '(500 10) "."
             '(0 500) '(500 2500) 3000 mode)
      (fixture (string-append "next line tab closes the field/" mode)
               (body "A\tB\t." (clusters "A\tB\t." '(500 10 500 10 500)) mode
                     (list (stop 3000 ".") (hasheq 'position 5000 'alignment "start")) '())
               '(0 500 2500 3000 5000) '(500 2000 500 2000 500) 5500)
      (fixture (string-append "a scalar inside a cluster anchors its start/" mode)
               (body "A\tBéC"
                     (list (hasheq 'range '(0 1) 'advance 500)
                           (hasheq 'range '(1 2) 'advance 10)
                           (hasheq 'range '(2 5) 'advance 1000)
                           (hasheq 'range '(5 6) 'advance 500))
                     mode (list (stop 3000 "é")) '())
               '(0 500 3000 4000) '(500 2500 1000 500) 4500)
      (jidori "missing internal jidori marker" "a\tb" "." mode '(1000 10 1000) 3000
              '(0 1000 2000) '(1000 1000 4000) 6000 "full-em")
      (jidori "found internal jidori marker" "a\tb" "b" mode '(1000 10 1000) 3000
              '(0 1000 3000) '(1000 2000 3000) 6000 "full-em")
      (jidori "missing outside jidori marker" "a\tbc" "." mode '(1000 10 500 500) 5000
              '(0 1000 1000 6000) '(1000 0 5000 500) 6500 "full-em")
      (jidori "first jidori marker is inside" "a\tbc" "b" mode '(1000 10 500 500) 5000
              '(0 1000 5000 6000) '(1000 4000 1000 500) 6500 "full-em")
      (jidori "first jidori marker is outside" "a\tbc" "c" mode '(1000 10 500 500) 5000
              '(0 1000 1000 6000) '(1000 0 5000 500) 6500 "full-em")
      (jidori "first repeated jidori marker stays inside" "a\tbb" "b" mode '(1000 10 500 500) 5000
              '(0 1000 5000 6000) '(1000 4000 1000 500) 6500 "full-em")))))

(: object (-> Json JsonObject))
(define (object value)
  (unless (json-object? value) (error 'character-tabs "expected a JSON object"))
  value)

(: array (-> Json (Listof Json)))
(define (array value)
  (unless (list? value) (error 'character-tabs "expected a JSON array"))
  value)

(: check-fixture (-> fixture Json Void))
(define (check-fixture one envelope)
  (define frame (object envelope))
  (check-equal? (hash-ref frame 'protocol) protocol:protocol)
  (check-equal? (hash-ref frame 'spec) protocol:specification)
  (check-equal? (hash-ref frame 'id) (fixture-name one))
  (define lines (array (hash-ref (object (hash-ref frame 'response)) 'lines)))
  (check-equal? (length lines) 1 (fixture-name one))
  (define line (object (car lines)))
  (define placed (map object (array (hash-ref line 'clusters))))
  (check-equal? (map (lambda ([one : JsonObject]) (hash-ref one 'inline)) placed)
                (fixture-inlines one) (fixture-name one))
  (check-equal? (map (lambda ([one : JsonObject]) (hash-ref one 'advance)) placed)
                (fixture-advances one) (fixture-name one))
  (check-equal? (hash-ref line 'inline_extent) (fixture-extent one) (fixture-name one)))

(define-runtime-path executable "../bin/jlreq-engine-racket")

(: native-check (-> Void))
(define (native-check)
  (define-values (child stdout stdin stderr) (subprocess #f #f #f executable))
  (unless (and stdout stdin stderr) (error 'character-tabs "missing process ports"))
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
       (unless (sync/timeout 10 stdout) (error 'character-tabs "engine response timed out"))
       (define result (read-line stdout))
       (unless (string? result) (error 'character-tabs "engine returned no response"))
       (check-fixture one (parse-json result)))
     (unless (sync/timeout 10 writer) (error 'character-tabs "engine input timed out"))
     (unless (sync/timeout 10 child) (error 'character-tabs "engine exit timed out"))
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
  (check-equal? (character-tab-offset #f 1000) 1000)
  (check-equal? (character-tab-offset 0 1000) 0)
  (check-equal? (character-tab-offset -5 (expt 2 100)) -5)
  (check-equal? (character-tab-offset #f (expt 2 100)) (expt 2 100))
  (check-equal? (character-tab-exposure #f 3) 'whole)
  (check-equal? (character-tab-exposure 0 3) 'unaffected)
  (check-equal? (character-tab-exposure 2 3) 'unaffected)
  (check-equal? (character-tab-exposure 3 3) 'whole)
  (check-equal? (character-tab-exposure 4 3) 'whole)
  (check-equal? (character-tab-exposure #f 0) 'whole)
  (for ([one (in-list cases)])
    (check-fixture one (protocol:answer (protocol:request (fixture-name one) (fixture-body one))))))

(module+ native (native-check))
