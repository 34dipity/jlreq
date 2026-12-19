#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require typed/rackunit racket/list "../style.rkt")

(module+ test
  (check-equal? (length style-questions) 23)

  (define none (resolve-style 'jlreq-default))
  (check-equal? (answer none "kinsoku.level") "strict")
  (check-equal? (answer none "adjustment.reduction_table") "table-3")
  (check-equal? (answer none "adjustment.remainder") "leading")

  (check-equal? (answer (resolve-style "book-2020") "adjustment.hanging_punctuation") "hanging")
  (check-equal? (answer (resolve-style "newspaper-2020") "kinsoku.level") "very-loose")
  (check-equal? (answer (resolve-style "magazine-2020") "kinsoku.level") "loose")
  (check-equal? (answer (resolve-style "jis-reading-2020") "adjustment.reduction_table") "table-4")
  (check-equal? (answer (resolve-style (hasheq 'profile "book-2020")) "spacing.line_head_opening_bracket")
                "pattern-3")

  (define mixed
    (resolve-style (hasheq 'profile "book-2020" 'adjustment.hanging_punctuation "none")))
  (check-equal? (answer mixed "adjustment.hanging_punctuation") "none")
  (check-equal? (answer mixed "spacing.line_head_opening_bracket") "pattern-3")
  (check-true (answer-is? mixed "kinsoku.level" "strict"))

  (check-equal? (answer (resolve-style (hasheq 'kinsoku.level "very-strict"
                                               'kinsoku.grouped_numeral_before_western "unbreakable"
                                               'kinsoku.relaxation_mechanism "matrix"))
                        "adjustment.reduction_table")
                "table-3")


  (check-exn exn:fail? (lambda () (resolve-style "book-2021")) "a profile that does not exist")
  (check-exn exn:fail?
             (lambda () (resolve-style (hasheq 'kinsoku.level "quite-strict")))
             "an answer the question does not permit")
  (check-exn exn:fail?
             (lambda () (resolve-style (hasheq 'kinsoku.tolerance "3")))
             "a question the specification does not state")
  (check-exn exn:fail?
             (lambda () (resolve-style (hasheq 'kinsoku.level "very-strict")))
             "very-strict against the profile's own breakable grouped numeral")
  (check-exn exn:fail?
             (lambda ()
               (resolve-style (hasheq 'kinsoku.level "very-strict"
                                      'kinsoku.grouped_numeral_before_western "unbreakable")))
             "one half answered and the other still the profile's")
  (check-equal? (answer (resolve-style (hasheq 'kinsoku.level "very-strict"
                                               'kinsoku.grouped_numeral_before_western "unbreakable"
                                               'kinsoku.relaxation_mechanism "matrix"))
                        "kinsoku.level")
                "very-strict")

  (check-exn exn:fail? (lambda () (answer none "kinsoku.tolerance"))))
