#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit racket/list "../json.rkt" "../protocol.rkt")

(define-type ByteRange (List Natural Natural))
(define-type RubyTestRun (List ByteRange ByteRange))
(define-type Outcome (U 'invalid 'composed (List Json Json)))

(: json-ref (-> JsonObject Symbol Json))
(define (json-ref object name)
  (hash-ref object name (lambda () (error 'json-ref "missing ~a" name))))

(: want-object (-> Json JsonObject))
(define (want-object value)
  (if (json-object? value) value (error 'want-object "not an object")))

(: want-array (-> Json (Listof Json)))
(define (want-array value)
  (if (list? value) value (error 'want-array "not an array")))

(: cluster* (->* (Natural Natural Integer) (#:frame (Option String)) JsonObject))
(define (cluster* start end advance #:frame [frame #f])
  (define base : JsonObject (hasheq 'range (list start end) 'advance advance))
  (if frame (hash-set base 'frame frame) base))

(: clusters-of (->* (String) (#:frame (Option String)) (Listof Json)))
(define (clusters-of source #:frame [frame #f])
  (let walk ([rest : (Listof Char) (string->list source)]
             [at : Natural 0]
             [out : (Listof Json) '()])
    (cond
      [(null? rest) (reverse out)]
      [else
       (define width (bytes-length (string->bytes/utf-8 (string (car rest)))))
       (walk (cdr rest) (+ at width) (cons (cluster* at (+ at width) 1000 #:frame frame) out))])))

(: break* (-> Natural String JsonObject))
(define (break* offset kind)
  (hasheq 'offset offset 'kind kind))

(define (body [source : String]
              #:clusters [clusters : (Listof Json) (clusters-of source)]
              #:breaks [breaks : (Listof Json) '()]
              #:constructs [constructs : (Listof Json) '()]
              #:writing-mode [writing-mode : String "horizontal-tb"]
              #:style [style : Json "jlreq-2020"]
              #:extent [extent : Integer 20000]
              #:tab-stops [tab-stops : (Listof Json) '()]) : JsonObject
  (define base : JsonObject
    (hasheq 'source source
            'size (hasheq 'inline 1000 'block 1000)
            'frame "full-em"
            'clusters clusters
            'line_extent extent
            'breaks breaks
            'constructs constructs
            'alignment "start"
            'writing_mode writing-mode
            'style style))
  (if (null? tab-stops) base (hash-set base 'tab_stops tab-stops)))

(: outcome (-> JsonObject Outcome))
(define (outcome one)
  (with-handlers ([exn:fail? (lambda ([raised : exn:fail]) 'invalid)])
    (define response (want-object (json-ref (answer (request "refusal/case" one)) 'response)))
    (cond
      [(hash-has-key? response 'refusal)
       (define found (want-object (json-ref response 'refusal)))
       (list (json-ref found 'code) (json-ref found 'range))]
      [else 'composed])))

(: line-ranges (-> JsonObject (Listof Json)))
(define (line-ranges one)
  (define response (want-object (json-ref (answer (request "refusal/lines" one)) 'response)))
  (for/list : (Listof Json) ([line : Json (in-list (want-array (json-ref response 'lines)))])
    (json-ref (want-object line) 'range)))

(: refused-at (-> Natural (List Json Json)))
(define (refused-at offset)
  (list "input.break-inside-construct" (list offset offset)))

(: shaped (-> String JsonObject))
(define (shaped text)
  (hasheq 'source text
          'size (hasheq 'inline 500 'block 500)
          'frame "full-em"
          'clusters (clusters-of text)))

(: annotated (-> String Natural Natural JsonObject))
(define (annotated kind start end)
  (hasheq 'kind kind 'range (list start end) 'annotation (shaped "注")))

(: ruby* (-> String Natural Natural (Listof RubyTestRun) String JsonObject))
(define (ruby* ruby-kind start end runs reading)
  (hasheq 'kind "ruby"
          'range (list start end)
          'ruby_kind ruby-kind
          'annotation (shaped reading)
          'runs (for/list : (Listof Json) ([run : RubyTestRun (in-list runs)])
                  (hasheq 'base (first run) 'annotation (second run)))))

(: plain (-> String Natural Natural JsonObject))
(define (plain kind start end)
  (hasheq 'kind kind 'range (list start end)))

(define kinds : (Listof String) '("allowed" "mandatory" "discretionary"))
(define modes : (Listof String) '("horizontal-tb" "vertical-rl"))

(define kinsoku-styles : (Listof JsonObject)
  (append
   (for*/list : (Listof JsonObject) ([level : String (in-list '("very-loose" "loose" "strict"))]
                                     [mechanism : String (in-list '("reclassify" "matrix"))])
     (hasheq 'profile "jlreq-2020" 'kinsoku.level level 'kinsoku.relaxation_mechanism mechanism))
   (list (hasheq 'profile "jlreq-2020"
                 'kinsoku.level "very-strict"
                 'kinsoku.relaxation_mechanism "matrix"
                 'kinsoku.grouped_numeral_before_western "unbreakable"))))

(module+ test
  (for* ([kind : String (in-list kinds)] [mode : String (in-list modes)])
    (define (at [source : String] [offset : Natural] [constructs : (Listof Json)]
                #:clusters [clusters : (Listof Json) (clusters-of source)]) : Outcome
      (outcome (body source
                     #:clusters clusters
                     #:breaks (list (break* offset kind))
                     #:constructs constructs
                     #:writing-mode mode)))
    (define digits : (Listof Json)
      (list (cluster* 0 3 1000)
            (cluster* 3 4 500 #:frame "half-em")
            (cluster* 4 5 500 #:frame "half-em")
            (cluster* 5 8 1000)))
    (define (case-name [what : String]) : String (format "~a, a ~a break, ~a" what kind mode))
    (check-equal? (at "日12日" 4 (list (plain "tate-chu-yoko" 3 5)) #:clusters digits) (refused-at 4)
                  (case-name "a tate-chu-yoko run refuses a break inside it"))
    (check-equal? (at "日12日" 3 (list (plain "tate-chu-yoko" 3 5)) #:clusters digits) 'composed
                  (case-name "a break at a tate-chu-yoko run's start is beside it"))
    (check-equal? (at "日12日" 5 (list (plain "tate-chu-yoko" 3 5)) #:clusters digits) 'composed
                  (case-name "a break at a tate-chu-yoko run's end is beside it"))
    (for ([construct : JsonObject (in-list (list (annotated "script" 0 6)
                                                 (annotated "reference-mark" 0 6)
                                                 (hasheq 'kind "jidori" 'range '(0 6) 'cells 4)
                                                 (ruby* "group" 0 6 '(((0 6) (0 6))) "にほ")))])
      (check-equal? (at "日本語" 3 (list construct)) (refused-at 3)
                    (case-name (format "a ~a refuses a break inside it" (json-ref construct 'kind))))
      (check-equal? (at "日本語" 6 (list construct)) 'composed
                    (case-name (format "a break at a ~a's end is beside it" (json-ref construct 'kind)))))
    (check-equal? (at "日本語" 3 (list (ruby* "mono" 0 6 '(((0 3) (0 3)) ((3 6) (3 6))) "にほ"))) 'composed
                  (case-name "a mono ruby answers a break between two of its runs"))
    (define jukugo (ruby* "jukugo" 0 9 '(((0 6) (0 6)) ((6 9) (6 9))) "にほご"))
    (check-equal? (at "日本語" 3 (list jukugo)) (refused-at 3)
                  (case-name "a jukugo ruby refuses a break inside a run of two clusters"))
    (check-equal? (at "日本語" 6 (list jukugo)) 'composed
                  (case-name "a jukugo ruby answers a break between two of its runs"))
    (for ([construct : JsonObject (in-list (list (hasheq 'kind "emphasis-dots" 'range '(0 9) 'mark "•")
                                                 (plain "warichu" 0 9)
                                                 (hasheq 'kind "furiwake" 'range '(0 9) 'columns 2 'line_gap 0)))])
      (check-equal? (at "日本語" 3 (list construct)) 'composed
                    (case-name (format "a ~a answers a break inside it" (json-ref construct 'kind)))))
    (define (formula-at [offset : Natural]) : Outcome
      (at "x=abc" offset (list (plain "formula" 0 5)) #:clusters (clusters-of "x=abc" #:frame "proportional")))
    (check-equal? (formula-at 1) 'composed (case-name "a formula answers a break before a math symbol"))
    (check-equal? (formula-at 2) 'composed (case-name "a formula answers a break after a math symbol"))
    (check-equal? (formula-at 3) (refused-at 3) (case-name "a formula refuses a break beside no math token"))
    (check-equal? (formula-at 4) (refused-at 4) (case-name "a formula refuses a break beside no math token")))

  (define (one-break [source : String] [offset : Natural] [constructs : (Listof Json)]
                     #:clusters [clusters : (Listof Json) (clusters-of source)]
                     #:kind [kind : String "mandatory"]) : Outcome
    (outcome (body source #:clusters clusters #:breaks (list (break* offset kind)) #:constructs constructs)))
  (check-equal? (one-break "日本" 3 (list (hasheq 'kind "jidori" 'range '(0 6) 'cells 4)
                                        (ruby* "mono" 0 3 '(((0 3) (0 3))) "に")
                                        (ruby* "mono" 3 6 '(((3 6) (0 6))) "ほん")))
                (refused-at 3)
                "a mono ruby over each character of a jidori answers for itself alone, and the jidori still refuses")
  (check-equal? (one-break "日12日" 4
                           (list (plain "tate-chu-yoko" 3 5) (ruby* "mono" 3 4 '(((3 4) (0 3))) "じ"))
                           #:clusters (list (cluster* 0 3 1000)
                                            (cluster* 3 4 500 #:frame "half-em")
                                            (cluster* 4 5 500 #:frame "half-em")
                                            (cluster* 5 8 1000)))
                (refused-at 4)
                "a mono ruby over the first digit of a tate-chu-yoko run does not let the run divide after it")
  (define proportional-formula : (-> String (Listof Json))
    (lambda ([source : String]) (clusters-of source #:frame "proportional")))
  (check-equal? (one-break "xyz" 1
                           (list (plain "formula" 0 3) (ruby* "jukugo" 0 2 '(((0 1) (0 3)) ((1 2) (3 6))) "えわ"))
                           #:clusters (proportional-formula "xyz"))
                (refused-at 1)
                "a jukugo ruby's run boundary inside a formula is refused where no math token stands beside it")
  (check-equal? (one-break "x+z" 1
                           (list (plain "formula" 0 3) (ruby* "jukugo" 0 2 '(((0 1) (0 3)) ((1 2) (3 6))) "えわ"))
                           #:clusters (proportional-formula "x+z"))
                'composed
                "and answered where one does")
  (check-equal? (one-break "a1+2b" 2 (list (plain "formula" 0 5) (plain "tate-chu-yoko" 1 4))
                           #:clusters (proportional-formula "a1+2b"))
                (refused-at 2)
                "a math token inside a tate-chu-yoko run inside a formula answers the formula and not the run")

  (define (formula-break [clusters : (Listof Json)] [source : String] [offset : Natural]) : Outcome
    (one-break source offset (list (plain "formula" 0 (bytes-length (string->bytes/utf-8 source))))
               #:clusters clusters #:kind "allowed"))
  (check-equal? (formula-break (list (cluster* 0 1 500 #:frame "proportional")
                                     (cluster* 1 4 500 #:frame "proportional")
                                     (cluster* 4 5 500 #:frame "proportional"))
                               "a≠b" 1)
                (refused-at 1)
                "= followed by U+0338 as one cluster is two scalar values and no math token")
  (check-equal? (formula-break (list (cluster* 0 1 500 #:frame "proportional")
                                     (cluster* 1 3 500 #:frame "proportional")
                                     (cluster* 3 4 500 #:frame "proportional"))
                               "ab+c" 3)
                (refused-at 3)
                "a proportional b+ shaped as one cluster is no math token")
  (check-equal? (formula-break (proportional-formula "a≠b") "a≠b" 1) 'composed
                "U+2260 is listed in cl-17")
  (check-equal? (formula-break (proportional-formula "a＝b") "a＝b" 1) 'composed
                "U+FF1D is a math symbol by the U+003D it folds onto")
  (check-equal? (formula-break (clusters-of "a+b") "a+b" 1) 'composed
                "a full-em plus sign is a math operator whatever frame the caller gave it")
  (check-equal? (formula-break (proportional-formula "a+b") "a+b" 1) 'composed
                "and so is a proportional one, which Appendix A also lists in cl-27")

  (check-equal? (outcome (body "x=abc"
                               #:clusters (proportional-formula "x=abc")
                               #:breaks (list (break* 4 "allowed") (break* 2 "allowed") (break* 3 "allowed"))
                               #:constructs (list (plain "formula" 0 5))))
                (refused-at 3)
                "the refusal names the least refused offset, not the first the request states")
  (check-equal? (outcome (body "日本語日12日"
                               #:clusters (append (clusters-of "日本語日")
                                                  (list (cluster* 12 13 500 #:frame "half-em")
                                                        (cluster* 13 14 500 #:frame "half-em")
                                                        (cluster* 14 17 1000)))
                               #:breaks (list (break* 13 "allowed") (break* 3 "mandatory"))
                               #:constructs (list (plain "tate-chu-yoko" 12 14)
                                                  (hasheq 'kind "jidori" 'range '(0 9) 'cells 4))))
                (refused-at 3)
                "the least refused offset across two constructs")

  (define refused-inside-a-run
    (hash-set (body "日12日"
                    #:clusters (list (cluster* 0 3 1000)
                                     (cluster* 3 4 500 #:frame "half-em")
                                     (cluster* 4 5 500 #:frame "half-em")
                                     (cluster* 5 8 1000))
                    #:breaks (list (break* 4 "mandatory"))
                    #:constructs (list (plain "tate-chu-yoko" 3 5)))
              'writing_mode "vertical-rl"))
  (check-equal? (outcome refused-inside-a-run) (refused-at 4) "the request is otherwise a paragraph")
  (define (with-breaks [one : JsonObject] [breaks : (Listof Json)]) : JsonObject
    (hash-set one 'breaks breaks))
  (define (with-constructs [one : JsonObject] [constructs : (Listof Json)]) : JsonObject
    (hash-set one 'constructs constructs))
  (define (with-clusters [one : JsonObject] [clusters : (Listof Json)]) : JsonObject
    (hash-set one 'clusters clusters))
  (define joined-annotation : JsonObject
    (hasheq 'source "ab"
            'size (hasheq 'inline 500 'block 500)
            'frame "proportional"
            'clusters (list (cluster* 0 2 500))))
  (check-equal?
   (outcome
    (with-breaks refused-inside-a-run
      (list (break* 0 "allowed")
            (break* 0 "mandatory")
            (break* 0 "discretionary")
            (break* 4 "mandatory"))))
   (refused-at 4)
   "paragraph-head breaks are ignored before uniqueness")
  (for ([defect (in-list
                 (list
                  (cons "a break that splits a cluster"
                        (with-breaks refused-inside-a-run (list (break* 4 "mandatory") (break* 1 "allowed"))))
                  (cons "two breaks at one offset"
                        (with-breaks refused-inside-a-run (list (break* 4 "mandatory") (break* 3 "allowed") (break* 3 "mandatory"))))
                  (cons "two breaks at the refused offset"
                        (with-breaks refused-inside-a-run (list (break* 4 "mandatory") (break* 4 "allowed"))))
                  (cons "an empty cluster"
                        (with-clusters refused-inside-a-run
                          (list (cluster* 0 3 1000)
                                (cluster* 3 3 0)
                                (cluster* 3 4 500 #:frame "half-em")
                                (cluster* 4 5 500 #:frame "half-em")
                                (cluster* 5 8 1000))))
                  (cons "a full-em cluster over two Appendix A keys"
                        (body "ab12"
                              #:clusters (list (cluster* 0 2 1000)
                                               (cluster* 2 3 500 #:frame "half-em")
                                               (cluster* 3 4 500 #:frame "half-em"))
                              #:breaks (list (break* 3 "mandatory"))
                              #:constructs (list (plain "tate-chu-yoko" 2 4))))
                  (cons "a break between the scalars of one Appendix A pair"
                        (body "か゚12"
                              #:clusters (list (cluster* 0 3 1000)
                                               (cluster* 3 6 1000)
                                               (cluster* 6 7 500 #:frame "half-em")
                                               (cluster* 7 8 500 #:frame "half-em"))
                              #:breaks (list (break* 3 "allowed") (break* 7 "mandatory"))
                              #:constructs (list (plain "tate-chu-yoko" 6 8))))
                  (cons "a construct endpoint inside a cluster"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5) (plain "formula" 0 1))))
                  (cons "an empty construct"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5) (plain "formula" 0 0))))
                  (cons "constructs that cross"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5) (hasheq 'kind "emphasis-dots" 'range '(0 4) 'mark "•"))))
                  (cons "a furiwake whose splits do not match its columns"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5) (hasheq 'kind "furiwake" 'range '(0 8) 'columns 3 'line_gap 0))))
                  (cons "a tab sign with no stop"
                        (body "日12\t"
                              #:clusters (list (cluster* 0 3 1000)
                                               (cluster* 3 4 500 #:frame "half-em")
                                               (cluster* 4 5 500 #:frame "half-em")
                                               (cluster* 5 6 1000))
                              #:breaks (list (break* 4 "mandatory"))
                              #:constructs (list (plain "tate-chu-yoko" 3 5))))
                  (cons "a tab stop at the measure"
                        (hash-set refused-inside-a-run 'tab_stops (list (hasheq 'position 20000 'alignment "start"))))
                  (cons "two tab stops at one position"
                        (hash-set refused-inside-a-run
                                  'tab_stops
                                  (list (hasheq 'position 1000 'alignment "start")
                                        (hasheq 'position 1000 'alignment "end"))))
                  (cons "a style whose answers contradict each other"
                        (hash-set refused-inside-a-run 'style (hasheq 'profile "jlreq-2020" 'kinsoku.level "very-strict")))
                  (cons "a ruby annotation that states no size"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5)
                                (hasheq 'kind "ruby" 'range '(0 3) 'ruby_kind "mono"
                                        'annotation (hash-remove (shaped "に") 'size)
                                        'runs (list (hasheq 'base '(0 3) 'annotation '(0 3)))))))
                  (cons "a ruby kind outside the closed vocabulary"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5)
                                (ruby* "plain" 0 3 '(((0 3) (0 3))) "に"))))
                  (cons "a ruby without runs"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5)
                                (ruby* "mono" 0 3 '() "に"))))
                  (cons "a ruby run endpoint inside a cluster"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5)
                                (ruby* "group" 0 3 '(((0 1) (0 3))) "に"))))
                  (cons "a ruby annotation run endpoint inside a cluster"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5)
                                (hasheq 'kind "ruby"
                                        'range '(0 3)
                                        'ruby_kind "group"
                                        'annotation joined-annotation
                                        'runs (list (hasheq 'base '(0 3) 'annotation '(0 1)))))))
                  (cons "a mono ruby run over two clusters"
                        (with-constructs refused-inside-a-run
                          (list (plain "tate-chu-yoko" 3 5)
                                (ruby* "mono" 0 5 '(((0 5) (0 3))) "に"))))))])
    (check-equal? (outcome (cdr defect)) 'invalid
                  (format "~a ends the run rather than being refused, though the request also states a refused break" (car defect))))
  (for ([defect (in-list
                 (list (cons "a break that splits a cluster"
                             (body "日本" #:breaks (list (break* 1 "allowed"))))
                       (cons "two breaks at one offset"
                             (body "日本" #:breaks (list (break* 3 "allowed") (break* 3 "mandatory"))))
                       (cons "constructs that cross"
                             (body "日本語" #:constructs (list (plain "warichu" 0 6) (plain "warichu" 3 9))))
                       (cons "a furiwake with fewer splits than its columns ask"
                             (body "日本語" #:constructs (list (hasheq 'kind "furiwake" 'range '(0 9) 'columns 2 'line_gap 0))))
                       (cons "a furiwake with more splits than its columns ask"
                             (body "日本語"
                                   #:breaks (list (break* 3 "mandatory") (break* 6 "allowed"))
                                   #:constructs (list (hasheq 'kind "furiwake" 'range '(0 9) 'columns 2 'line_gap 0))))
                       (cons "more tab signs in a stretch of the paragraph than stops"
                             (body "日\t日\t"
                                   #:tab-stops (list (hasheq 'position 3000 'alignment "start"))))
                       (cons "a tab stop past the measure"
                             (body "日本" #:tab-stops (list (hasheq 'position 30000 'alignment "start"))))))])
    (check-equal? (outcome (cdr defect)) 'invalid (format "~a ends the run" (car defect))))
  (check-equal? (outcome (body "日本語"
                               #:constructs (list (hasheq 'kind "jidori" 'range '(0 9) 'cells 4)
                                                  (hasheq 'kind "emphasis-dots" 'range '(3 9) 'mark "•")
                                                  (ruby* "mono" 3 6 '(((3 6) (0 3))) "ほ"))))
                'composed
                "constructs that nest or share an end do not cross")
  (check-equal? (outcome (body "日\t日\t"
                               #:breaks (list (break* 4 "mandatory"))
                               #:tab-stops (list (hasheq 'position 3000 'alignment "start"))))
                'composed
                "each stretch between mandatory breaks is counted on its own, and one sign in each needs one stop")

  (for ([style : JsonObject (in-list kinsoku-styles)])
    (define (under [one : JsonObject]) : Outcome (outcome (hash-set one 'style style)))
    (define name (format "~a under ~a" (json-ref style 'kinsoku.level) (json-ref style 'kinsoku.relaxation_mechanism)))
    (check-equal? (under (body "y=xx"
                               #:clusters (proportional-formula "y=xx")
                               #:breaks (list (break* 3 "allowed"))
                               #:constructs (list (plain "formula" 0 4))))
                  (refused-at 3)
                  (format "no level relaxes a formula's interior: ~a" name))
    (check-equal? (under (body "日日" #:breaks (list (break* 3 "allowed")) #:constructs (list (hasheq 'kind "jidori" 'range '(0 6) 'cells 4))))
                  (refused-at 3)
                  (format "no level relaxes a jidori between two occurrences of one character: ~a" name))
    (check-equal? (under refused-inside-a-run) (refused-at 4) (format "no level reaches a tate-chu-yoko run: ~a" name))
    (check-equal? (under (body "日本語" #:breaks (list (break* 6 "allowed")) #:constructs (list (ruby* "jukugo" 0 9 '(((0 6) (0 6)) ((6 9) (6 9))) "にほご"))))
                  'composed
                  (format "a jukugo ruby's run boundary is answered: ~a" name))
    (check-equal? (under (body "x=abc"
                               #:clusters (proportional-formula "x=abc")
                               #:breaks (list (break* 2 "allowed"))
                               #:constructs (list (plain "formula" 0 5))))
                  'composed
                  (format "a break beside a math token is answered: ~a" name)))

  (define (tab-in-formula [constructs : (Listof Json)]) : (Listof Json)
    (line-ranges (body "a+\tb"
                       #:breaks '()
                       #:constructs (cons (plain "formula" 0 4) constructs)
                       #:extent 8000
                       #:tab-stops (list (hasheq 'position 500 'alignment "start")))))
  (check-equal? (tab-in-formula '()) '((0 2) (2 4))
                "§3.6.3's cut is made beside a math token inside a formula")
  (check-equal? (tab-in-formula (list (ruby* "mono" 1 2 '(((1 2) (0 3))) "ぷ"))) '((0 2) (2 4))
                "and a ruby over the math token does not withhold it, since the test is the cluster's text")
  (check-equal? (line-ranges (body "日\t日"
                                   #:constructs (list (hasheq 'kind "jidori" 'range '(0 7) 'cells 4))
                                   #:extent 8000
                                   #:tab-stops (list (hasheq 'position 500 'alignment "start"))))
                '((0 7))
                "the cut is not made inside a jidori, whose every boundary is refused")

  (define two : (Listof JsonObject)
    (list (answer (request "first" refused-inside-a-run))
          (answer (request "second" (body "日本" #:breaks (list (break* 3 "allowed")))))))
  (check-equal? (json-ref (first two) 'response) (hasheq 'refusal (hasheq 'code "input.break-inside-construct" 'range '(4 4)))
                "the refusal replaces lines and diagnostics and carries nothing beside its code and range")
  (check-equal? (map (lambda ([one : JsonObject]) (json-ref one 'id)) two) '("first" "second")
                "a refusal is written in its own envelope like any other answer")
  (check-true (hash-has-key? (want-object (json-ref (second two) 'response)) 'lines)
              "and the next request is answered after it"))
