#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require typed/rackunit "../classes.rkt" "../model.rkt" "../style.rkt")

(define jlreq (resolve-style "jlreq-2020"))

(: class-of (->* (String Frame) ((Option Role) WritingMode Style) Integer))
(define (class-of text frame [role #f] [writing-mode 'horizontal-tb] [style jlreq])
  (classify (folded-key text) frame writing-mode role style))

(module+ test

  (check-equal? (class-of "(" 'full-em) 1)
  (check-equal? (class-of "(" 'half-em) 1)
  (check-equal? (class-of "(" 'proportional) 27)
  (check-equal? (class-of ")" 'full-em) 2)
  (check-equal? (class-of ")" 'proportional) 27)
  (check-equal? (class-of "," 'half-em) 7)
  (check-equal? (class-of "," 'proportional) 27)

  (check-equal? (class-of "A" 'full-em) 19)
  (check-equal? (class-of "A" 'half-em) 19)
  (check-equal? (class-of "A" 'proportional) 27)
  (check-equal? (class-of "1" 'full-em) 19)
  (check-equal? (class-of "1" 'half-em) 19 "the half em is §3.2.4's fixed width, not §A.24's construct")
  (check-equal? (class-of "1" 'proportional) 27)

  (check-equal? (class-of "!" 'proportional) 4)
  (check-equal? (class-of "#" 'proportional) 12)
  (check-equal? (class-of "%" 'proportional) 13)


  (check-equal? (class-of " " 'full-em) 26)
  (check-equal? (class-of " " 'half-em) 26)
  (check-equal? (class-of " " 'proportional) 26)

  (check-equal? (class-of "‐" 'full-em) 3)
  (check-equal? (class-of "‐" 'half-em) 3)
  (check-equal? (class-of "‐" 'proportional) 27)

  (check-equal? (class-of "\"" 'full-em) 27)
  (check-equal? (class-of "\"" 'half-em) 27)


  (check-equal? (class-of "）" 'full-em) 2 "U+FF09 folds onto U+0029")
  (check-equal? (class-of "（" 'full-em) 1)
  (check-equal? (class-of "　" 'full-em) 14 "U+3000 is cl-14 and not a folded space")


  (check-equal? (class-of "1" 'half-em 'grouped-numeral) 24)
  (check-equal? (class-of "1" 'half-em 'decimal-point) 24)
  (check-equal? (class-of "1" 'half-em 'digit-group-separator) 24)
  (check-equal? (class-of "1" 'half-em 'unit-symbol) 25)
  (check-equal? (class-of "1" 'proportional 'unit-symbol) 25
                "§A.25 spells this frame `proportional`, not `proportionally-spaced`")
  (check-equal? (class-of "/" 'proportional 'unit-symbol) 25
                "the other cl-25 Remarks cell with that spelling is read the same way")
  (check-equal? (class-of "1" 'full-em 'grouped-numeral) 19 "§A.24's cell names the half em")
  (check-equal? (class-of "(" 'full-em 'warichu-bracket) 28)
  (check-equal? (class-of ")" 'full-em 'warichu-bracket) 29)
  (check-equal? (class-of "A" 'full-em 'unit-symbol) 19 "§A.25 lists U+0041 proportional only")
  (check-equal? (class-of "A" 'proportional 'unit-symbol) 25)
  (check-equal? (class-of " " 'full-em 'grouped-numeral) 26 "a quarter em is a width no caller declares")


  (check-equal? (class-of "." 'half-em #f 'horizontal-tb) 6)
  (check-equal? (class-of "." 'full-em #f 'horizontal-tb) 6)
  (check-equal? (class-of "." 'half-em #f 'vertical-rl) 24)
  (check-equal? (class-of "." 'full-em #f 'vertical-rl) 24)
  (check-equal? (class-of "." 'proportional #f 'vertical-rl) 27)
  (check-equal? (class-of "," 'full-em #f 'vertical-rl) 24)
  (check-equal? (class-of "〳" 'full-em #f 'horizontal-tb) 8)
  (check-equal? (class-of "〳" 'full-em #f 'vertical-rl) 8)


  (check-equal? (class-of "\U0001F980" 'full-em) 19)
  (check-equal? (class-of "\U0001F980" 'half-em) 19)
  (check-equal? (class-of "\U0001F980" 'proportional) 27)
  (let ([ideographic (resolve-style (hasheq 'profile "jlreq-2020"
                                            'classification.unlisted_code_point "ideographic"))])
    (check-equal? (class-of "\U0001F980" 'proportional #f 'horizontal-tb ideographic) 19))

  (check-equal? (class-of "↔" 'full-em) 17)
  (let ([highest (resolve-style (hasheq 'profile "jlreq-2020"
                                        'classification.ambiguous_context "highest-class"))])
    (check-equal? (class-of "↔" 'full-em #f 'horizontal-tb highest) 19))

  (let ([by-role (resolve-style (hasheq 'profile "jlreq-2020"
                                        'classification.grouped_numeral_qualification "by-role"))])
    (check-equal? (class-of "1" 'half-em #f 'horizontal-tb by-role) 27
                  "the width admits §A.24 and the caller declared no job")
    (check-equal? (class-of "1" 'half-em 'grouped-numeral 'horizontal-tb by-role) 24)
    (check-equal? (class-of "1" 'full-em #f 'horizontal-tb by-role) 19
                  "the width does not admit §A.24, so the question does not arise"))


  (check-true (unified-ideograph? #x65E5))
  (check-true (unified-ideograph? #xFA0E) "a compatibility ideograph with no decomposition")
  (check-false (unified-ideograph? #xFA10) "one that decomposes is not Unified_Ideograph")
  (check-equal? (script-of #x3042) "Hiragana")
  (check-equal? (script-of #x30A2) "Katakana")
  (check-equal? (script-of #x30FC) #f "the prolonged sound mark is Script=Common")
  (check-equal? (script-of #x30FD) "Katakana")

  (check-true (construct-class? 24))
  (check-true (construct-class? 30))
  (check-false (construct-class? 19))
  (check-false (construct-class? 27)))
