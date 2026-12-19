#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit "../json.rkt" "../model.rkt" "../compose.rkt")

(define nominal-size : JsonObject (hasheq 'inline 1000 'block 1000))

(: furiwake-request (-> String JsonObject))
(define (furiwake-request mode)
  (hasheq 'source " 日日"
          'size nominal-size
          'frame "full-em"
          'writing_mode mode
          'clusters (list (hasheq 'range '(0 1) 'advance 500 'frame "proportional")
                          (hasheq 'range '(1 4) 'advance 1000)
                          (hasheq 'range '(4 7) 'advance 1000))
          'line_extent 10000
          'alignment "start"
          'constructs (list (hasheq 'kind "furiwake" 'range '(0 4)
                                    'columns 2 'line_gap 0))
          'breaks (list (hasheq 'offset 1 'kind "allowed"))))

(: warichu-request (-> String JsonObject))
(define (warichu-request mode)
  (hasheq 'source "日日"
          'size nominal-size
          'frame "full-em"
          'writing_mode mode
          'clusters (list (hasheq 'range '(0 3) 'advance 1000)
                          (hasheq 'range '(3 6) 'advance 1000))
          'line_extent 10000
          'alignment "start"
          'constructs (list (hasheq 'kind "warichu" 'range '(0 6))
                            (hasheq 'kind "jidori" 'range '(0 6) 'cells 3))))

(: warichu-tab-request (-> String String JsonObject))
(define (warichu-tab-request mode alignment)
  (hasheq 'source "ab\tc"
          'size nominal-size
          'frame "proportional"
          'writing_mode mode
          'clusters (list (hasheq 'range '(0 1) 'advance 1000)
                          (hasheq 'range '(1 2) 'advance 1000)
                          (hasheq 'range '(2 3) 'advance 10)
                          (hasheq 'range '(3 4) 'advance 1000))
          'line_extent 10000
          'alignment "start"
          'constructs
          (list (hasheq 'kind "warichu" 'range '(0 2))
                (hasheq 'kind "ruby" 'range '(0 4) 'ruby_kind "group"
                        'annotation (hasheq 'source "r"
                                            'size (hasheq 'inline 500 'block 500)
                                            'frame "proportional"
                                            'clusters (list (hasheq 'range '(0 1) 'advance 5000)))
                        'runs (list (hasheq 'base '(0 4) 'annotation '(0 1)))))
          'tab_stops (list (hasheq 'position 4000 'alignment alignment))))

(module+ test
  (for ([mode : String (in-list '("horizontal-tb" "vertical-rl"))])
    (define-values (furiwake-lines furiwake-notes)
      (compose (parse-request (furiwake-request mode))))
    (check-equal? furiwake-notes '())
    (check-equal? (map line-inline-extent furiwake-lines) '(2000)
                  "the visible parallel unit retains its natural line charge")
    (check-equal?
     (for/list : (Listof (Listof Integer)) ([one : line (in-list furiwake-lines)])
       (map placed-inline (line-clusters one)))
     '((0 0 1000))
     "a space-like Furiwake head does not collapse the whole unit")
    (check-equal?
     (for/list : (Listof (Listof Natural)) ([one : line (in-list furiwake-lines)])
       (map placed-index (line-clusters one)))
     '((0 1 2)))
    (define-values (warichu-lines warichu-notes)
      (compose (parse-request (warichu-request mode))))
    (check-equal? warichu-notes '())
    (check-equal? (map line-inline-extent warichu-lines) '(3000)
                  "enclosing Jidori keeps its declared three-cell extent")
    (check-equal?
     (for/list : (Listof (Listof Integer)) ([one : line (in-list warichu-lines)])
       (map placed-inline (line-clusters one)))
     '((0 0))
     "enclosing Jidori does not insert space between parallel rows")
    (check-equal?
     (for/list : (Listof (Listof Natural)) ([one : line (in-list warichu-lines)])
       (map placed-index (line-clusters one)))
     '((0 1)))
    (for ([alignment : String (in-list '("start" "end"))])
      (define-values (tab-lines tab-notes)
        (compose (parse-request (warichu-tab-request mode alignment))))
      (check-equal? tab-notes '())
      (check-equal?
       (for/list : (Listof Natural) ([one : line (in-list tab-lines)])
         (length (line-attachments one)))
       '(1)
       "the complete enclosing reading survives absolute tab alignment")
      (for ([one : line (in-list tab-lines)])
        (for ([reading : attached (in-list (line-attachments one))])
          (check-true (<= (line-inline-origin one) (attached-inline reading))
                      "the enclosing reading stays inside the line's leading bound")
          (check-true (<= (+ (attached-inline reading) (attached-advance reading))
                          (+ (line-inline-origin one) (line-inline-extent one)))
                      "the enclosing reading stays inside the line's trailing bound"))))))
