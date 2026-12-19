#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit racket/list racket/port racket/runtime-path
         "../json.rkt" (prefix-in protocol: "../protocol.rkt"))

(struct fixture ([name : String] [body : JsonObject] [checks : (Listof (Pairof Symbol Json))])
  #:transparent)

(: clusters (->* (String Natural) (#:frame (Option String) #:role (Option String)) (Listof Json)))
(define (clusters source advance #:frame [frame #f] #:role [role #f])
  (define-values (out end)
    (for/fold ([out : (Listof Json) '()] [start : Natural 0]) ([letter (in-string source)])
      (define end (+ start (bytes-length (string->bytes/utf-8 (string letter)))))
      (define one : JsonObject (hasheq 'range (list start end) 'advance advance))
      (define framed (if frame (hash-set one 'frame frame) one))
      (values (cons (if role (hash-set framed 'role role) framed) out) end)))
  (reverse out))

(: shaped (->* (String Natural String) (#:clusters (Option (Listof Json))) JsonObject))
(define (shaped source em frame #:clusters [held #f])
  (hasheq 'source source 'size (hasheq 'inline em 'block em) 'frame frame
          'clusters (or held (clusters source em))))

(: body (->* (String (Listof Json) (Listof Json))
            (#:mode String #:style JsonObject #:frame String #:indent Natural) JsonObject))
(define (body source held constructs #:mode [mode "horizontal-tb"] #:style [style : JsonObject (hasheq)]
              #:frame [frame "full-em"] #:indent [indent 0])
  (hasheq 'source source 'size (hasheq 'inline 1000 'block 1000) 'frame frame
          'clusters held 'line_extent 10000 'alignment "start" 'writing_mode mode
          'first_line_indent indent 'constructs constructs
          'style (hash-set style 'profile "jlreq-2020")))

(: ruby (->* (String JsonObject) (#:kind String) JsonObject))
(define (ruby source annotation #:kind [kind "group"])
  (define end (bytes-length (string->bytes/utf-8 source)))
  (define text (hash-ref annotation 'source))
  (unless (string? text) (error 'ruby "annotation source differs"))
  (define reading-end (bytes-length (string->bytes/utf-8 text)))
  (hasheq 'kind "ruby" 'range (list 0 end) 'ruby_kind kind 'annotation annotation
          'runs (list (hasheq 'base (list 0 end) 'annotation (list 0 reading-end)))))

(: object (-> Json JsonObject))
(define (object value)
  (unless (json-object? value) (error 'fixture "expected a JSON object"))
  value)

(: array (-> Json (Listof Json)))
(define (array value)
  (unless (list? value) (error 'fixture "expected a JSON array"))
  value)

(: view (-> Json JsonObject))
(define (view envelope)
  (define response (object (hash-ref (object envelope) 'response)))
  (define lines (array (hash-ref response 'lines)))
  (unless (= (length lines) 1) (error 'fixture "expected exactly one line"))
  (define line (object (car lines)))
  (define base (map object (array (hash-ref line 'clusters))))
  (define reading (map object (array (hash-ref line 'attachments))))
  (: fields (-> (Listof JsonObject) Symbol (Listof Json)))
  (define (fields values key) (map (lambda ([value : JsonObject]) (hash-ref value key)) values))
  (hasheq 'base-inlines (fields base 'inline) 'annotation-inlines (fields reading 'inline)
          'base-blocks (fields base 'block) 'annotation-blocks (fields reading 'block)
          'transforms (fields reading 'transform) 'ranges (fields reading 'range)
          'constructs (fields reading 'construct) 'symbols (fields reading 'symbol)
          'depth (hash-ref line 'block_extent) 'extent (hash-ref line 'inline_extent)))

(: check-fixture (-> fixture Json Void))
(define (check-fixture one envelope)
  (define frame (object envelope))
  (check-equal? (hash-ref frame 'protocol) protocol:protocol)
  (check-equal? (hash-ref frame 'spec) protocol:specification)
  (check-equal? (hash-ref frame 'id) (fixture-name one))
  (define found (view envelope))
  (for ([check (in-list (fixture-checks one))])
    (check-equal? (hash-ref found (car check)) (cdr check)
                  (format "~a: ~a" (fixture-name one) (car check)))))

(: spacing-fixture (->* (String String String Natural (Listof Integer))
                       (#:base-frame String #:reading-frame String #:role (Option String)
                        #:style JsonObject #:base-advance Natural #:kind String
                        #:base-positions (Option (Listof Integer)) #:extent (Option Integer)) fixture))
(define (spacing-fixture name source text em positions
                         #:base-frame [base-frame "full-em"]
                         #:reading-frame [reading-frame "proportional"] #:role [role #f]
                         #:style [style : JsonObject (hasheq)] #:base-advance [advance 1000] #:kind [kind "group"]
                         #:base-positions [base-positions #f] #:extent [extent #f])
  (define annotation (shaped text em reading-frame #:clusters (clusters text em #:role role)))
  (define reading-checks : (Listof (Pairof Symbol Json)) (list (cons 'annotation-inlines positions)))
  (define base-checks : (Listof (Pairof Symbol Json))
    (if base-positions (list (cons 'base-inlines base-positions)) '()))
  (define extent-checks : (Listof (Pairof Symbol Json))
    (if extent (list (cons 'extent extent)) '()))
  (fixture name (body source (clusters source advance) (list (ruby source annotation #:kind kind))
                      #:frame base-frame #:style style)
           (append reading-checks base-checks extent-checks)))

(define spacing : (Listof fixture)
  (list
   (spacing-fixture "short Latin reading" "日日" "ab" 500 '(500 1000))
   (spacing-fixture "flush solid Latin reading" "日日" "ab" 500 '(500 1000)
                    #:style (hasheq 'ruby.group_distribution "flush"))
   (spacing-fixture "long reading over Latin" "ab" "あいうえ" 500 '(0 500 1000 1500)
                    #:base-frame "proportional" #:reading-frame "full-em" #:base-advance 500
                    #:base-positions '(500 1000) #:extent 2000)
   (spacing-fixture "flush long reading over Latin" "ab" "あいうえ" 500 '(0 500 1000 1500)
                    #:base-frame "proportional" #:reading-frame "full-em" #:base-advance 500
                    #:style (hasheq 'ruby.group_distribution "flush")
                    #:base-positions '(500 1000) #:extent 2000)
   (spacing-fixture "mixed reading" "日日日" "abあ" 500 '(375 875 2125))
   (spacing-fixture "UnitSymbol Latin reading" "日日" "cm" 500 '(500 1000) #:role "unit-symbol")
   (spacing-fixture "accented Latin reading" "日日日" "café" 500 '(500 1000 1500 2000))
   (spacing-fixture "apostrophe" "日日日" "a'b" 500 '(750 1250 1750))
   (spacing-fixture "hyphen" "日日日" "a‐b" 500 '(750 1250 1750))
   (spacing-fixture "word space" "日日日日日日" "ab cd" 600 '(500 1100 2700 4300 4900))
   (spacing-fixture "Japanese proportional hiragana" "日日" "あい" 500 '(250 1250))
   (spacing-fixture "Japanese proportional ideographs" "日日" "日月" 500 '(250 1250))
   (spacing-fixture "Japanese singleton flush" "日日" "あ" 500 '(0)
                    #:reading-frame "full-em" #:style (hasheq 'ruby.group_distribution "flush"))
   (spacing-fixture "captured non-ASCII word" "日日" "λβ" 500 '(500 1000))
   (spacing-fixture "half-em grouped numeral reading" "日日" "12" 500 '(500 1000)
                    #:reading-frame "half-em")
   (spacing-fixture "half-em unit reading" "日日" "12" 500 '(250 1250)
                    #:reading-frame "half-em" #:style (hasheq 'classification.ambiguous_context "highest-class"))
   (spacing-fixture "half-em grouped numeral base" "12" "あいうえ" 500 '(0 500 1000 1500)
                    #:base-frame "half-em" #:reading-frame "full-em" #:base-advance 500
                    #:base-positions '(500 1000) #:extent 2000)
   (spacing-fixture "half-em unit base" "12" "あいうえ" 500 '(0 500 1000 1500)
                    #:base-frame "half-em" #:reading-frame "full-em" #:base-advance 500
                    #:style (hasheq 'classification.ambiguous_context "highest-class")
                    #:base-positions '(250 1250) #:extent 2000)
   (spacing-fixture "proportional European numeral reading" "日日" "12" 500 '(500 1000))
   (spacing-fixture "ordinary classification style" "日日" "𐐀𐐁" 500 '(250 1250)
                    #:style (hasheq 'classification.unlisted_code_point "ideographic"))))

(: annotation-fixture (-> String String String (Option String) fixture))
(define (annotation-fixture kind mode frame override)
  (define source "日")
  (define held : JsonObject (hasheq 'range '(0 1) 'advance 500))
  (define annotation (shaped "a" 500 frame
                             #:clusters (list (if override (hash-set held 'frame override) held))))
  (define construct : JsonObject
    (if (string=? kind "ruby")
        (ruby source annotation #:kind "mono")
        (hasheq 'kind kind 'range '(0 3) 'annotation annotation)))
  (define effective (or override frame))
  (fixture (format "~a/~a/~a/~a" kind mode frame override)
           (body source (clusters source 1000) (list construct) #:mode mode)
           (list (cons 'annotation-inlines '(250))
                 (cons 'transforms (list (if (and (string=? mode "vertical-rl")
                                                 (or (string=? kind "script")
                                                     (string=? effective "proportional")))
                                            "rotate-clockwise" "identity")))
                 (cons 'ranges '((0 1))) (cons 'constructs '(0))
                 (cons 'annotation-blocks '(0))
                 (cons 'base-blocks (if (string=? mode "vertical-rl") '(-500) '(500)))
                 (cons 'depth 1500))))

(define orientations : (Listof fixture)
  (append
   (for*/list : (Listof fixture) ([kind : String '("ruby" "script" "reference-mark")]
                                  [mode : String '("horizontal-tb" "vertical-rl")]
                                  [frame : String '("full-em" "half-em" "proportional")])
     (annotation-fixture kind mode frame #f))
   (for*/list : (Listof fixture) ([kind : String '("ruby" "script" "reference-mark")]
                                  [frame : String '("full-em" "half-em" "proportional")])
     (annotation-fixture kind "vertical-rl" frame
                         (if (string=? frame "proportional") "full-em" "proportional")))))

(define emphasis : fixture
  (fixture "vertical emphasis stays upright"
           (body "a" (clusters "a" 1000) (list (hasheq 'kind "emphasis-dots" 'range '(0 1) 'mark "•"))
                 #:frame "proportional" #:mode "vertical-rl")
           (list (cons 'transforms '("identity")) (cons 'symbols '("•")))))

(define overhang : fixture
  (let* ([annotation (shaped "あいうえ" 500 "full-em")]
         [construct : JsonObject
                    (hasheq 'kind "ruby" 'range '(3 5) 'ruby_kind "group" 'annotation annotation
                            'runs (list (hasheq 'base '(3 5) 'annotation '(0 12))))])
    (fixture "solid Western base uses available overhang"
             (body "あabあ"
                   (list (hasheq 'range '(0 3) 'advance 1000)
                         (hasheq 'range '(3 4) 'advance 500 'frame "proportional")
                         (hasheq 'range '(4 5) 'advance 500 'frame "proportional")
                         (hasheq 'range '(5 8) 'advance 1000))
                   (list construct))
             (list (cons 'base-inlines '(0 1000 1500 2000))
                   (cons 'annotation-inlines '(500 1000 1500 2000))
                   (cons 'extent 3000)))))

(define phonetic : fixture
  (fixture "phonetic vertical proportional reading"
           (body "日" (clusters "日" 1000)
                 (list (ruby "日" (shaped "abc" 500 "proportional") #:kind "jukugo"))
                 #:mode "vertical-rl" #:style (hasheq 'ruby.jukugo_layout "phonetic"))
           (list (cons 'transforms '("rotate-clockwise" "rotate-clockwise" "rotate-clockwise"))
                 (cons 'ranges '((0 1) (1 2) (2 3))))))

(define tcy : fixture
  (fixture "script stays upright over tate-chu-yoko"
           (body "a" (clusters "a" 1000)
                 (list (hasheq 'kind "tate-chu-yoko" 'range '(0 1))
                       (hasheq 'kind "script" 'range '(0 1) 'annotation (shaped "a" 500 "proportional")))
                 #:mode "vertical-rl" #:frame "proportional")
           (list (cons 'transforms '("identity")) (cons 'constructs '(1)))))

(define collapsed-edges : (Listof fixture)
  (list
   (fixture "collapsed base trailing ordinary class"
            (body "あab"
                  (list (hasheq 'range '(0 3) 'advance 1000)
                        (hasheq 'range '(3 4) 'advance 500 'frame "proportional")
                        (hasheq 'range '(4 5) 'advance 500 'frame "proportional"))
                  (list (hasheq 'kind "tate-chu-yoko" 'range '(0 4))
                        (ruby "あab" (shaped "あいうえ" 500 "full-em"))) #:mode "vertical-rl")
            (list (cons 'base-inlines '(250 250 1250))
                  (cons 'annotation-inlines '(0 500 1000 1500)) (cons 'extent 2000)))
   (fixture "collapsed base leading ordinary class"
            (body "abあ"
                  (list (hasheq 'range '(0 1) 'advance 500 'frame "proportional")
                        (hasheq 'range '(1 2) 'advance 500 'frame "proportional")
                        (hasheq 'range '(2 5) 'advance 1000))
                  (list (hasheq 'kind "tate-chu-yoko" 'range '(1 5))
                        (ruby "abあ" (shaped "あいうえ" 500 "full-em"))) #:mode "vertical-rl")
            (list (cons 'base-inlines '(250 750 750))
                  (cons 'annotation-inlines '(0 500 1000 1500)) (cons 'extent 2000)))))

(define cases : (Listof fixture)
  (append spacing orientations collapsed-edges (list emphasis overhang phonetic tcy)))

(define-runtime-path executable "../bin/jlreq-engine-racket")

(: native-check (-> Void))
(define (native-check)
  (define-values (child stdout stdin stderr) (subprocess #f #f #f executable))
  (unless (and stdout stdin stderr) (error 'native-fixture "missing process ports"))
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
       (unless (sync/timeout 10 stdout) (error 'native-fixture "engine response timed out"))
       (define result (read-line stdout))
       (unless (string? result) (error 'native-fixture "engine returned no response"))
       (check-fixture one (parse-json result)))
     (unless (sync/timeout 10 writer) (error 'native-fixture "engine input timed out"))
     (unless (sync/timeout 10 child) (error 'native-fixture "engine exit timed out"))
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
