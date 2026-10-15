#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require "embed.rkt")

(provide appendix-a
         folding
         ideographs
         scripts
         classes
         questions
         table1
         table2
         table3
         table4
         table5
         table6)

(define appendix-a (embed-file "../../spec/derived/appendix-a.tsv"))
(define folding (embed-file "../../spec/derived/folding.tsv"))
(define ideographs (embed-file "../../spec/derived/ideographs.tsv"))
(define scripts (embed-file "../../spec/derived/scripts.tsv"))
(define classes (embed-file "../../spec/derived/classes.tsv"))
(define questions (embed-file "../../spec/derived/questions.tsv"))

(define table1 (embed-file "../../spec/captured/table1.en.tsv"))
(define table2 (embed-file "../../spec/captured/table2.en.tsv"))
(define table3 (embed-file "../../spec/captured/table3.en.tsv"))
(define table4 (embed-file "../../spec/captured/table4.en.tsv"))
(define table5 (embed-file "../../spec/captured/table5.en.tsv"))
(define table6 (embed-file "../../spec/captured/table6.en.tsv"))
