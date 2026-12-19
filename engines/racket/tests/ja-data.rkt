#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require "../embed.rkt")

(provide table1 table2 table3 table4 table5 table6)

(define table1 (embed-file "../../../spec/captured/table1.ja.tsv"))
(define table2 (embed-file "../../../spec/captured/table2.ja.tsv"))
(define table3 (embed-file "../../../spec/captured/table3.ja.tsv"))
(define table4 (embed-file "../../../spec/captured/table4.ja.tsv"))
(define table5 (embed-file "../../../spec/captured/table5.ja.tsv"))
(define table6 (embed-file "../../../spec/captured/table6.ja.tsv"))
