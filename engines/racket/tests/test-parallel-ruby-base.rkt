#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit "../json.rkt" "../model.rkt" "../compose.rkt")

(define half-em-reading : JsonObject
  (hasheq 'source "r" 'size (hasheq 'inline 500 'block 500) 'frame "proportional"
          'clusters (list (hasheq 'range '(0 1) 'advance 500))))

(define two-readings : JsonObject
  (hasheq 'source "rr" 'size (hasheq 'inline 500 'block 500) 'frame "proportional"
          'clusters (list (hasheq 'range '(0 1) 'advance 500)
                          (hasheq 'range '(1 2) 'advance 500))))

(: request (-> String JsonObject JsonObject))
(define (request mode ruby)
  (hasheq 'source "ab" 'size (hasheq 'inline 1000 'block 1000) 'frame "proportional"
          'writing_mode mode 'line_extent 10000 'alignment "start"
          'clusters (list (hasheq 'range '(0 1) 'advance 1000)
                          (hasheq 'range '(1 2) 'advance 1000))
          'constructs (list (hasheq 'kind "warichu" 'range '(0 2)) ruby)))

(define fixtures : (Listof (Pairof JsonObject (Listof Integer)))
  (list
   (cons (hasheq 'kind "ruby" 'range '(0 2) 'ruby_kind "group"
                 'annotation half-em-reading
                 'runs (list (hasheq 'base '(0 2) 'annotation '(0 1))))
         '(250))
   (cons (hasheq 'kind "ruby" 'range '(0 1) 'ruby_kind "group"
                 'annotation half-em-reading
                 'runs (list (hasheq 'base '(0 1) 'annotation '(0 1))))
         '(250))
   (cons (hasheq 'kind "ruby" 'range '(0 2) 'ruby_kind "mono"
                 'annotation two-readings
                 'runs (list (hasheq 'base '(0 1) 'annotation '(0 1))
                             (hasheq 'base '(1 2) 'annotation '(1 2))))
         '(250 250))))

(module+ test
  (for* ([mode : String (in-list '("horizontal-tb" "vertical-rl"))]
         [fixture : (Pairof JsonObject (Listof Integer)) (in-list fixtures)])
    (define-values (lines notes) (compose (parse-request (request mode (car fixture)))))
    (check-equal? notes '())
    (check-equal? (map line-inline-extent lines) '(1000)
                  "a short reading does not reserve room its projected base already has")
    (check-equal?
     (for/list : (Listof (Listof Integer)) ([one : line (in-list lines)])
       (map placed-inline (line-clusters one)))
     '((0 0))
     "run-specific readings do not separate the parallel rows")
    (check-equal?
     (for*/list : (Listof Integer)
       ([one : line (in-list lines)] [reading : attached (in-list (line-attachments one))])
       (attached-inline reading))
     (cdr fixture)
     "each reading centers on its own projected base footprint")))
