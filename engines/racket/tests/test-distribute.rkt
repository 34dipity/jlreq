#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require typed/rackunit "../distribute.rkt")

(module+ test
  (check-equal? (weighted-shares 6 '(2 1 1) '(100 100 100) #f) '(3 2 1)
                "a weighted level leaves an exact first share unchanged")
  (check-equal? (weighted-shares 6 '(2 1 1) '(100 100 100) #t) '(3 1 2)
                "the trailing answer gives the leftover to the other fractional share")
  (check-equal? (weighted-shares 40 '(1 1 2) '(1 100 100) #f) '(1 13 26)
                "a site at its limit is removed before the weighted level is settled")
  (check-equal? (weighted-shares 9223372036854775807
                                 '(2147483647 1)
                                 '(9223372036854775807 9223372036854775807)
                                 #f)
                '(9223372032559808512 4294967295)
                "an exact product wider than i64 is divided before its remainder is assigned")
  (check-equal? (weighted-shares 1 '(0 1 1) '(0 1 1) #f) '(0 1 0)
                "a weight that is not positive receives nothing")
  (check-equal? (positional-shares 2 '(2 1 1) #f) '(2 0 0)
                "phonetic ruby keeps its positional remainder beside an integral share")
  (check-equal? (positional-shares 6442450941 '(2147483647 2147483647 2147483647) #t)
                '(2147483647 2147483647 2147483647)
                "phonetic ruby divides products wider than i64 exactly"))
