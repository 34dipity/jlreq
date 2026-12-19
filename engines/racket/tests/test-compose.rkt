#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require typed/rackunit racket/list racket/match "../json.rkt" "../model.rkt" "../compose.rkt")

(define-type ByteRange (List Natural Natural))
(define-type PlacementView (List Natural Integer Integer))
(define-type LineView (List ByteRange Integer Integer (Listof PlacementView)))
(define-type NoteView (List String Natural Natural))
(define-type DiagnosticView (List String String Natural Natural String))
(define-type BlockView (List Integer Integer (Listof Integer)))
(define-type TrimSide (U 'before 'after))
(define-type TrimView (List Natural Integer TrimSide))
(define-type MarkView (List Integer Positive-Integer Positive-Integer))
(define-type AnswerPart (U Symbol String))
(define-type TwoUnitCase (List String JsonObject JsonObject String))
(define-type SameUnitCase (List String JsonObject JsonObject))
(define-type WarichuCase (List (Listof String) Natural))
(define-type IterationCase (List String (Listof String)))
(define-type JidoriAlignmentCase (List String Integer Integer Integer))

(module+ test
  (for ([raw : Natural (in-list '(0 10 1000 9000))])
    (check-equal?
     (layout-of (request "a\tb"
                         (list (cluster* 0 1 1000) (cluster* 1 2 raw) (cluster* 2 3 1000))
                         7000
                         #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 6))
                         #:tab-stops (list (stop* 3000))))
     '(((0 3) 0 6000 ((0 0 1000) (1 1000 2000) (2 3000 3000))))
     "jidori preserves an absolute tab target and reserves its declared length"))
  (define alignments : (Listof JidoriAlignmentCase)
    '(("start" 2000 3000 3000)
      ("end" 1000 2000 4000)
      ("center" 1500 2500 3500)
      ("character" 2000 3000 3000)))
  (for ([mode : String (in-list '("horizontal-tb" "vertical-rl"))])
    (for ([case : JidoriAlignmentCase (in-list alignments)])
      (define stop : JsonObject
        (if (string=? (first case) "character")
            (hasheq 'position 3000 'alignment "character" 'character "b")
            (stop* 3000 #:alignment (first case))))
      (check-equal?
       (layout-of (request "a\tb" (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000))
                           8000 #:writing-mode mode
                           #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 6))
                           #:tab-stops (list stop)))
       (list (list '(0 3) 0 6000
                   (list '(0 0 1000) (list 1 1000 (second case))
                         (list 2 (third case) (fourth case)))))
       "an internal target excludes the trailing reservation")))
  (check-equal?
   (layout-of (request "a\tb" (list (cluster* 0 1 1000) (cluster* 1 2 9000) (cluster* 2 3 1000))
                       8000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 6))
                       #:tab-stops (list (stop* 5500))))
   '(((0 3) 0 6500 ((0 0 1000) (1 1000 4500) (2 5500 1000))))
   "a naturally wider jidori stays unreduced")
  (check-equal?
   (layout-of (request "a\tb" (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000))
                       8000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 1))
                       #:tab-stops (list (stop* 3000))))
   '(((0 3) 0 4000 ((0 0 1000) (1 1000 2000) (2 3000 1000))))
   "zero spare room preserves natural placement")
  (check-equal?
   (layout-of (request "a\tb" (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000))
                       8000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 1)
                                              (hasheq 'kind "warichu" 'range '(1 2)))))
   '(((0 3) 0 2010 ((0 0 1000) (1 1000 10) (2 1010 1000))))
   "a nested off-line tab retains its shaped advance")
  (check-equal?
   (layout-of (request "a\tb" (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000))
                       10000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 6)
                                               (ruby-over 0 1 6 500))
                       #:tab-stops (list (stop* 5000))))
   '(((0 3) 0 7000 ((0 1000 1000) (1 3000 2000) (2 5000 1000))))
   "forced ruby space precedes the tab's actual cursor exactly once")
  (check-equal?
   (layout-of (request "a\tb" (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000))
                       10000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 6)
                                               (ruby-over 2 3 6 500))
                       #:tab-stops (list (stop* 3000 #:alignment "end"))))
   '(((0 3) 0 6000 ((0 0 1000) (1 1000 1000) (2 2000 4000))))
   "the terminal reading fits inside the existing jidori reservation")
  (check-equal?
   (layout-of (request "xa\tb"
                       (list (cluster* 0 1 1000) (cluster* 1 2 1000)
                             (cluster* 2 3 10) (cluster* 3 4 1000))
                       10000 #:indent 500
                       #:constructs (list (hasheq 'kind "jidori" 'range '(1 4) 'cells 6))
                       #:tab-stops (list (stop* 5000))))
   '(((0 4) 0 7500 ((0 500 1000) (1 1500 1000) (2 2500 2500) (3 5000 2500))))
   "the natural run uses the prefixed indented cursor")
  (check-equal?
   (layout-of (request "a\tb\tc"
                       (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000)
                             (cluster* 3 4 9000) (cluster* 4 5 1000))
                       10000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 5) 'cells 8))
                       #:tab-stops (list (stop* 3000) (stop* 5000))))
   '(((0 5) 0 8000 ((0 0 1000) (1 1000 2000) (2 3000 1000) (3 4000 1000) (4 5000 3000))))
   "multiple tabs preserve their actual target positions")
  (check-equal?
   (layout-of (request "字字c\td"
                       (list (cluster* 0 3 1000) (cluster* 3 6 1000) (cluster* 6 7 1000)
                             (cluster* 7 8 10) (cluster* 8 9 1000))
                       10000
                       #:constructs (list (hasheq 'kind "jidori" 'range '(6 9) 'cells 4)
                                          (hasheq 'kind "jidori" 'range '(0 6) 'cells 4))
                       #:tab-stops (list (stop* 6000))))
   '(((0 9) 0 8000 ((0 0 3000) (1 3000 1000) (2 4000 1000) (3 5000 1000) (4 6000 2000))))
   "a later run measures room at the cursor produced by the earlier run")
  (check-equal?
   (layout-of (request "字\t字字字"
                       (list (cluster* 0 3 1000) (cluster* 3 4 10) (cluster* 4 7 1000)
                             (cluster* 7 10 1000) (cluster* 10 13 1000))
                       15000
                       #:constructs (list (hasheq 'kind "jidori" 'range '(0 7) 'cells 7)
                                          (hasheq 'kind "jidori" 'range '(7 13) 'cells 4))
                       #:tab-stops (list (stop* 10000 #:alignment "end"))))
   '(((0 13) 0 11000 ((0 0 1000) (1 1000 0) (2 1000 6000) (3 7000 3000) (4 10000 1000))))
   "a future ordinary run contributes its adjusted spacing to the earlier field")
  (for ([constructs : (Listof Json)
                    (in-list (list (list (hasheq 'kind "jidori" 'range '(0 7) 'cells 6)
                                         (hasheq 'kind "jidori" 'range '(7 17) 'cells 8))
                                   (list (hasheq 'kind "jidori" 'range '(7 17) 'cells 8)
                                         (hasheq 'kind "jidori" 'range '(0 7) 'cells 6))))])
    (check-equal?
     (layout-of (request "字\t字字字\t字"
                       (list (cluster* 0 3 1000) (cluster* 3 4 10) (cluster* 4 7 1000)
                             (cluster* 7 10 1000) (cluster* 10 13 1000)
                             (cluster* 13 14 10) (cluster* 14 17 1000))
                       15000
                       #:constructs constructs
                       #:tab-stops (list (stop* 5000 #:alignment "center") (stop* 11000))))
     '(((0 17) 0 14000 ((0 0 1000) (1 1000 0) (2 1000 5000) (3 6000 3000)
                       (4 9000 1000) (5 10000 1000) (6 11000 3000))))
     "future tabbed jidori spacing preserves both declared lengths and origins"))
  (check-equal?
   (layout-of (request "字\t字字字\t字"
                       (list (cluster* 0 3 1000) (cluster* 3 4 10) (cluster* 4 7 1000)
                             (cluster* 7 10 1000) (cluster* 10 13 1000)
                             (cluster* 13 14 10) (cluster* 14 17 1000))
                       15000
                       #:constructs (list (hasheq 'kind "jidori" 'range '(0 7) 'cells 4)
                                          (hasheq 'kind "jidori" 'range '(7 17) 'cells 8))
                       #:tab-stops (list (stop* 5000 #:alignment "center") (stop* 11000))))
   '(((0 17) 0 12500 ((0 0 1000) (1 1000 2000) (2 3000 1500) (3 4500 1500)
                       (4 6000 1000) (5 7000 4000) (6 11000 1500))))
   "future spacing preserves an earlier naturally wider run")
  (check-equal?
   (layout-of (request "a\tb字字\tc"
                       (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000)
                             (cluster* 3 6 1000) (cluster* 6 9 1000)
                             (cluster* 9 10 10) (cluster* 10 11 1000))
                       20000 #:constructs (list (hasheq 'kind "jidori" 'range '(3 11) 'cells 6))
                       #:tab-stops (list (stop* 6000 #:alignment "center") (stop* 10000))))
   '(((0 11) 0 11250 ((0 0 1000) (1 1000 3250) (2 4250 1000) (3 5250 1500)
                       (4 6750 1000) (5 7750 2250) (6 10000 1250))))
   "a preceding plain tab reads the actual prepared jidori prefix")
  (for* ([mode : String (in-list '("horizontal-tb" "vertical-rl"))]
         [cells : Natural (in-list '(1 3 6 7 8 9))])
    (define layouts
      (layout-of (request "字\t字字字\t字"
                          (list (cluster* 0 3 1000) (cluster* 3 4 10) (cluster* 4 7 1000)
                                (cluster* 7 10 1000) (cluster* 10 13 1000)
                                (cluster* 13 14 10) (cluster* 14 17 1000))
                          20000 #:writing-mode mode
                          #:constructs (list (hasheq 'kind "jidori" 'range '(0 7) 'cells 6)
                                             (hasheq 'kind "jidori" 'range '(7 17) 'cells cells))
                          #:tab-stops (list (stop* 5000 #:alignment "center") (stop* 11000)))))
    (check-equal? (length layouts) 1 "both jidori runs stay on one line")
    (define line (car layouts))
    (match (fourth line)
      [(list _ _ _ next _ _ _)
       (check-equal? (second next) 6000
                     "future shares preserve the origin used for their natural measurement")]
      [_ (check-equal? (length (fourth line)) 7 "both runs retain all seven clusters")])
    (check-true (>= (third line) (+ 6000 (max 6000 (* cells 1000))))
                "future prefix growth preserves every captured run floor"))
  (check-equal?
   (layout-of (request "字字\t字"
                       (list (cluster* 0 3 1000) (cluster* 3 6 1000)
                             (cluster* 6 7 10) (cluster* 7 10 1000))
                       10000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 10) 'cells 8))
                       #:tab-stops (list (stop* 6000))))
   '(((0 10) 0 8000 ((0 0 2000) (1 2000 1000) (2 3000 3000) (3 6000 2000))))
   "room at an ordinary boundary absorbed by a tab stays after the run")
  (define outside-alignments : (Listof JidoriAlignmentCase)
    '(("start" 4000 5000 1000)
      ("end" 0 1000 5000)
      ("center" 2500 3500 2500)
      ("character" 0 1000 5000)))
  (for ([case : JidoriAlignmentCase (in-list outside-alignments)])
    (define stop : JsonObject
      (if (string=? (first case) "character")
          (hasheq 'position 5000 'alignment "character" 'character "c")
          (stop* 5000 #:alignment (first case))))
    (check-equal?
     (layout-of (request "a\tbc"
                         (list (cluster* 0 1 1000) (cluster* 1 2 10)
                               (cluster* 2 3 500) (cluster* 3 4 500))
                         10000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 3) 'cells 6))
                         #:tab-stops (list stop)))
     (list (list '(0 4) 0 6500
                 (list '(0 0 1000) (list 1 1000 (second case))
                       (list 2 (third case) (fourth case)) '(3 6000 500))))
     "an outside target includes the reserved space"))
  (for ([alignment : String (in-list '("start" "end" "center" "character"))])
    (define stop : JsonObject
      (if (string=? alignment "character")
          (hasheq 'position 3000 'alignment "character" 'character "b")
          (stop* 3000 #:alignment alignment)))
    (check-equal?
     (layout-of (request "a\tb" (list (cluster* 0 1 1000) (cluster* 1 2 10) (cluster* 2 3 1000))
                         10000 #:constructs (list (hasheq 'kind "jidori" 'range '(0 2) 'cells 6))
                         #:tab-stops (list stop)))
     '(((0 3) 0 7000 ((0 0 1000) (1 1000 5000) (2 6000 1000))))
     "a run ending at its tab reserves space before the outside target")))

(: json-ref (-> JsonObject Symbol Json))
(define (json-ref object name)
  (hash-ref object name (lambda () (error 'json-ref "missing ~a" name))))

(: cluster-end-of (-> JsonObject Natural))
(define (cluster-end-of one)
  (match (json-ref one 'range)
    [(list _ (? exact-nonnegative-integer? end)) end]
    [_ (error 'cluster-end-of "invalid range")]))

(: cluster* (->* (Natural Natural Natural)
                  (#:frame (Option String) #:size (Option Positive-Integer) #:role (Option String))
                  JsonObject))
(define (cluster* start end advance #:frame [frame #f] #:size [size #f] #:role [role #f])
  (define base : JsonObject (hasheq 'range (list start end) 'advance advance))
  (let* ([one (if frame (hash-set base 'frame frame) base)]
         [two (if size (hash-set one 'size (hasheq 'inline size 'block size)) one)])
    (if role (hash-set two 'role role) two)))

(define (request [source : String] [clusters : (Listof Json)] [extent : Integer]
                 #:breaks [breaks : (Listof Json) '()]
                 #:style [style : Json "jlreq-2020"]
                 #:alignment [alignment : (Option String) #f]
                 #:writing-mode [writing-mode : (Option String) #f]
                 #:indent [indent : (Option Integer) #f]
                 #:constructs [constructs : (Listof Json) '()]
                 #:tab-stops [tab-stops : (Listof Json) '()]
                 #:em [em : Integer 1000]
                 #:widow [widow : (Option Integer) #f]) : JsonObject
  (define base : JsonObject
    (hasheq 'source source
            'size (hasheq 'inline em 'block em)
            'frame "full-em"
            'clusters clusters
            'line_extent extent
            'style style))
  (let* ([a (if (null? breaks) base (hash-set base 'breaks breaks))]
         [b (if (null? constructs) a (hash-set a 'constructs constructs))]
         [c (if alignment (hash-set b 'alignment alignment) b)]
         [d (if writing-mode (hash-set c 'writing_mode writing-mode) c)]
         [e (if (null? tab-stops) d (hash-set d 'tab_stops tab-stops))]
         [f (if widow (hash-set e 'widow_minimum_clusters widow) e)])
    (if indent (hash-set f 'first_line_indent indent) f)))

(: break* (-> Natural String JsonObject))
(define (break* offset kind)
  (hasheq 'offset offset 'kind kind))

(: stop* (->* (Natural) (#:alignment String) JsonObject))
(define (stop* position #:alignment [alignment "start"])
  (hasheq 'position position 'alignment alignment))

(: ranges-of (-> JsonObject (Listof ByteRange)))
(define (ranges-of body)
  (define-values (lines notes) (compose (parse-request body)))
  (for/list : (Listof ByteRange) ([one : line (in-list lines)])
    (list (line-start one) (line-end one))))

(: layout-of (-> JsonObject (Listof LineView)))
(define (layout-of body)
  (define-values (lines notes) (compose (parse-request body)))
  (for/list : (Listof LineView) ([one : line (in-list lines)])
    (list (list (line-start one) (line-end one))
          (line-inline-origin one)
          (line-inline-extent one)
          (for/list : (Listof PlacementView) ([each : placed (in-list (line-clusters one))])
            (list (placed-index each) (placed-inline each) (placed-advance each))))))

(: diagnostic-view (-> Diagnostic DiagnosticView))
(define (diagnostic-view one)
  (cond
    [(frame-advance-diagnostic? one)
     (list "layout.frame-contradicts-advance" "warning"
           (frame-advance-diagnostic-start one) (frame-advance-diagnostic-end one) "3.1.2")]
    [(overfull-diagnostic? one)
     (list "layout.overfull" "warning"
           (overfull-diagnostic-start one) (overfull-diagnostic-end one) "3.8.1")]
    [else
     (list "layout.widow" "warning"
           (widow-diagnostic-start one) (widow-diagnostic-end one) "3.5.4")]))

(: notes-of (-> JsonObject (Listof NoteView)))
(define (notes-of body)
  (define-values (lines notes) (compose (parse-request body)))
  (for/list : (Listof NoteView) ([one : Diagnostic (in-list notes)])
    (define view (diagnostic-view one))
    (list (first view) (third view) (fourth view))))

(: diagnostics-of (-> JsonObject (Listof DiagnosticView)))
(define (diagnostics-of body)
  (define-values (lines notes) (compose (parse-request body)))
  (map diagnostic-view notes))

(: blocks-of (-> JsonObject (Listof BlockView)))
(define (blocks-of body)
  (define-values (lines notes) (compose (parse-request body)))
  (for/list : (Listof BlockView) ([one : line (in-list lines)])
    (list (line-block-origin one)
          (line-block-extent one)
          (for/list : (Listof Integer) ([each : placed (in-list (line-clusters one))])
            (placed-block each)))))

(module+ test
  (define dense-paragraph
    (request (make-string 4000 #\日)
             (for/list : (Listof Json) ([i : Natural (in-range 4000)])
               (cluster* (* 3 i) (* 3 (add1 i)) 1000))
             4000000
             #:breaks (for/list : (Listof Json) ([i : Natural (in-range 1 4000)])
                        (break* (* 3 i) "allowed"))))
  (check-exn #rx"compose[.]transition-limit"
             (lambda () (ranges-of dense-paragraph))
             "a fitting paragraph still charges all 8,002,000 raw starts")
  (check-exn #rx"input.invalid-indent"
             (lambda ()
               (parse-request (request "日" (list (cluster* 0 3 1000)) 1000 #:indent -1))))
  (check-exn #rx"input.invalid-indent"
             (lambda ()
               (parse-request (request "日" (list (cluster* 0 3 1000)) 1000 #:indent 1000))))


  (check-equal? (layout-of (request "日本"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                    1000
                                    #:breaks (list (break* 3 "allowed"))))
                '(((0 3) 0 1000 ((0 0 1000))) ((3 6) 0 1000 ((1 0 1000)))))

  (check-equal? (layout-of (request "日本" (list (cluster* 0 3 1000) (cluster* 3 6 1000)) 1000))
                '(((0 6) 0 2000 ((0 0 1000) (1 1000 1000)))))
  (check-equal? (notes-of (request "日本" (list (cluster* 0 3 1000) (cluster* 3 6 1000)) 1000))
                '(("layout.overfull" 0 6)))

  (define (worked-example [scale : Positive-Integer] [preference : String]
                          #:first-break [first-break : String "allowed"]
                          #:widow [widow : (Option Positive-Integer) #f]
                          #:alignment [alignment : String "start"]) : JsonObject
    (request "亜以宇"
             (list (cluster* 0 3 (* scale 718)) (cluster* 3 6 (* scale 2)) (cluster* 6 9 (* scale 619)))
             (* scale 720)
             #:em (* scale 720)
             #:alignment alignment
             #:breaks (list (break* 3 first-break) (break* 6 "allowed"))
             #:style (hasheq 'profile "jlreq-2020" 'adjustment.preference preference)
             #:widow widow))
  (for ([scale : Positive-Integer (in-list '(1 25))])
    (check-equal? (ranges-of (worked-example scale "least-adjustment")) '((0 3) (3 9))
                  "line-break-cost's worked example ties at (0, 10,201) and the earlier last line wins")
    (check-equal? (ranges-of (worked-example scale "least-adjustment" #:alignment "justify"))
                  '((0 3) (3 9))
                  "the paragraph's alignment takes no part in the cost")
    (check-equal? (ranges-of (worked-example scale "even-texture")) '((0 6) (6 9))
                  "under even-texture the break after a costs (0, 10,601) and loses")
    (check-equal? (ranges-of (worked-example scale "least-adjustment" #:first-break "discretionary"))
                  '((0 6) (6 9))
                  "a discretionary break after a costs 5,184,000 more")
    (check-equal? (ranges-of (worked-example scale "even-texture" #:widow 2)) '((0 3) (3 9))
                  "the second search buys the widow minimum off with a line of the same count")
    (check-equal? (notes-of (worked-example scale "even-texture" #:widow 2)) '()
                  "a widow minimum the second search met is not reported")
    (check-equal? (ranges-of (worked-example scale "even-texture" #:widow 3)) '((0 6) (6 9))
                  "a minimum no arrangement of two lines can meet leaves the first arrangement standing")
    (check-equal? (diagnostics-of (worked-example scale "even-texture" #:widow 3))
                  '(("layout.widow" "warning" 6 9 "3.5.4"))
                  "the last line the first arrangement left short is reported once, citing §3.5.4"))

  (check-equal? (diagnostics-of (request "日本"
                                         (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                         2000
                                         #:breaks (list (break* 3 "allowed"))
                                         #:widow 3))
                '(("layout.widow" "warning" 0 6 "3.5.4"))
                "a paragraph of one line short of its minimum has a widow, and §3.5.4 is its one address")
  (check-equal? (diagnostics-of (request "日本"
                                         (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                         2000
                                         #:breaks (list (break* 3 "allowed"))
                                         #:widow 2))
                '()
                "a last line holding exactly the minimum is not a widow")

  (check-equal? (ranges-of (request "日\t本"
                                    (list (cluster* 0 3 1000) (cluster* 3 4 1000) (cluster* 4 7 1000))
                                    10000
                                    #:alignment "start"
                                    #:tab-stops (list (stop* 500))))
                '((0 3) (3 7))
                "a line that keeps a tab sign with no stop left runs the ceiling past the measure")

  (define (pulled-first-line [pattern : String]) : JsonObject
    (request "「亜以宇"
             (list (cluster* 0 3 100 #:frame "proportional") (cluster* 3 6 100)
                   (cluster* 6 9 1100) (cluster* 9 12 100))
             1000
             #:alignment "start"
             #:breaks (list (break* 6 "allowed") (break* 9 "allowed"))
             #:style (hasheq 'profile "jlreq-2020" 'spacing.line_head_opening_bracket pattern)))
  (check-equal? (layout-of (pulled-first-line "pattern-3"))
                '(((0 6) 0 200 ((0 0 100) (1 100 100))) ((6 9) 0 1100 ((2 0 1100))) ((9 12) 0 100 ((3 0 100))))
                "pattern-3 pulls 「 back by no more than a first-line indent of nothing holds, so it stands at the origin, 「亜以宇 is 1,400 wide, and the least overrun is 以 alone")
  (check-equal? (ranges-of (pulled-first-line "pattern-1")) '((0 6) (6 9) (9 12))
                "pattern-1 sets the same three lines")

  (define (after-a-line-head-word-space [mark : String]
                                        [advances : (Pairof Natural (Listof Natural))]
                                        [table : String]) : JsonObject
    (request (string-append "A " mark "亜以宇")
             (list* (cluster* 0 1 500 #:frame "proportional")
                    (cluster* 1 2 250 #:frame "proportional")
                    (cluster* 2 5 (first advances) #:frame "proportional")
                    (for/list : (Listof Json)
                      ([start : Natural (in-list '(5 8 11))]
                       [advance : Natural (in-list (rest advances))])
                      (cluster* start (+ start 3) advance)))
             1000
             #:alignment "start"
             #:breaks (list (break* 1 "mandatory") (break* 8 "allowed") (break* 11 "allowed"))
             #:style (hasheq 'profile "jlreq-2020" 'adjustment.reduction_table table)))
  (for* ([mark+advances : (List String (Pairof Natural (Listof Natural)))
                         (in-list '(("「" (100 100 1100 100)) ("・" (50 50 1050 50))))]
         [table : String (in-list '("table-3" "table-4"))])
    (check-equal? (ranges-of (after-a-line-head-word-space (car mark+advances) (cadr mark+advances) table))
                  '((0 1) (1 8) (8 11) (11 14))
                  (format "under ~a a line-head word space leaves nothing before ~a to give back, and the least overrun is 以 alone"
                          table (car mark+advances))))
  (define (bracket-after-a-line-head-word-space [pattern : String]) : JsonObject
    (request "A 「ああ"
             (list (cluster* 0 1 500 #:frame "proportional") (cluster* 1 2 250 #:frame "proportional")
                   (cluster* 2 5 1000) (cluster* 5 8 1000) (cluster* 8 11 1000))
             2400
             #:alignment "justify"
             #:breaks (list (break* 1 "mandatory"))
             #:style (hasheq 'profile "jlreq-2020"
                             'adjustment.reduction_table "table-3"
                             'spacing.line_head_opening_bracket pattern)))
  (check-equal? (layout-of (bracket-after-a-line-head-word-space "pattern-1"))
                '(((0 1) 0 500 ((0 0 500))) ((1 11) 0 2500 ((1 0 0) (2 0 500) (3 500 1000) (4 1500 1000))))
                "Table 3's 1/2-0 after a line-head word space is not read, so 「 stands at the origin and the line runs 100 past the measure")
  (check-equal? (diagnostics-of (bracket-after-a-line-head-word-space "pattern-1"))
                '(("layout.overfull" "warning" 1 11 "3.8.1"))
                "a line that cannot give back enough says so rather than setting its bracket at -100")
  (check-equal? (layout-of (bracket-after-a-line-head-word-space "pattern-2"))
                '(((0 1) 0 500 ((0 0 500))) ((1 11) 0 3000 ((1 500 0) (2 500 500) (3 1000 1000) (4 2000 1000))))
                "pattern 2 applies to the first visible bracket")

  (define (dot-after-a-line-head-one-em [table : String]) : JsonObject
    (request "日？　・日日"
             (list (cluster* 0 3 1000) (cluster* 3 6 1000 #:role "sentence-terminator") (cluster* 6 9 1000)
                   (cluster* 9 12 1000) (cluster* 12 15 1000) (cluster* 15 18 1000))
             2600
             #:alignment "justify"
             #:breaks (list (break* 6 "mandatory"))
             #:style (hasheq 'profile "jlreq-2020" 'adjustment.reduction_table table)))
  (for ([table : String (in-list '("table-3" "table-4"))])
    (check-equal? (layout-of (dot-after-a-line-head-one-em table))
                  '(((0 6) 0 2000 ((0 0 1000) (1 1000 1000)))
                    ((6 18) 0 2600 ((2 0 0) (3 0 750) (4 600 1000) (5 1600 1000))))
                  (format "under ~a the 1/4-0 before a middle dot after a line-head one em is not read: the dot stands at the origin and the quarter em after it gives back all 150"
                          table)))

  (check-equal? (layout-of (request "日日？　日日日日"
                                    (for/list : (Listof Json) ([start : Natural (in-list '(0 3 6 9 12 15 18 21))])
                                      (if (= start 6)
                                          (cluster* start (+ start 3) 1000 #:role "sentence-terminator")
                                          (cluster* start (+ start 3) 1000)))
                                    3900
                                    #:alignment "justify"
                                    #:breaks (list (break* 9 "allowed") (break* 18 "allowed") (break* 21 "mandatory"))))
                '(((0 9) 0 3900 ((0 0 1000) (1 1900 1000) (2 2900 1000)))
                  ((9 21) 0 3900 ((3 0 0) (4 0 1000) (5 1450 1000) (6 2900 1000)))
                  ((21 24) 0 1000 ((7 0 1000))))
                "no space opens after a line-head one em: the 900 the line lacks goes to the two boundaries between its ideographs, and the line stays tentsuki")

  (for ([start : Natural (in-list '(0 1))] [step : Natural (in-list '(10 8))])
    (define text
      (request "x=+"
               (list (cluster* 0 1 8) (cluster* 1 2 8) (cluster* 2 3 8))
               32
               #:em 8
               #:alignment "start"
               #:breaks (list (break* 2 "allowed"))
               #:constructs (list (hasheq 'kind "warichu" 'range '(0 3))
                                  (hasheq 'kind "formula" 'range (list start 3)))))
    (check-equal? (layout-of (hash-set text 'frame "proportional"))
                  `(((0 3) 0 ,(+ step 8) ((0 0 ,step) (1 ,step 8) (2 0 8))))
                  "a display formula keeps its quarter em beside the symbol on a warichu subline"))

  (define sign (request "=" (list (cluster* 0 1 1700)) 2500 #:alignment "start"))
  (check-equal? (layout-of sign) '(((0 1) 0 1700 ((0 0 1700)))))
  (check-equal? (layout-of (hash-set sign 'constructs (list (hasheq 'kind "formula" 'range '(0 1)))))
                '(((0 1) 0 1000 ((0 0 1000)))))

  (define (independent-formula [source : String]) : JsonObject
    (request source
             (list (cluster* 0 1 1000) (cluster* 1 2 1000) (cluster* 2 3 1000))
             2000
             #:alignment "start"
             #:breaks (list (break* 1 "allowed") (break* 2 "allowed"))
             #:constructs (list (hasheq 'kind "formula" 'range '(0 3)))))
  (check-equal? (ranges-of (independent-formula "x=y")) '((0 1) (1 3))
                "on an independent formula line a break before neither class costs 10,368,000,000")
  (check-equal? (ranges-of (independent-formula "x+y")) '((0 1) (1 3))
                "a break before a math operator costs less than one before neither class")
  (check-equal? (ranges-of
                 (request "（=b"
                          (list (cluster* 0 3 1000)
                                (cluster* 3 4 1000)
                                (cluster* 4 5 1000))
                          1000
                          #:alignment "start"
                          #:breaks (list (break* 3 "allowed"))
                          #:constructs (list (hasheq 'kind "formula" 'range '(0 5)))))
                '((0 5))
                "a formula's permission does not override the common prohibition after an opening bracket")
  (check-equal?
   (layout-of
    (request "a=+b"
             (for/list : (Listof Json) ([start : Natural (in-list '(0 1 2 3))])
               (cluster* start (add1 start) 500 #:frame "proportional"))
             5000
             #:alignment "start"
             #:constructs (list (hasheq 'kind "formula" 'range '(0 4)))))
   '(((0 4) 0 3250 ((0 0 750) (1 750 1000) (2 1750 1000) (3 2750 500))))
   "an independent formula sets a math symbol beside a math operator solid")


  (check-equal? (layout-of (request "日A"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 4 400 #:frame "proportional" #:size 400))
                                    3000))
                '(((0 4) 0 1650 ((0 0 1250) (1 1250 400)))))

  (check-equal? (layout-of (request "日・"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 500 #:frame "half-em"))
                                    4000))
                '(((0 6) 0 2000 ((0 0 1250) (1 1250 750)))))

  (check-equal? (layout-of (request "日・日"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 6 1000 #:role "unit-symbol")
                                          (cluster* 6 9 1000))
                                    9000))
                '(((0 9) 0 2500 ((0 0 1000) (1 1000 500) (2 1500 1000)))))

  (check-equal? (layout-of (request "日？日"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 6 1000 #:role "sentence-terminator")
                                          (cluster* 6 9 1000))
                                    4000
                                    #:alignment "start"))
                '(((0 9) 0 4000 ((0 0 1000) (1 1000 2000) (2 3000 1000)))))
  (check-equal? (layout-of (request "日？日"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 6 1000 #:role "sentence-terminator")
                                          (cluster* 6 9 1000))
                                    3000
                                    #:alignment "start"
                                    #:breaks (list (break* 6 "allowed"))))
                '(((0 6) 0 3000 ((0 0 1000) (1 1000 2000))) ((6 9) 0 1000 ((2 0 1000))))
                "Figure 75 keeps the whole em when it fits at the wrap")

  (check-equal? (layout-of (request "A？　日"
                                    (list (cluster* 0 1 500 #:size 500)
                                          (cluster* 1 4 500 #:size 500 #:role "sentence-terminator")
                                          (cluster* 4 7 1000)
                                          (cluster* 7 10 1000))
                                    5000
                                    #:alignment "start"
                                    #:breaks (list (break* 1 "allowed") (break* 4 "mandatory"))
                                    #:constructs (list (hasheq 'kind "warichu" 'range '(0 4)))))
                '(((0 4) 0 500 ((0 0 500) (1 0 500)))
                  ((4 10) 0 2000 ((2 0 1000) (3 1000 1000))))
                "a sentence terminator inside a warichu does not collapse an ideographic space on the outer line")

  (check-equal? (layout-of (request "日？日"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 6 1000 #:role "sentence-medial")
                                          (cluster* 6 9 1000))
                                    4000
                                    #:style (hasheq 'profile "jlreq-2020"
                                                    'spacing.sentence_medial_dividing_mark "quarter-em")))
                '(((0 9) 0 3500 ((0 0 1250) (1 1250 1250) (2 2500 1000)))))

  (check-equal? (layout-of (request "「日「日"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 1000)
                                          (cluster* 6 9 1000) (cluster* 9 12 1000))
                                    5000
                                    #:indent 1000
                                    #:breaks (list (break* 6 "mandatory"))
                                    #:style (hasheq 'profile "jlreq-2020"
                                                    'spacing.line_head_opening_bracket "pattern-2")))
                '(((0 6) 0 3000 ((0 1500 500) (1 2000 1000))) ((6 12) 0 2000 ((2 500 500) (3 1000 1000)))))

  (define (odd-em-brackets [pattern : String] [indent : Integer]) : JsonObject
    (request "「日「日"
             (list (cluster* 0 3 999) (cluster* 3 6 999) (cluster* 6 9 999) (cluster* 9 12 999))
             9990
             #:em 999
             #:indent indent
             #:alignment "start"
             #:breaks (list (break* 6 "mandatory"))
             #:style (hasheq 'profile "jlreq-2020" 'spacing.line_head_opening_bracket pattern)))
  (check-equal? (layout-of (odd-em-brackets "pattern-2" 0))
                '(((0 6) 0 1999 ((0 500 500) (1 1000 999))) ((6 12) 0 1999 ((2 500 500) (3 1000 999))))
                "pattern 2's half em of an em of 999 is rounded up to 500, and so is the full-em bracket's own body")
  (check-equal? (layout-of (odd-em-brackets "pattern-3" 1000))
                '(((0 6) 0 1999 ((0 500 500) (1 1000 999))) ((6 12) 0 1499 ((2 0 500) (3 500 999))))
                "pattern 3 takes the same 500 from a first-line indent of 1,000, and sets the wrapped line tentsuki")
  (check-equal? (layout-of (odd-em-brackets "pattern-3" 501))
                '(((0 6) 0 1500 ((0 1 500) (1 501 999))) ((6 12) 0 1499 ((2 0 500) (3 500 999))))
                "pattern 3 under a first-line indent of 501 leaves the first line's head indent at 1")
  (for ([indent (in-list '(0 250 499 500))])
    (check-equal? (layout-of (odd-em-brackets "pattern-3" indent))
                  '(((0 6) 0 1499 ((0 0 500) (1 500 999))) ((6 12) 0 1499 ((2 0 500) (3 500 999))))
                  (format "pattern 3 under a first-line indent of ~a sets the first line's head indent at max(0, ~a - 500), which is 0"
                          indent indent)))


  (check-equal? (layout-of (request "亜。"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 500 #:frame "half-em"))
                                    2000))
                '(((0 6) 0 2000 ((0 0 1000) (1 1000 1000)))))
  (check-equal? (layout-of (request "亜。"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 500 #:frame "half-em"))
                                    1900))
                '(((0 6) 0 1500 ((0 0 1000) (1 1000 1000)))))
  (check-equal? (layout-of (request "亜。"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 500 #:frame "half-em"))
                                    1700
                                    #:style (hasheq 'profile "jlreq-2020"
                                                    'adjustment.reduction_table "table-4")))
                '(((0 6) 0 2000 ((0 0 1000) (1 1000 1000)))))

  (check-equal? (layout-of (request "、・"
                                    (list (cluster* 0 3 500 #:frame "half-em")
                                          (cluster* 3 6 250 #:frame "half-em" #:size 500))
                                    800
                                    #:alignment "start"
                                    #:style "jis-reading-2020"))
                '(((0 6) 0 800 ((0 0 625) (1 550 250))))
                "Table 4 reduces only the following quarter in B.2 note 5")

  (check-equal? (layout-of (request "、・末"
                                    (list (cluster* 0 3 500 #:frame "half-em")
                                          (cluster* 3 6 500 #:frame "half-em")
                                          (cluster* 6 9 1000))
                                    1250
                                    #:alignment "start"
                                    #:breaks (list (break* 6 "mandatory"))))
                '(((0 6) 0 1250 ((0 0 1250) (1 750 750))) ((6 9) 0 1000 ((2 0 1000)))))

  (check-equal? (layout-of (request "1A末"
                                    (list (cluster* 0 1 500 #:frame "half-em")
                                          (cluster* 1 2 500 #:frame "proportional" #:size 500)
                                          (cluster* 2 5 1000))
                                    1750
                                    #:breaks (list (break* 1 "allowed"))
                                    #:style (hasheq 'profile "jlreq-2020"
                                                    'classification.grouped_numeral_qualification "by-role")))
                '(((0 5) 0 2125 ((0 0 500) (1 500 750) (2 1125 1000)))))

  (check-equal? (layout-of (request "亜。"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 500 #:frame "half-em"))
                                    1300
                                    #:style (hasheq 'profile "jlreq-2020"
                                                    'adjustment.hanging_punctuation "hanging")))
                '(((0 6) 0 1300 ((0 0 1000) (1 1000 1000)))))


  (check-equal? (layout-of (request "日日末"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 1000) (cluster* 6 9 1000))
                                    2500
                                    #:alignment "justify"
                                    #:breaks (list (break* 6 "mandatory"))))
                '(((0 6) 0 2500 ((0 0 1000) (1 1500 1000))) ((6 9) 0 1000 ((2 0 1000)))))

  (check-equal? (layout-of (request "—…末"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 1000) (cluster* 6 9 1000))
                                    2250
                                    #:alignment "justify"
                                    #:breaks (list (break* 3 "allowed") (break* 6 "mandatory"))))
                '(((0 6) 0 2250 ((0 0 1000) (1 1250 1000))) ((6 9) 0 1000 ((2 0 1000)))))
  (check-equal? (layout-of (request "——末"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 1000) (cluster* 6 9 1000))
                                    1000
                                    #:alignment "start"
                                    #:breaks (list (break* 3 "allowed"))))
                '(((0 9) 0 3000 ((0 0 1000) (1 1000 1000) (2 2000 1000)))))

  (define latin
    (list (cluster* 0 3 1000)
          (cluster* 3 4 1000 #:frame "proportional")
          (cluster* 4 7 1000)
          (cluster* 7 10 1000)))
  (check-equal? (layout-of (request "日A末末" latin 3750
                                    #:alignment "justify"
                                    #:breaks (list (break* 7 "mandatory"))
                                    #:style (hasheq 'profile "jlreq-2020"
                                                    'adjustment.japanese_latin_expansion_ceiling "rigid")))
                '(((0 7) 0 3500 ((0 0 1250) (1 1250 1250) (2 2500 1000))) ((7 10) 0 1000 ((3 0 1000)))))


  (check-equal? (layout-of (request "日本" (list (cluster* 0 3 1000) (cluster* 3 6 1000)) 5000
                                    #:alignment "end"))
                '(((0 6) 3000 2000 ((0 3000 1000) (1 4000 1000)))))
  (check-equal? (layout-of (request "日本" (list (cluster* 0 3 1000) (cluster* 3 6 1000)) 5000
                                    #:alignment "center"))
                '(((0 6) 1500 2000 ((0 1500 1000) (1 2500 1000)))))
  (check-equal? (layout-of (request "日本" (list (cluster* 0 3 1000) (cluster* 3 6 1000)) 5000
                                    #:alignment "start"))
                '(((0 6) 0 2000 ((0 0 1000) (1 1000 1000)))))


  (check-equal? (blocks-of (request "日本"
                                    (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                    1000
                                    #:writing-mode "vertical-rl"
                                    #:breaks (list (break* 3 "allowed"))))
                '((0 1000 (0)) (-1000 1000 (-1000))))

  (check-equal? (layout-of (request "日12日"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 4 300 #:frame "proportional")
                                          (cluster* 4 5 433 #:frame "proportional")
                                          (cluster* 5 8 1000))
                                    16000
                                    #:writing-mode "vertical-rl"
                                    #:constructs (list (hasheq 'kind "tate-chu-yoko" 'range '(3 5)))))
                '(((0 8) 0 3000 ((0 0 1000) (1 1000 300) (2 1000 433) (3 2000 1000)))))
  (check-equal? (blocks-of (request "日12日"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 4 300 #:frame "proportional")
                                          (cluster* 4 5 433 #:frame "proportional")
                                          (cluster* 5 8 1000))
                                    16000
                                    #:writing-mode "vertical-rl"
                                    #:constructs (list (hasheq 'kind "tate-chu-yoko" 'range '(3 5)))))
                '((0 1000 (0 -567 -134 0))))

  (define reduced-tcy
    (request "12・日"
             (list (cluster* 0 1 500 #:frame "proportional")
                   (cluster* 1 2 500 #:frame "proportional")
                   (cluster* 2 5 500 #:frame "half-em")
                   (cluster* 5 8 1000))
             1400
             #:writing-mode "vertical-rl"
             #:alignment "justify"
             #:breaks (list (break* 5 "mandatory"))
             #:constructs (list (hasheq 'kind "tate-chu-yoko" 'range '(0 2)))
             #:style (hasheq 'profile "jlreq-2020" 'adjustment.reduction_table "table-3")))
  (check-equal? (layout-of reduced-tcy)
                '(((0 5) 0 1500 ((0 0 500) (1 0 500) (2 1000 750)))
                  ((5 8) 0 1000 ((3 0 1000))))
                "reduction does not put the run a quarter em inside the middle dot")
  (check-equal? (diagnostics-of reduced-tcy)
                '(("layout.overfull" "warning" 0 5 "3.8.1"))
                "the unrecoverable overrun is reported")
  (check-equal? (layout-of (request "12A日"
                                    (list (cluster* 0 1 500 #:frame "proportional")
                                          (cluster* 1 2 500 #:frame "proportional")
                                          (cluster* 2 3 1000 #:frame "proportional")
                                          (cluster* 3 6 1000))
                                    2500
                                    #:writing-mode "vertical-rl"
                                    #:alignment "justify"
                                    #:breaks (list (break* 3 "mandatory"))
                                    #:constructs
                                    (list (hasheq 'kind "tate-chu-yoko" 'range '(0 2)))))
                '(((0 3) 0 2500 ((0 0 500) (1 0 500) (2 1500 1000)))
                  ((3 6) 0 1000 ((3 0 1000))))
                "Table 6 may open the naturally solid boundary")

  (check-equal? (layout-of (request "、\t「日"
                                    (list (cluster* 0 3 500 #:frame "half-em")
                                          (cluster* 3 4 500 #:frame "proportional")
                                          (cluster* 4 7 500 #:frame "half-em")
                                          (cluster* 7 10 1000))
                                    3000
                                    #:alignment "justify"
                                    #:breaks (list (break* 7 "mandatory"))
                                    #:tab-stops (list (stop* 2000))))
                '(((0 7) 0 2500 ((0 0 500) (1 500 1500) (2 2000 500)))
                  ((7 10) 0 1000 ((3 0 1000))))
                "neither boundary touching a tab sign is opened during justification")


  (check-equal? (layout-of (request "Aあ\tうB"
                                    (list (cluster* 0 1 1000)
                                          (cluster* 1 4 500 #:size 500)
                                          (cluster* 4 5 500 #:size 500)
                                          (cluster* 5 8 500 #:size 500)
                                          (cluster* 8 9 1000))
                                    8000
                                    #:alignment "start"
                                    #:breaks (list (break* 5 "allowed"))
                                    #:constructs (list (hasheq 'kind "warichu" 'range '(1 8)))))
                '(((0 9) 0 3000
                   ((0 0 1000) (1 1000 500) (2 1500 500) (3 1000 500) (4 2000 1000)))))

  (check-equal? (layout-of (request "A\tあうB"
                                    (list (cluster* 0 1 1000)
                                          (cluster* 1 2 500 #:size 500)
                                          (cluster* 2 5 500 #:size 500)
                                          (cluster* 5 8 500 #:size 500)
                                          (cluster* 8 9 1000))
                                    8000
                                    #:alignment "start"
                                    #:breaks (list (break* 5 "allowed"))
                                    #:constructs (list (hasheq 'kind "warichu" 'range '(1 8)))))
                '(((0 9) 0 3000
                   ((0 0 1000) (1 1000 500) (2 1500 500) (3 1000 500) (4 2000 1000)))))

  (check-equal? (layout-of (request "Aあ\tう\tB"
                                    (list (cluster* 0 1 1000)
                                          (cluster* 1 4 500 #:size 500)
                                          (cluster* 4 5 500 #:size 500)
                                          (cluster* 5 8 500 #:size 500)
                                          (cluster* 8 9 1000)
                                          (cluster* 9 10 1000))
                                    8000
                                    #:alignment "start"
                                    #:breaks (list (break* 5 "allowed"))
                                    #:constructs (list (hasheq 'kind "warichu" 'range '(1 8)))
                                    #:tab-stops (list (stop* 2500))))
                '(((0 10) 0 3500
                   ((0 0 1000) (1 1000 500) (2 1500 500) (3 1000 500) (4 2000 500)
                    (5 2500 1000)))))

  (check-equal? (layout-of (request "〈\t〈"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 4 1000)
                                          (cluster* 4 7 1000))
                                    3000
                                    #:alignment "start"
                                    #:constructs
                                    (list (hasheq 'kind "emphasis-dots"
                                                  'range '(0 7)
                                                  'mark "•"))
                                    #:tab-stops (list (stop* 500))))
                '(((0 3) 0 1000 ((0 0 1000)))
                  ((3 7) 0 1500 ((1 0 500) (2 500 1000)))))


  (define full-size-note
    (request "(abcd)"
             (list (cluster* 0 1 1000 #:role "warichu-bracket")
                   (cluster* 1 2 1000)
                   (cluster* 2 3 1000)
                   (cluster* 3 4 1000)
                   (cluster* 4 5 1000)
                   (cluster* 5 6 1000 #:role "warichu-bracket"))
             8000
             #:breaks (list (break* 2 "allowed") (break* 3 "allowed") (break* 4 "allowed"))
             #:constructs (list (hasheq 'kind "warichu" 'range '(0 6)))))
  (check-equal? (blocks-of full-size-note) '((0 1000 (0 -500 -500 500 500 0))))
  (check-equal? (layout-of full-size-note)
                '(((0 6) 0 4000
                   ((0 0 1000) (1 1000 1000) (2 2000 1000) (3 1000 1000) (4 2000 1000)
                    (5 3000 1000)))))

  (define nested-note
    (hash-set full-size-note 'constructs
              (list (hasheq 'kind "warichu" 'range '(1 3))
                    (hasheq 'kind "warichu" 'range '(0 6)))))
  (check-equal? (layout-of nested-note) (layout-of full-size-note))
  (check-equal? (blocks-of nested-note) (blocks-of full-size-note))

  (define (note-with-a-gap [extent : Integer] #:breaks [breaks : (Listof Json) '()]) : JsonObject
    (request "※〉〈あ※"
             (list (cluster* 0 3 1000)
                   (cluster* 3 6 500 #:size 500)
                   (cluster* 6 9 500 #:size 500)
                   (cluster* 9 12 500 #:size 500)
                   (cluster* 12 15 1000))
             extent
             #:alignment "start"
             #:breaks breaks
             #:constructs (list (hasheq 'kind "warichu" 'range '(3 12)))))
  (for ([extent (in-list '(6000 3000))])
    (define note (note-with-a-gap extent))
    (check-equal? (layout-of note)
                  '(((0 15) 0 2750
                     ((0 0 1000) (1 1000 250) (2 1000 250) (3 1250 500) (4 1750 1000)))))
    (check-equal? (blocks-of note) '((0 1000 (0 0 500 500 0)))
                  "An opening bracket stays with the following character."))
  (check-equal? (layout-of (note-with-a-gap 3000 #:breaks (list (break* 9 "allowed"))))
                '(((0 15) 0 2750
                   ((0 0 1000) (1 1000 500) (2 1500 250) (3 1000 500) (4 1750 1000)))))
  (check-equal? (notes-of (note-with-a-gap 3000)) '())


  (check-equal? (layout-of (request "※〉〈日※"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 6 1000)
                                          (cluster* 6 9 1000)
                                          (cluster* 9 12 1000)
                                          (cluster* 12 15 1000))
                                    16000
                                    #:alignment "start"
                                    #:breaks (list (break* 9 "allowed"))
                                    #:constructs (list (hasheq 'kind "furiwake" 'range '(3 12)
                                                               'columns 2 'line_gap 200))))
                '(((0 15) 0 3500 ((0 0 1000) (1 1000 1000) (2 2000 500) (3 1000 1000) (4 2500 1000)))))

  (check-equal? (layout-of (request "※・・日※"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 6 1000)
                                          (cluster* 6 9 1000)
                                          (cluster* 9 12 1000)
                                          (cluster* 12 15 1000))
                                    16000
                                    #:alignment "start"
                                    #:breaks (list (break* 9 "allowed"))
                                    #:constructs (list (hasheq 'kind "furiwake" 'range '(3 12)
                                                               'columns 2 'line_gap 200))))
                '(((0 15) 0 3750 ((0 0 1250) (1 1250 1000) (2 2250 500) (3 1250 1000) (4 2750 1000)))))

  (check-equal? (blocks-of (request "※〉〈日※"
                                    (list (cluster* 0 3 1000)
                                          (cluster* 3 6 1000)
                                          (cluster* 6 9 1000)
                                          (cluster* 9 12 1000)
                                          (cluster* 12 15 1000))
                                    16000
                                    #:alignment "start"
                                    #:breaks (list (break* 9 "allowed"))
                                    #:constructs (list (hasheq 'kind "furiwake" 'range '(3 12)
                                                               'columns 2 'line_gap 200))))
                '((0 2200 (0 0 0 1200 0))))


  (check-equal? (layout-of (request "A％"
                                    (list (cluster* 0 1 1000 #:frame "proportional" #:role "quantity-symbol")
                                          (cluster* 1 4 1000))
                                    1000
                                    #:alignment "start"
                                    #:breaks (list (break* 1 "allowed"))))
                '(((0 4) 0 2000 ((0 0 1000) (1 1000 1000)))))

  (for* ([sign : String (in-list '("%" "％" "℃"))]
         [level : String (in-list '("strict" "loose" "very-loose"))]
         [table : String (in-list '("table-3" "table-4" "table-5"))]
         [case : (List String Integer Integer)
               (in-list '(("start" 2000 750) ("justify" 1600 625) ("justify" 2000 1000)))])
    (define end (add1 (bytes-length (string->bytes/utf-8 sign))))
    (define style (hasheq 'profile "jlreq-2020" 'kinsoku.level level 'adjustment.reduction_table table))
    (define lines
      (layout-of (request (string-append "1" sign "末")
                          (list (cluster* 0 1 500 #:frame "half-em" #:role "grouped-numeral")
                                (cluster* 1 end 1000) (cluster* end (+ end 3) 1000))
                          (second case) #:alignment (first case) #:style style
                          #:breaks (list (break* end "mandatory")))))
    (define expected
      (cond [(or (string=? level "strict") (string=? sign "℃")) 500]
            [(string=? table "table-5") 750]
            [else (third case)]))
    (check-equal? (map (lambda ([entry : PlacementView]) (second entry)) (fourth (first lines)))
                  (list 0 expected)
                  (format "1~a ~a ~a ~a" sign level table case)))

  (for ([prefix : String (in-list '("0" "9" "１" "９" "A" "1x"))])
    (define offset (bytes-length (string->bytes/utf-8 prefix)))
    (define end (+ offset 3))
    (define cells
      (list (cluster* 0 offset 1000 #:frame "proportional") (cluster* offset end 1000)))
    (define numeral? (or (string=? prefix "0") (string=? prefix "9")))
    (check-equal?
     (ranges-of (request (string-append prefix "％") cells 1000
                         #:alignment "start" #:breaks (list (break* offset "allowed"))))
     (if numeral? (list (list 0 end)) (list (list 0 offset) (list offset end)))
     (string-append "Postfix break for " prefix))
    (define lines
      (layout-of (request (string-append prefix "％末")
                          (append cells (list (cluster* end (+ end 3) 1000))) 2250
                          #:alignment "justify" #:breaks (list (break* end "mandatory")))))
    (check-equal? (third (first lines)) (if numeral? 2000 2250)
                  (string-append "Postfix expansion for " prefix)))

  (for* ([mechanism : String (in-list '("reclassify" "matrix"))]
         [level : String (in-list '("very-strict" "strict" "very-loose"))]
         #:unless (and (string=? mechanism "reclassify") (string=? level "very-strict"))
         [iteration : String (in-list '("permitted" "prohibited" "replaced"))]
         [mark : String (in-list '("々" "ー" "ぁ" "ァ" "〻"))])
    (define style
      (hasheq 'profile "jlreq-2020" 'kinsoku.level level
              'kinsoku.relaxation_mechanism mechanism
              'kinsoku.grouped_numeral_before_western "unbreakable"
              'kinsoku.iteration_mark_at_line_head iteration))
    (define permitted?
      (and (not (string=? level "very-strict")) (not (string=? mark "〻"))
           (or (not (string=? mark "々")) (not (string=? iteration "prohibited"))
               (string=? level "very-loose"))))
    (define (check-gap [source : String] [extent : Integer])
      (define lines
        (layout-of (request source
                            (list (cluster* 0 3 1000) (cluster* 3 6 1000)
                                  (cluster* 6 9 1000) (cluster* 9 12 1000))
                            extent #:style style #:alignment "justify"
                            #:breaks (list (break* 9 "mandatory")))))
      (check-equal? (map (lambda ([entry : PlacementView]) (second entry)) (fourth (first lines)))
                    (list 0 (if permitted? 1125 1000) (- extent 1000))
                    (string-append source " " level " " mechanism " " iteration)))
    (check-gap (string-append mark "—日末") 3250)
    (check-gap (string-append "。" mark "日末") 3500))

  (define sound-mark : (-> String Natural)
    (lambda ([level : String])
      (length (layout-of (request "日ー"
                                  (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                  1000
                                  #:alignment "start"
                                  #:breaks (list (break* 3 "allowed"))
                                  #:style (hasheq 'profile "jlreq-2020" 'kinsoku.level level))))))
  (check-equal? (sound-mark "very-loose") 2)
  (check-equal? (sound-mark "loose") 2)
  (check-equal? (sound-mark "strict") 2)
  (check-equal? (length (layout-of (request "日ー"
                                            (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                            1000
                                            #:alignment "start"
                                            #:breaks (list (break* 3 "allowed"))
                                            #:style (hasheq 'profile "jlreq-2020"
                                                            'kinsoku.level "very-strict"
                                                            'kinsoku.grouped_numeral_before_western "unbreakable"
                                                            'kinsoku.relaxation_mechanism "matrix"))))
                1)

  (check-equal? (length (layout-of (request "№ー"
                                            (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                            1000
                                            #:alignment "start"
                                            #:breaks (list (break* 3 "allowed")))))
                1)
  (check-equal? (length (layout-of (request "№ー"
                                            (list (cluster* 0 3 1000) (cluster* 3 6 1000))
                                            1000
                                            #:alignment "start"
                                            #:breaks (list (break* 3 "allowed"))
                                            #:style (hasheq 'profile "jlreq-2020"
                                                            'kinsoku.relaxation_mechanism "matrix"))))
                2)

  (define (lines-with-one-break [source : String] [clusters : (Listof Json)] [extent : Integer]
                                [offset : Natural] [style : Json]
                                #:constructs [constructs : (Listof Json) '()]) : Natural
    (length (layout-of (request source clusters extent
                                #:alignment "start"
                                #:breaks (list (break* offset "allowed"))
                                #:constructs constructs
                                #:style style))))
  (: at-level (-> String AnswerPart * JsonObject))
  (define (at-level level . answers)
    (define base : JsonObject
      (if (string=? level "very-strict")
          (hasheq 'profile "jlreq-2020"
                  'kinsoku.level level
                  'kinsoku.grouped_numeral_before_western "unbreakable"
                  'kinsoku.relaxation_mechanism "matrix")
          (hasheq 'profile "jlreq-2020" 'kinsoku.level level)))
    (let loop ([rest : (Listof AnswerPart) answers] [style : JsonObject base])
      (cond
        [(null? rest) style]
        [(null? (cdr rest)) (error 'at-level "answer without a value")]
        [else
         (define name (car rest))
         (define value (cadr rest))
         (unless (symbol? name) (error 'at-level "answer name is not a symbol"))
         (unless (string? value) (error 'at-level "answer value is not a string"))
         (loop (cddr rest) (hash-set style name value))])))
  (: numeral (-> Natural Natural JsonObject))
  (define (numeral start end) (cluster* start end 500 #:frame "half-em" #:role "grouped-numeral"))
  (: unit (-> Natural Natural JsonObject))
  (define (unit start end) (cluster* start end 500 #:frame "proportional" #:role "unit-symbol"))
  (: western (-> Natural Natural JsonObject))
  (define (western start end) (cluster* start end 500 #:frame "proportional"))
  (: two-units (-> String JsonObject JsonObject String AnswerPart * Natural))
  (define (two-units source before after level . answers)
    (lines-with-one-break source (list before after) 500 (cluster-end-of before)
                          (apply at-level level answers)))
  (define distinct-unit-cases : (Listof TwoUnitCase)
    (list (list "12" (numeral 0 1) (numeral 1 2) "two different grouped numerals (cl-24, cl-24)")
          (list "℧Ω" (unit 0 3) (unit 3 5) "two different unit symbols (cl-25, cl-25)")
          (list "℧a" (unit 0 3) (western 3 4) "a unit symbol before a Western character (cl-25, cl-27)")
          (list "a℧" (western 0 1) (unit 1 4) "a Western character before a unit symbol (cl-27, cl-25)")
          (list "a1" (western 0 1) (numeral 1 2) "a Western character before a grouped numeral (cl-27, cl-24)")
          (list "ab" (western 0 1) (western 1 2) "two different Western characters (cl-27, cl-27)")))
  (for* ([pair : TwoUnitCase (in-list distinct-unit-cases)]
         [level : String (in-list '("very-loose" "loose" "strict" "very-strict"))])
    (check-equal? (two-units (first pair) (second pair) (third pair) level) 1
                  (format "~a, ~a, stay together at ~a, because no level's list names either class"
                          (fourth pair) (first pair) level)))
  (define same-unit-cases : (Listof SameUnitCase)
    (list (list "11" (numeral 0 1) (numeral 1 2))
          (list "℧℧" (unit 0 3) (unit 3 6))
          (list "aa" (western 0 1) (western 1 2))))
  (for ([pair : SameUnitCase (in-list same-unit-cases)])
    (check-equal? (two-units (first pair) (second pair) (third pair) "very-loose") 1
                  (format "~a lies outside the same-kind exception for cl-08" (first pair)))
    (check-equal? (two-units (first pair) (second pair) (third pair) "loose") 1
                  (format "~a stays together at loose" (first pair))))
  (check-equal? (two-units "1A" (numeral 0 1) (western 1 2) "very-loose"
                           'kinsoku.grouped_numeral_before_western "unbreakable")
                1
                "§C.2 note 10's unbreakable grouped numeral before a Western character is not relaxed at very-loose, whose list names neither class")

  (define kunojiten : (Listof Json) (list (cluster* 0 3 1000) (cluster* 3 6 1000)))
  (check-equal? (lines-with-one-break "〳〵" kunojiten 1000 3
                                      (at-level "very-loose" 'spacing.inseparable_kind "member"))
                1
                "under member U+3033 and U+3035 are two kinds, so very-loose's same-kind entry does not reach them and §C.2 note 5 holds")
  (check-equal? (lines-with-one-break "〳〵" kunojiten 1000 3
                                      (at-level "very-loose" 'spacing.inseparable_kind "mark-family"))
                2
                "under mark-family the kunojiten marks are one kind, which very-loose relaxes")

  (define (annotation [kind : String] [start : Natural] [end : Natural]) : JsonObject
    (hasheq 'kind kind 'range (list start end)
            'annotation (hasheq 'source "注" 'size (hasheq 'inline 500 'block 500) 'frame "full-em"
                                'clusters (list (hasheq 'range '(0 3) 'advance 500)))))
  (define (mono-ruby [start : Natural] [end : Natural]) : JsonObject
    (hasheq 'kind "ruby" 'range (list start end) 'ruby_kind "mono"
            'annotation (hasheq 'source "に" 'size (hasheq 'inline 500 'block 500) 'frame "full-em"
                                'clusters (list (hasheq 'range '(0 3) 'advance 500)))
            'runs (list (hasheq 'base (list start end) 'annotation '(0 3)))))
  (define full-pair : (Listof Json) (list (cluster* 0 3 1000) (cluster* 3 6 1000)))
  (: beside-construct (-> String JsonObject String AnswerPart * Natural))
  (define (beside-construct source construct level . answers)
    (lines-with-one-break source full-pair 1000 3 (apply at-level level answers)
                          #:constructs (list construct)))
  (for ([level : String (in-list '("very-loose" "loose"))])
    (check-equal? (beside-construct "・日" (annotation "reference-mark" 3 6) level) 2
                  (format "~a lists the middle dot, and the reference mark on the other side is not consulted" level)))
  (check-equal? (beside-construct "・日" (annotation "reference-mark" 3 6) "strict") 1
                "strict lists no middle dot, and a line breaks before no reference mark there")
  (check-equal? (beside-construct "日‐" (mono-ruby 0 3) "loose") 2
                "loose lists the hyphen, so it may begin a line after a ruby character complex")
  (check-equal? (beside-construct "日‐" (mono-ruby 0 3) "strict") 1
                "strict lists no hyphen")
  (check-equal? (beside-construct "№日" (hasheq 'kind "emphasis-dots" 'range '(3 6) 'mark "•") "very-loose") 2
                "very-loose lists the prefixed abbreviation, so it may end a line before an ornamented character complex")
  (check-equal? (beside-construct "№日" (hasheq 'kind "emphasis-dots" 'range '(3 6) 'mark "•") "loose") 1
                "loose lists no prefixed abbreviation")
  (check-equal? (beside-construct "日ー" (annotation "script" 0 3) "strict" 'kinsoku.relaxation_mechanism "matrix") 2
                "under matrix strict relaxes the boundary before a prolonged sound mark after an ornamented character complex")
  (check-equal? (beside-construct "日ー" (annotation "script" 0 3) "very-strict") 1
                "very-strict relaxes nothing")
  (check-equal? (beside-construct "日日" (annotation "reference-mark" 3 6) "very-loose") 1
                "a repeated ideograph stays attached to its reference mark at very loose")
  (check-equal? (beside-construct "日月" (annotation "reference-mark" 3 6) "very-loose") 1
                "two different ideographs before a reference mark are not relaxed at very-loose")

  (: warichu-line (-> (Listof String) Natural String AnswerPart * Natural))
  (define (warichu-line seq offset level . answers)
    (define clusters : (Listof Json)
      (for/list : (Listof Json) ([one : String (in-list seq)] [at : Natural (in-naturals)])
        (cluster* (* 3 at) (* 3 (add1 at)) 1000
                  #:role (and (memv at '(1 4)) "warichu-bracket"))))
    (lines-with-one-break (apply string-append seq) clusters 2000 offset (apply at-level level answers)
                          #:constructs (list (hasheq 'kind "warichu" 'range '(3 15)))))
  (check-equal? (warichu-line '("№" "（" "字" "字" "）" "後") 3 "very-loose") 2
                "very-loose lists the prefixed abbreviation, so a line may end before a warichu's opening bracket after one")
  (check-equal? (warichu-line '("№" "（" "字" "字" "）" "後") 3 "loose") 1
                "loose lists no prefixed abbreviation")
  (check-equal? (warichu-line '("前" "（" "字" "字" "）" "‐") 15 "loose") 2
                "loose lists the hyphen, so it may begin a line after a warichu's closing bracket")
  (check-equal? (warichu-line '("前" "（" "字" "字" "）" "‐") 15 "strict") 1
                "strict lists no hyphen")
  (define warichu-cases : (Listof WarichuCase)
    (list (list '("前" "（" "ー" "字" "）" "後") 6)
          (list '("前" "（" "字" "ー" "）" "後") 12)
          (list '("前" "（" "‐" "字" "）" "後") 6)
          (list '("前" "（" "字" "‐" "）" "後") 12)
          (list '("前" "（" "（" "字" "）" "後") 6)
          (list '("前" "（" "々" "字" "）" "後") 6)
          (list '("前" "（" "字" "？" "）" "後") 12)
          (list '("前" "（" "字" "）" "）" "後") 12)))
  (for* ([level : String (in-list '("very-loose" "loose" "strict" "very-strict"))]
         [mechanism : String (in-list '("reclassify" "matrix"))]
         [inner : WarichuCase (in-list warichu-cases)]
         #:unless (and (equal? level "very-strict") (equal? mechanism "reclassify")))
    (check-equal? (warichu-line (first inner) (second inner) level
                                'kinsoku.relaxation_mechanism mechanism
                                'kinsoku.iteration_mark_at_line_head "permitted")
                  1
                  (format "~a at ~a under ~a does not break just inside the warichu's bracket, which no level relaxes"
                          (apply string-append (first inner)) level mechanism)))

  (define iteration-cases : (Listof IterationCase)
    (list (list "№々" '("loose" "strict")) (list "々‐" '("strict"))
          (list "々？" '("loose" "strict")) (list "々：" '("loose" "strict"))
          (list "々・" '("strict")) (list "々ゝ" '("loose" "strict"))))
  (for* ([pair : IterationCase (in-list iteration-cases)]
         [level : String (in-list (second pair))]
         [leading : String (in-list '("permitted" "replaced"))])
    (check-equal? (lines-with-one-break (first pair) full-pair 1000 3
                                        (at-level level 'kinsoku.relaxation_mechanism "reclassify"
                                                  'kinsoku.iteration_mark_at_line_head leading))
                  1
                  (format "under reclassify at ~a the entry for U+3005 is §C.2 note 1, and Table 2 keeps ~a together as it keeps an ideograph"
                          level (first pair)))
    (check-equal? (lines-with-one-break (first pair) full-pair 1000 3
                                        (at-level level 'kinsoku.relaxation_mechanism "matrix"
                                                  'kinsoku.iteration_mark_at_line_head leading))
                  2
                  (format "under matrix at ~a the boundary beside U+3005 in ~a is relaxed" level (first pair)))
    (for ([mechanism : String (in-list '("reclassify" "matrix"))])
      (check-equal? (lines-with-one-break (first pair) full-pair 1000 3
                                          (at-level "very-loose" 'kinsoku.relaxation_mechanism mechanism
                                                    'kinsoku.iteration_mark_at_line_head leading))
                    2
                    (format "very-loose relaxes ~a as a cl-09 character under ~a" (first pair) mechanism))))

  (for* ([level : String (in-list '("very-loose" "loose" "strict" "very-strict"))]
         [mechanism : String (in-list '("reclassify" "matrix"))]
         [leading : String (in-list '("prohibited" "permitted" "replaced"))]
         #:unless (and (equal? level "very-strict") (equal? mechanism "reclassify")))
    (check-equal? (beside-construct "日々" (annotation "reference-mark" 3 6) level
                                    'kinsoku.relaxation_mechanism mechanism
                                    'kinsoku.iteration_mark_at_line_head leading)
                  1
                  (format "U+3005 under a reference mark is a reference mark, which note 1 does not reach, at ~a under ~a, ~a"
                          level mechanism leading)))
  (for* ([level : String (in-list '("loose" "strict"))]
         [pair : String (in-list '("々？" "々：" "々ゝ"))]
         [construct : JsonObject (in-list (list (hasheq 'kind "emphasis-dots" 'range '(0 3) 'mark "•")
                                                (annotation "script" 0 3)
                                                (mono-ruby 0 3)))])
    (define matrix : (Listof AnswerPart)
      (list 'kinsoku.relaxation_mechanism "matrix" 'kinsoku.iteration_mark_at_line_head "permitted"))
    (check-equal? (apply beside-construct pair construct level matrix) 1
                  (format "under matrix at ~a the entry for U+3005 does not reach ~a under a ~a" level pair (json-ref construct 'kind)))
    (check-equal? (lines-with-one-break pair full-pair 1000 3 (apply at-level level matrix)) 2
                  (format "and bare ~a breaks under matrix at ~a" pair level)))
  (for ([pair : String (in-list '("日・" "日％" "……" "‥‥"))])
    (check-equal? (lines-with-one-break pair full-pair 1000 3 (at-level "loose")) 2
                  (format "loose relaxes ~a" pair))
    (check-equal? (beside-construct pair (annotation "reference-mark" 3 6) "loose") 1
                  (format "and not with a reference mark over the second character of ~a, which is then no member of the entry's class" pair)))
  (check-equal? (lines-with-one-break "日%" (list (cluster* 0 3 1000) (cluster* 3 4 1000)) 1000 3 (at-level "loose")) 2
                "loose relaxes the percent sign")
  (check-equal? (lines-with-one-break "日%" (list (cluster* 0 3 1000) (cluster* 3 4 1000)) 1000 3 (at-level "loose")
                                      #:constructs (list (annotation "reference-mark" 3 4)))
                1
                "and not a percent sign under a reference mark")
  (check-equal? (lines-with-one-break "日･" full-pair 1000 3 (at-level "loose")) 2
                "U+FF65 is the loose list's middle dot, as the classification reads it")
  (for ([pair : String (in-list '("〳〵" "〴〵" "〵〳" "〵〴"))])
    (define family : (Listof AnswerPart) (list 'spacing.inseparable_kind "mark-family"))
    (check-equal? (lines-with-one-break pair full-pair 1000 3 (apply at-level "very-loose" family)) 2
                  (format "very-loose relaxes ~a, one kind under mark-family" pair))
    (check-equal? (apply beside-construct pair (annotation "reference-mark" 3 6) "very-loose" family) 1
                  (format "and not with a reference mark over the second character of ~a, which is then not cl-08" pair)))
  (check-equal? (beside-construct "〵〵" (annotation "reference-mark" 3 6) "very-loose") 1
                "a reference mark puts the second U+3035 outside cl-08")

  (define (proportional-pair [first-text : String] [second-text : String]
                             [role : (Option String)] [level : String]) : Natural
    (define first-end (bytes-length (string->bytes/utf-8 first-text)))
    (define end (+ first-end (bytes-length (string->bytes/utf-8 second-text))))
    (lines-with-one-break (string-append first-text second-text)
                          (list (cluster* 0 first-end 500 #:frame "proportional" #:role role)
                                (cluster* first-end end 500 #:frame "proportional" #:role role))
                          500 first-end (at-level level)))
  (for ([role : (Option String) (in-list (list #f "grouped-numeral" "unit-symbol"))])
    (for ([pair : (List String String)
                (in-list (list (list "a" "a") (list "e\u0301" "e\u0301")
                               (list "1\uFE0F" "1\uFE0F") (list "\u00E9" "\u00E9")))])
      (check-equal? (proportional-pair (first pair) (second pair) role "very-loose") 1
                    (format "~a~a stays together at very-loose, role ~a" (first pair) (second pair) role))
      (check-equal? (proportional-pair (first pair) (second pair) role "loose") 1
                    (format "~a~a stays together at loose, role ~a" (first pair) (second pair) role)))
    (for ([pair (in-list (list (list "Ａ" "A") (list "A" "Ａ") (list "１" "1") (list "1" "１")
                               (list "\u00E9" "e\u0301") (list "E\u0301" "Ｅ\u0301") (list "a" "b")))])
      (check-equal? (proportional-pair (first pair) (second pair) role "very-loose") 1
                    (format "~a~a is two characters as supplied, which very-loose does not relax, role ~a" (first pair) (second pair) role))))


  (check-equal? (layout-of (request " A B"
                                    (list (cluster* 0 1 333 #:frame "proportional")
                                          (cluster* 1 2 500 #:frame "proportional")
                                          (cluster* 2 3 333 #:frame "proportional")
                                          (cluster* 3 4 500 #:frame "proportional"))
                                    2000
                                    #:alignment "justify"
                                    #:breaks (list (break* 3 "mandatory"))))
                '(((0 3) 0 500 ((0 0 0) (1 0 500) (2 500 0))) ((3 4) 0 500 ((3 0 500)))))

  (check-equal? (layout-of (request " A"
                                    (list (cluster* 0 1 333 #:frame "proportional" #:role "formula")
                                          (cluster* 1 2 500 #:frame "proportional"))
                                    2000
                                    #:alignment "start"))
                '(((0 2) 0 833 ((0 0 333) (1 333 500))))
                "a proportional U+0020 with a non-text role is content, not a Western word space")

  (check-equal? (layout-of (request "日 "
                                    (list (cluster* 0 3 1000) (cluster* 3 4 1000))
                                    4000))
                '(((0 4) 0 2000 ((0 0 1000) (1 1000 1000)))))


  (check-equal? (layout-of (request "" '() 1000)) '())
  (check-equal? (notes-of (request "" '() 1000)) '()))

(: trims-of (-> JsonObject (Listof (Listof TrimView))))
(define (trims-of body)
  (define-values (lines notes) (compose (parse-request body)))
  (for/list : (Listof (Listof TrimView)) ([one : line (in-list lines)])
    (for/list : (Listof TrimView) ([each : trimmed (in-list (line-trims one))])
      (list (trimmed-cluster each) (trimmed-amount each) (if (trimmed-before? each) 'before 'after)))))

(define (characters [texts : (Listof String)] [advance : Natural] [measure : Integer]
                    #:em [em : Integer 1000]
                    #:advances [advances : (Option (Listof Natural)) #f]
                    #:roles [roles : (Option (Listof (Option String))) #f]
                    #:frames [frames : (Option (Listof (Option String))) #f]
                    #:breaks [breaks : (Listof Json) '()]
                    #:constructs [constructs : (Listof Json) '()]) : JsonObject
  (define ends : (Listof Natural)
    (for/fold ([out : (Listof Natural) '()] #:result (reverse out)) ([one : String (in-list texts)])
      (cons (+ (if (null? out) 0 (car out)) (bytes-length (string->bytes/utf-8 one))) out)))
  (define count (length texts))
  (define advances* : (Listof Natural) (if advances advances (make-list count advance)))
  (define roles* : (Listof (Option String)) (if roles roles (make-list count #f)))
  (define frames* : (Listof (Option String)) (if frames frames (make-list count #f)))
  (unless (and (= (length advances*) count) (= (length roles*) count) (= (length frames*) count))
    (error 'characters "parallel input length mismatch"))
  (request (apply string-append texts)
           (for/list : (Listof Json)
             ([end : Natural (in-list ends)]
              [start : Natural (in-list (cons 0 ends))]
              [width : Natural (in-list advances*)]
              [role : (Option String) (in-list roles*)]
              [frame : (Option String) (in-list frames*)])
             (cluster* start end width #:role role #:frame frame))
           measure
           #:em em
           #:alignment "start"
           #:breaks breaks
           #:constructs constructs))

;;; An amount in ems rounded up and the numbers of a layout exact until they are reported (docs/decisions/integer-contract-edges.md), the full-em frame that contradicts its advance (docs/decisions/frame-normalization.md), and a warichu's part on a line measured precisely (docs/decisions/stacked-structure-geometry.md), each at the figures its page states.
(module+ test
  (check-equal? (layout-of (characters '("「" "亜" "」" "。") 7 100 #:em 7))
                '(((0 12) 0 23 ((0 0 4) (1 4 7) (2 11 4) (3 15 8))))
                "at an em of seven each full-em bracket keeps a body of ⌈7 / 2⌉ = 4, and the full stop takes the four of its half em at the line end")
  (check-equal? (trims-of (characters '("「" "亜" "」" "。") 7 100 #:em 7))
                '(((0 3 before) (2 3 after) (3 3 after)))
                "and three units are trimmed from each, on the side §3.1.2 puts its space")
  (check-equal? (layout-of (characters '("「" "亜") 858993457 2000000000 #:em 858993457))
                '(((0 6) 0 1288490186 ((0 0 429496729) (1 429496729 858993457))))
                "at an em of 858,993,457 the bracket's body is 429,496,729")
  (check-equal? (trims-of (characters '("「" "亜") 858993457 2000000000 #:em 858993457))
                '(((0 429496728 before)))
                "and its trim 429,496,728")
  (check-equal? (layout-of (characters '("亜" "・" "亜") 7 100 #:em 7))
                '(((0 9) 0 22 ((0 0 9) (1 9 6) (2 15 7))))
                "a middle dot at an em of seven keeps four and takes a quarter em of ⌈7 / 4⌉ = 2 on each side")
  (check-equal? (trims-of (characters '("亜" "・" "亜") 7 100 #:em 7))
                '(((1 1 before) (1 2 after)))
                "and the odd unit of its surplus of three is trimmed after it")
  (check-equal? (layout-of (characters '("日" "日" "日" "日") 1000 2147483647
                                       #:advances '(2147482647 1000 1000 1000)))
                '(((0 12) 0 2147485647 ((0 0 2147482647) (1 2147482647 1000) (2 2147483647 1000) (3 2147484647 1000))))
                "a line past the largest measure is composed exactly, and nothing is held at a bound on the way")
  (check-equal? (diagnostics-of (characters '("「" "「") 1 1 #:em 1))
                '(("layout.frame-contradicts-advance" "warning" 0 3 "3.1.2")
                  ("layout.frame-contradicts-advance" "warning" 3 6 "3.1.2")
                  ("layout.overfull" "warning" 0 6 "3.8.1"))
                "two full-em brackets at an em of one unit hold no room for §3.1.2's space, and each is reported before the line's overrun")
  (check-equal? (trims-of (characters '("「" "「") 1 1 #:em 1)) '(())
                "and neither is trimmed")
  (for ([advance (in-list '(100 500))])
    (check-equal? (diagnostics-of (characters '("（") advance 5000))
                  '(("layout.frame-contradicts-advance" "warning" 0 3 "3.1.2"))
                  (format "a full-em parenthesis of advance ~a at a thousand units has no room past its half em" advance)))
  (check-equal? (diagnostics-of (characters '("（") 501 5000)) '()
                "one of advance 501 has a unit past it, which is trimmed")
  (check-equal? (trims-of (characters '("（") 501 5000)) '(((0 1 before)))
                "before the bracket")
  (check-equal? (diagnostics-of (characters '("(") 100 5000 #:frames '("proportional"))) '()
                "a parenthesis on the proportional frame states no frame to contradict")
  (check-equal? (diagnostics-of (characters '("「" "日" "「" "日") 1000 500
                                            #:advances '(100 1000 100 1000)
                                            #:breaks (list (break* 6 "mandatory"))))
                '(("layout.frame-contradicts-advance" "warning" 0 3 "3.1.2")
                  ("layout.overfull" "warning" 0 6 "3.8.1")
                  ("layout.frame-contradicts-advance" "warning" 6 9 "3.1.2")
                  ("layout.overfull" "warning" 6 12 "3.8.1"))
                "each line reports its own clusters' contradictions and then its own overrun")
  (check-equal? (layout-of (characters '("日" "」" "日") 1000 2000
                                       #:breaks (list (break* 6 "mandatory"))
                                       #:constructs (list (hasheq 'kind "warichu" 'range '(3 9)))))
                '(((0 6) 0 1500 ((0 0 1000) (1 1000 500))) ((6 9) 0 1000 ((2 0 1000))))
                "the part a break leaves on a line takes nothing after its last cluster where it ends the line")
  (define (bracketed-roles [count : Positive-Integer]) : (Listof (Option String))
    (for/list : (Listof (Option String)) ([at : Natural (in-range count)])
      (and (memv at (list 1 (- count 2))) "warichu-bracket")))
  (check-equal? (layout-of (characters '("前" "（" "字" "。" "）" "後") 1000 10000
                                       #:roles (bracketed-roles 6)
                                       #:constructs (list (hasheq 'kind "warichu" 'range '(3 15)))))
                '(((0 18) 0 5000 ((0 0 1000) (1 1000 1000) (2 2000 1000) (3 2000 500) (4 3000 1000) (5 4000 1000))))
                "a note of 字。 divides into 字 and 。, is an em wide, and puts the closing bracket at 3,000")
  (check-equal? (layout-of (characters '("前" "（" "字" " " "）" "後") 1000 2000
                                       #:advances '(1000 1000 1000 250 1000 1000)
                                       #:frames '(#f #f #f "proportional" #f #f)
                                       #:roles (bracketed-roles 6)
                                       #:constructs (list (hasheq 'kind "warichu" 'range '(3 13)))))
                '(((0 16) 0 5000 ((0 0 1000) (1 1000 1000) (2 2000 1000) (3 2000 0) (4 3000 1000) (5 4000 1000))))
                "a Western word space that ends a subline counts nothing, no ladder reaches it on an overfull line, and the closing bracket stands at 3,000")
  (define (five-member-note [fourth : String]) : JsonObject
    (characters (list "前" "（" "あ" "い" "う" fourth "え" "）" "後") 1000 10000
                #:roles (bracketed-roles 9)
                #:constructs (list (hasheq 'kind "warichu" 'range '(3 24)))))
  (check-equal? (layout-of (five-member-note "お"))
                '(((0 27) 0 7000 ((0 0 1000) (1 1000 1000) (2 2000 1000) (3 3000 1000) (4 4000 1000)
                                  (5 2000 1000) (6 3000 1000) (7 5000 1000) (8 6000 1000))))
                "Five kana place the extra character on the first line.")
  (check-equal? (layout-of (five-member-note "、"))
                '(((0 27) 0 7500 ((0 0 1000) (1 1000 1000) (2 2000 1000) (3 3000 1000) (4 4000 1000)
                                  (5 5000 500) (6 2000 1000) (7 5500 1000) (8 6500 1000))))
                "The comma ends the first line with a half-em body."))

(: marks-of (-> JsonObject (Listof (Listof MarkView))))
(define (marks-of body)
  (define-values (lines notes) (compose (parse-request body)))
  (for/list : (Listof (Listof MarkView)) ([one : line (in-list lines)])
    (for/list : (Listof MarkView) ([each : attached (in-list (line-attachments one))])
      (list (attached-inline each) (extent-inline (attached-size each)) (extent-block (attached-size each))))))

(: ruby-over (-> Natural Natural Natural Positive-Integer JsonObject))
(define (ruby-over start end count unit)
  (hasheq 'kind "ruby" 'range (list start end) 'ruby_kind "mono"
          'annotation (hasheq 'source (make-string count #\に)
                              'size (hasheq 'inline unit 'block unit)
                              'frame "full-em"
                              'clusters
                              (for/list : (Listof Json) ([at : Natural (in-range count)])
                                (hasheq 'range (list (* 3 at) (* 3 (add1 at))) 'advance unit)))
          'runs (list (hasheq 'base (list start end) 'annotation (list 0 (* 3 count))))))

;;; The halves of an em the ruby and emphasis readings state, rounded up as every amount in ems is (docs/decisions/integer-contract-edges.md).
(module+ test
  (check-equal? (layout-of (characters '("・" "日") 1000 10000 #:constructs (list (ruby-over 3 6 4 667))))
                '(((0 6) 0 2834 ((0 0 1000) (1 1000 1834))))
                "half a ruby character of 667 units is 334, so a reading may reach 584 over a middle dot's side and 250 is forced in before 日")
  (check-equal? (marks-of (characters '("日" "日") 999 10000 #:em 999
                                      #:constructs (list (hasheq 'kind "emphasis-dots" 'range '(0 6) 'mark "﹅"))))
                '(((249 500 500) (1248 500 500)))
                "an emphasis mark over a base character of 999 units is 500 units square, centered on it"))
