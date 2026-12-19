#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require typed/rackunit "../tsv.rkt")

(module+ test
  (define simple "# a preamble line\n#\n\nname\tvalue\none\t1\ntwo\t2\n")
  (define file (tsv-parse simple))

  (check-equal? (vector->list (tsv-header file)) '("name" "value"))
  (check-equal? (tsv-row-count file) 2)
  (check-equal? (tsv-column file "value") 1)
  (check-equal? (tsv-field (car (tsv-rows file)) 0) "one")
  (check-equal? (tsv-field-of file (cadr (tsv-rows file)) "value") "2")
  (check-exn exn:fail? (lambda () (tsv-column file "missing")))

  (check-equal? (tsv-row-count (tsv-parse "a\tb\n\n# in the middle\nx\ty\n")) 1)

  (define edges (tsv-parse "a\tb\tc\n\t1\t\n"))
  (check-equal? (vector->list (car (tsv-rows edges))) '("" "1" ""))

  (check-equal? (vector->list (tsv-header (tsv-parse "a\tb\r\n1\t2\r\n"))) '("a" "b"))

  (check-exn exn:fail? (lambda () (tsv-parse "a\tb\tc\n1\t2\n")))
  (check-exn exn:fail? (lambda () (tsv-parse "# nothing but a preamble\n")))

  (check-equal? (tsv-unescape "plain") "plain")
  (check-equal? (tsv-unescape "one\\ntwo") "one\ntwo")
  (check-equal? (tsv-unescape "a\\\\b") "a\\b")
  (check-exn exn:fail? (lambda () (tsv-unescape "a\\tb")) "an escape nothing writes is refused")
  (check-exn exn:fail? (lambda () (tsv-unescape "trailing\\")))

  (define escaped (tsv-parse "a\tb\nx\\ny\tz\n"))
  (check-equal? (tsv-field-of escaped (car (tsv-rows escaped)) "a") "x\ny"))
