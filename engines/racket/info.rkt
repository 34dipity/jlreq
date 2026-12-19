#lang info
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(define collection "jlreq-engine-racket")
(define pkg-desc "An independent Racket implementation of the jlreq conformance protocol")
(define pkg-authors '("jlreq contributors"))
(define license '(MIT OR Apache-2.0))
(define version "0.1.0")

(define deps '("base" "typed-racket-lib"))
(define build-deps '("compiler-lib" "rackunit-typed"))
