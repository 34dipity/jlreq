#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

;;; Appendix C: whether a line may be broken between two occurrences.
;;;
;;; Table 2 is the base answer, in three values: a blank cell is a break opportunity, `not` is none, and `×` is a combination that does not occur at all — every one of the twenty is a warichu bracket beside something that cannot stand beside it.
;;;
;;; Four of the §C.2 notes qualify a cell rather than restate it, and each is a fact about the two *occurrences* that a class pair cannot carry:
;;;
;;; - note 5, at (cl-08, cl-08): the cell is blank, and the note names five ordered couples that are nonetheless one unit — two em dashes, two horizontal ellipses, two two-dot leaders, and the two kunojiten crossings, upper half then lower half.
;;;   It is an ordered-pair list and is read as one: a mark is not held to a mark the note never pairs it with.
;;;   (§E.2 note 4 asks a different question about the same class — "of different kinds" — and `docs/decisions/inseparable-character-kind.md` answers that one with a partition rather than with this list.)
;;; - note 9, at (cl-24, cl-13): the cell is `not`, and §C.3's `loose` level names PERCENT SIGN as the one member of cl-13 a line may break before.
;;; - note 10, at (cl-24, cl-27): the cell is blank, and `kinsoku.grouped_numeral_before_western` is the question of whether it stays so.
;;; - note 11, at (cl-27, cl-13): the cell is blank, and the note withdraws the opportunity where the Western character "is used as a symbol of a quantity or a European numeral".
;;;   The first is the caller's `quantity-symbol` role; the second is read from the occurrence's own key, because no caller declares it (`docs/decisions/european-numeral-by-code-point.md`).
;;;
;;; §C.3's four levels grade the prohibitions rather than restating Table 2, as `docs/decisions/line-break-relaxation-reach.md` reads them.
;;; Six boundaries are outside the grading entirely: no level breaks a line after an opening bracket (cl-01) or a warichu's opening bracket (cl-28), or before a closing bracket (cl-02), a warichu's closing bracket (cl-29), a full stop (cl-06) or a comma (cl-07).
;;; The section states the four ordinary ones in its own opening paragraph, and §3.1.8 and §3.1.7 state the warichu's two in the sentences that state cl-01's and cl-02's.
;;;
;;; Each level relaxes what its list names and nothing else, on either side of the boundary, whatever stands on the other side — a class a construct gives its characters included.
;;; An entry that names a character reaches it only where it has, on the line, the class the entry names it in, as the Japanese text names each: the middle dot of cl-05, the two leaders of cl-08, the iteration mark of cl-09 and the percent sign of cl-13.
;;; A character a construct or a declared role has put in another class is not reached, and a Wide or Narrow form is the character its folded key names.
;;; `very-loose`, the newspaper level, lists nine classes, and they are not every `not` cell of Table 2 the common prohibitions leave: two different grouped numerals, two different unit symbols, a unit symbol beside a Western character, and a Western character before a grouped numeral or another Western character stay together at every level.
;;; Its "inseparable characters (cl-08) of the same kind" is `spacing.inseparable_kind`'s kind between two cl-08 characters, and two occurrences of one character are relaxed there whatever their class, which is the product's answer and no sentence's: the two clusters hold the same text, code point for code point, with nothing folded and nothing normalized.
;;;
;;; `loose` and `strict` are where the two mechanisms `kinsoku.relaxation_mechanism` names come apart, and the difference is visible:
;;;
;;; - `reclassify` (§B.2 notes 14 through 16, §C.2 notes 1 through 3): a prolonged sound mark *becomes* katakana, a small kana becomes hiragana or katakana by its own script, and the ideographic iteration mark becomes an ideograph — and Table 2 is then asked at the new coordinate on both sides of the character, which is the whole of what the level's entry for it does.
;;;   A prefixed abbreviation before a prolonged sound mark is still unbreakable under this mechanism, because (cl-12, cl-16) is `not` for a reason that has nothing to do with the sound mark.
;;; - `matrix`: the prohibition is lifted at the boundary on either side of the character and the class is left alone, so the same pair does break.
;;;
;;; The iteration mark is the one of the three §C.3 relaxes and a Style question also governs: `kinsoku.iteration_mark_at_line_head` publishes §B.2 note 14's own three ways, and its default answer — `prohibited`, "follow the principle by applying some sort of line adjustment" — is what keeps a strict line from breaking before 々 even though §C.3's `strict` level names it.
;;; At `very-loose` the mark is relaxed as a member of cl-09, the class that level's list names, whatever either question answers.

(require racket/match
         (prefix-in tables: "tables.rkt")
         "classes.rkt"
         "spacing.rkt"
         "style.rkt"
         "model.rkt")

(provide breakable?
         kinsoku-level
         european-numeral?
         quantity-or-numeral?
         reclassified
         inseparable-kind
         single-key)

(: table2 tables:matrix)
(define table2 (tables:matrix-of 2))

(: kinsoku-level (-> Style Integer))
(define (kinsoku-level style)
  (define chosen (answer style "kinsoku.level"))
  (cond
    [(string=? chosen "very-loose") 1]
    [(string=? chosen "loose") 2]
    [(string=? chosen "strict") 3]
    [else 4]))

(: ideographic-iteration-mark Integer)
(define ideographic-iteration-mark #x3005)
(: percent-sign Integer)
(define percent-sign #x0025)
(: katakana-middle-dot Integer)
(define katakana-middle-dot #x30FB)
(: horizontal-ellipsis Integer)
(define horizontal-ellipsis #x2026)
(: two-dot-leader Integer)
(define two-dot-leader #x2025)
(: em-dash Integer)
(define em-dash #x2014)
(: kana-repeat-upper Integer)
(define kana-repeat-upper #x3033)
(: kana-repeat-voiced-upper Integer)
(define kana-repeat-voiced-upper #x3034)
(: kana-repeat-lower Integer)
(define kana-repeat-lower #x3035)

(: occurrence-key (-> paragraph item (Listof Integer)))
(define (occurrence-key para one)
  (folded-key (source-slice (paragraph-source para) (item-start one) (item-end one))))

(: single-key (-> paragraph item (Option Integer)))
(define (single-key para one)
  (match (occurrence-key para one)
    [(list scalar) scalar]
    [_ #f]))

(: european-numeral? (-> (Option Integer) Boolean))
(define (european-numeral? scalar)
  (and scalar (<= #x0030 scalar #x0039) #t))

(: quantity-or-numeral? (-> paragraph item Boolean))
(define (quantity-or-numeral? para one)
  (or (eq? (item-role one) 'quantity-symbol)
      (european-numeral? (single-key para one))))

(: indivisible-couple? (-> (Option Integer) (Option Integer) Boolean))
(define (indivisible-couple? before after)
  (and before
       after
       (or (and (= before em-dash) (= after em-dash))
           (and (= before horizontal-ellipsis) (= after horizontal-ellipsis))
           (and (= before two-dot-leader) (= after two-dot-leader))
           (and (= before kana-repeat-upper) (= after kana-repeat-lower))
           (and (= before kana-repeat-voiced-upper) (= after kana-repeat-lower)))))

(: inseparable-kind (-> Style (Option Integer) (U 'kunojiten Integer False)))
(define (inseparable-kind style scalar)
  (cond
    [(not scalar) #f]
    [(and (answer-is? style "spacing.inseparable_kind" "mark-family")
          (memv scalar (list kana-repeat-upper kana-repeat-voiced-upper kana-repeat-lower)))
     'kunojiten]
    [else scalar]))


;;; The class Table 2 is asked at for an occurrence once §C.3's level has let it start a line, which is a change of *class* and not of one boundary's answer: §B.2 notes 15 and 16 say the character "shall be treated as part of" the other class.
;;;
;;; At every level but `very-strict`, U+3005 that is an iteration mark (cl-09) on the line is asked as an ideograph (cl-19) wherever `kinsoku.iteration_mark_at_line_head` does not answer `prohibited`, under either answer to `kinsoku.relaxation_mechanism`.
;;; §C.2 note 1 reaches the occurrences the §C.3 entry it restates reaches, and that entry names the iteration mark of cl-09 (`docs/decisions/line-break-relaxation-reach.md`), so a 々 a construct has given the class of a reference mark or of an ornamented or ruby character complex keeps that class.
;;; Under `reclassify` a prolonged sound mark (cl-10) is asked as katakana (cl-16), and a small kana (cl-11) as hiragana (cl-15) or katakana (cl-16) by its own script; under `matrix` both keep their class, and the level relaxes the boundaries beside them instead.
;;; The change is Table 2's alone, because every other table is read at the class the character has.
(: reclassified (-> paragraph Style item Integer Integer))
(define (reclassified para style one value)
  (cond
    [(>= (kinsoku-level style) 4) value]
    [(and (= value 9)
          (eqv? (single-key para one) ideographic-iteration-mark)
          (iteration-mark-may-lead? style))
     19]
    [(matrix? style) value]
    [(= value 10) 16]
    [(= value 11)
     (define script (let ([key (single-key para one)]) (and key (script-of key))))
     (cond
       [(equal? script "Hiragana") 15]
       [(equal? script "Katakana") 16]
       [else value])]
    [else value]))


;;; Whether the boundary is one of the six §C.3 holds at every level: after an opening bracket (cl-01) or a warichu's opening bracket (cl-28), or before a closing bracket (cl-02), a warichu's closing bracket (cl-29), a full stop (cl-06) or a comma (cl-07).
;;;
;;; The classes are the ones the two characters have on the line, before any reclassification, and no level's list reaches these boundaries from the other side: a hyphen after `（` at `loose`, a question mark before a warichu's `）` at `very-loose`, and two identical brackets across a warichu's opening edge stay together.
;;; A warichu's brackets are brackets, which §3.4.2 introduces as the brackets that enclose the note, and §3.1.8's line-end and §3.1.7's line-head prohibitions state them in the sentences that state cl-01's and cl-02's.
(: common-prohibition? (-> Integer Integer Boolean))
(define (common-prohibition? before-class after-class)
  (or (= before-class 1)
      (= before-class 28)
      (= after-class 2)
      (= after-class 29)
      (= after-class 6)
      (= after-class 7)))

;;; Whether the style takes §C.3's own sentence, "breaking a line is allowed before or after the following character classes", for the three entries §C.2 notes 1 to 3 restate, rather than the notes' reclassification.
(: matrix? (-> Style Boolean))
(define (matrix? style)
  (not (answer-is? style "kinsoku.relaxation_mechanism" "reclassify")))

;;; Whether U+3005 may begin a line at all, which `kinsoku.iteration_mark_at_line_head` decides before `loose` or `strict` is asked whether its entry for the mark relaxes anything.
(: iteration-mark-may-lead? (-> Style Boolean))
(define (iteration-mark-may-lead? style)
  (not (answer-is? style "kinsoku.iteration_mark_at_line_head" "prohibited")))

;;; Whether either side of the boundary is of one of the classes `values` names.
(: either-class? (-> Integer Integer (Listof Integer) Boolean))
(define (either-class? before-class after-class values)
  (or (and (memv before-class values) #t) (and (memv after-class values) #t)))

;;; Whether either side of the boundary is one of the code points `values` names, by its folded key, and stands on the line in `class`, the class the entry names it in.
(: either-member?
   (-> Integer Integer (Option Integer) (Option Integer) Integer (Listof Integer) Boolean))
(define (either-member? before-class after-class before-key after-key class values)
  (or (and (= before-class class) (memv before-key values) #t)
      (and (= after-class class) (memv after-key values) #t)))

;;; The three entries of `loose` and `strict` that §C.2 notes 1 to 3 restate — U+3005 where it is cl-09, a prolonged sound mark (cl-10) and a small kana (cl-11) — relaxed on their own account under `matrix` alone.
;;;
;;; Under `reclassify` each entry is its note and nothing more: `reclassified` gives the character the class the note names, Table 2 is asked at that class on both sides of it, and no boundary is relaxed on the character's account.
;;; U+3005 is relaxed under neither answer where `kinsoku.iteration_mark_at_line_head` answers `prohibited`, which is §B.2 note 14's first way and the more specific statement.
(: line-head-entry?
   (-> Style Integer Integer (Option Integer) (Option Integer) Boolean))
(define (line-head-entry? style before-class after-class before-key after-key)
  (and (matrix? style)
       (or (either-class? before-class after-class '(10 11))
           (and (iteration-mark-may-lead? style)
                (either-member? before-class after-class before-key after-key
                                9 (list ideographic-iteration-mark))))))

;;; `very-loose`'s "inseparable characters (cl-08) of the same kind", the kind `spacing.inseparable_kind` answers, so U+3033 before U+3035 is two kinds under `member` and stays one unit by §C.2 note 5.
(: same-kind-inseparable?
   (-> Style Integer Integer (Option Integer) (Option Integer) Boolean))
(define (same-kind-inseparable? style before-class after-class before-key after-key)
  (and (= before-class 8)
       (= after-class 8)
       (let ([kind (inseparable-kind style before-key)])
         (and kind (eqv? kind (inseparable-kind style after-key))))))

;;; Whether the two occurrences are one character: the two clusters hold the same text, code point for code point and whole, whatever class either has.
;;;
;;; `very-loose` relaxes the boundary between them: an identical character is certainly its own kind, which is the product's answer to how far "of the same kind" reaches and a reading no sentence of §C.3 states (`docs/decisions/line-break-relaxation-reach.md`).
;;; The text is compared as the caller supplied it, not by the folded key the classification reads, so a fullwidth form beside its Latin counterpart is two characters, and nothing is normalized.
;;; Two different characters of a class the level does not list — two grouped numerals, two unit symbols, two Western characters — are not relaxed by it.
(: same-character? (-> paragraph item item Boolean))
(define (same-character? para before after)
  (define source (paragraph-source para))
  (string=? (source-slice source (item-start before) (item-end before))
            (source-slice source (item-start after) (item-end after))))

;;; Whether §C.3's level lifts Table 2's prohibition at this boundary: what the level's list names, on either side, and nothing else.
;;;
;;; The classes asked are the ones the characters have on the line, a class a construct gives them included — a reference mark (cl-20), an ornamented or ruby character complex (cl-21 to cl-23), and a warichu's brackets at the note's outer edges — and the class on the other side of the boundary is never consulted.
;;; The common prohibitions are asked before this, so nothing here reaches them.
;;;
;;; - `very-loose`: a cl-03, cl-04, cl-05, cl-09, cl-12 or cl-13 on either side, U+3005 among the cl-09 characters whatever either iteration-mark question answers; a cl-10 or cl-11 on either side under `matrix`; two cl-08 characters of the same kind; and two occurrences of one character.
;;; - `loose`: a cl-03 on either side; U+30FB where it is cl-05, and PERCENT SIGN where it is cl-13, each with its Wide or Narrow form folded onto it, on either side; two HORIZONTAL ELLIPSIS or two TWO DOT LEADER of cl-08 in a row; and the three entries §C.2 notes 1 to 3 restate.
;;; - `strict`: those three entries alone.
;;; - `very-strict`: nothing.
(: relaxed? (-> paragraph Style item item Boolean))
(define (relaxed? para style before after)
  (define before-class (item-class before))
  (define after-class (item-class after))
  (define before-key (single-key para before))
  (define after-key (single-key para after))
  (case (kinsoku-level style)
    [(1)
     (or (either-class? before-class after-class '(3 4 5 9 12 13))
         (and (matrix? style) (either-class? before-class after-class '(10 11)))
         (same-kind-inseparable? style before-class after-class before-key after-key)
         (same-character? para before after))]
    [(2)
     (or (either-class? before-class after-class '(3))
         (either-member? before-class after-class before-key after-key 5 (list katakana-middle-dot))
         (either-member? before-class after-class before-key after-key 13 (list percent-sign))
         (and (= before-class 8)
              (= after-class 8)
              (or (and (eqv? before-key horizontal-ellipsis) (eqv? after-key horizontal-ellipsis))
                  (and (eqv? before-key two-dot-leader) (eqv? after-key two-dot-leader))))
         (line-head-entry? style before-class after-class before-key after-key))]
    [(3) (line-head-entry? style before-class after-class before-key after-key)]
    [else #f]))


(: in-formula? (-> item Boolean))
(define (in-formula? one)
  (let ([found (item-structure one)])
    (formula-context? found)))

;;; Whether a line may end between these two occurrences: Table 2 and the §C.2 notes that qualify a cell, asked at the class `reclassified` gives each character, and failing that §C.3's level, which never reaches the six common prohibitions.
;;;
;;; §B.2 notes 14 through 16 name the reclassification and Appendix C is where it is observable.
;;; Tables 1, 3, 4 and 5 state the same cell for cl-09, cl-10 and cl-11 as for cl-19, cl-16 and cl-15 at every coordinate a line without a warichu bracket can reach, and Table 6 states a different one at eight — and the reference engines answer Table 6 at the class the character *has*, not the class §C.3 let it start a line as.
;;; So the change of class is Table 2's, which is the table the three notes are about: the mark may begin a line, and what may then stand before it is what may stand before a katakana.
(: breakable? (-> paragraph Style item item Boolean))
(define (breakable? para style before after)
  (define before-class (reclassified para style before (item-class before)))
  (define after-class (reclassified para style after (item-class after)))
  (define before-key (single-key para before))
  (define after-key (single-key para after))
  (define cell (tables:cell-at table2 before-class after-class))
  (define base
    (cond
      [(or (in-formula? before) (in-formula? after))
       (and (or (memv before-class '(17 18)) (memv after-class '(17 18))) #t)]
      [(and (= before-class 8) (= after-class 8)) (not (indivisible-couple? before-key after-key))]
      [(and (= before-class 27) (= after-class 13))
       (not (or (eq? (item-role before) 'quantity-symbol) (european-numeral? before-key)))]
      [(and (= before-class 24) (= after-class 27))
       (answer-is? style "kinsoku.grouped_numeral_before_western" "breakable")]
      [(eq? cell 'blank) #t]
      [else #f]))
  (and (not (common-prohibition? (item-class before) (item-class after)))
       (or base (relaxed? para style before after))))
