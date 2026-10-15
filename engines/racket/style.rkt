#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/match
         racket/string
         (prefix-in tables: "tables.rkt")
         "json.rkt"
         "tsv.rkt"
         "model.rkt")

(provide Style
         resolve-style
         answer
         answer-is?
         style-questions)


(define-type Style (Immutable-HashTable String String))
(struct exclusion ([when-answer : String] [other : String] [forbidden : String]) #:transparent)
(struct question ([name : String]
                  [permits : (Listof String)]
                  [profiles : (Listof (Pairof String String))]
                  [excludes : (Listof exclusion)])
  #:transparent)

(: profile-columns (Listof (Pairof String String)))
(define profile-columns
  '(("jlreq-2020" . "jlreq")
    ("jis-reading-2020" . "jis_reading")
    ("book-2020" . "book")
    ("magazine-2020" . "magazine")
    ("newspaper-2020" . "newspaper")))

(: words (-> String String (Listof String)))
(define (words text separator)
  (filter (lambda ([piece : String]) (not (string=? piece "")))
          (string-split text separator #:trim? #t)))

(: style-questions (Listof question))
(define style-questions
  (let* ([file tables:questions]
         [name-column (tsv-column file "question")]
         [permits-column (tsv-column file "permits")]
         [excludes-column (tsv-column file "excludes")])
    (for/list ([row (in-list (tsv-rows file))])
      (question (string-trim (tsv-field row name-column))
                (words (tsv-field row permits-column) " ")
                (for/list : (Listof (Pairof String String)) ([pair (in-list profile-columns)])
                  (cons (car pair) (string-trim (tsv-field-of file row (cdr pair)))))
                (for/list : (Listof exclusion)
                  ([rule : String (in-list (words (tsv-field row excludes-column) ";"))])
                  (match (string-split rule "|" #:trim? #f)
                    [(list when-answer other forbidden _) (exclusion when-answer other forbidden)]
                    [_ (fail-input "the Style questions state the exclusion `~a`" rule)]))))))

(: question-index (Immutable-HashTable String question))
(define question-index
  (for/hash : (Immutable-HashTable String question) ([one : question (in-list style-questions)])
    (values (question-name one) one)))

(: question-named (-> String question))
(define (question-named name)
  (or (hash-ref question-index name #f)
      (fail-input "`~a` is not one of the Style questions" name)))


(: default-profile String)
(define default-profile "jlreq-2020")

(: resolve-style (-> StyleInput Style))
(define (resolve-style stated)
  (define-values (profile settings)
    (cond
      [(eq? stated 'jlreq-default) (values default-profile '())]
      [(string? stated)
       (unless (assoc stated profile-columns)
         (fail-input "`~a` is not one of the Style profiles" stated))
       (values stated '())]
      [(json-object? stated)
       (define named : String
         (if (hash-has-key? stated 'profile)
             (let ([value (hash-ref stated 'profile)])
               (unless (string? value)
                 (fail-input "the style names a profile that is not a string"))
               value)
             default-profile))
       (unless (assoc named profile-columns)
         (fail-input "`~a` is not one of the Style profiles" named))
       (values named
               (for/list : (Listof (Pairof String Json))
                 ([(key value) (in-hash stated)] #:unless (eq? key 'profile))
                 (cons (symbol->string key) value)))]
      [else (fail-input "style is neither a profile name nor an object")]))
  (define defaults : Style
    (for/hash : Style ([one : question (in-list style-questions)])
      (define found (assoc profile (question-profiles one)))
      (unless found
        (fail-input "Style question `~a` has no answer for `~a`" (question-name one) profile))
      (values (question-name one) (cdr found))))
  (define answers : Style
    (for/fold ([answers : Style defaults]) ([pair (in-list settings)])
      (define one (question-named (car pair)))
      (define value (cdr pair))
      (unless (string? value)
        (fail-input "the style answers `~a` with something that is not a string" (car pair)))
      (unless (member value (question-permits one))
        (fail-input "the style answers `~a` with `~a`, which the specification does not permit"
                    (car pair)
                    value))
      (hash-set answers (car pair) value)))
  (check-exclusions answers)
  answers)

(: check-exclusions (-> Style Void))
(define (check-exclusions answers)
  (for ([one (in-list style-questions)])
    (define chosen (hash-ref answers (question-name one)))
    (for ([rule (in-list (question-excludes one))])
      (define when-answer (exclusion-when-answer rule))
      (define other (exclusion-other rule))
      (define forbidden (exclusion-forbidden rule))
      (when (and (string=? chosen when-answer)
                 (string=? (hash-ref answers other) forbidden))
        (fail-input "`~a: ~a` excludes `~a: ~a`, and this style holds both"
                    (question-name one)
                    when-answer
                    other
                    forbidden)))))

(: answer (-> Style String String))
(define (answer style name)
  (hash-ref style name (lambda () (fail-input "`~a` is not one of the Style questions" name))))

(: answer-is? (-> Style String String Boolean))
(define (answer-is? style name value)
  (string=? (answer style name) value))
