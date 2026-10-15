#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require racket/list racket/match racket/path
         (prefix-in base: racket/base)
         (only-in racket/unsafe/ops unsafe-car unsafe-cdr)
         "frontend.rkt")

(define-type ValueKind (U 'integer 'span 'boolean))
(struct CheckedTerm ([kind : ValueKind] [expression : String]) #:transparent)
(define-type Environment (Listof (Pairof Node CheckedTerm)))
(struct Arithmetic ([path : Path-String] [checked : Node] [predicate : Node]
                    [plus : Node] [minus : Node] [division : Node]) #:transparent)

(: declaration (-> Node Symbol (Pairof Node Node)))
(define (declaration root name)
  (match (functions-in root (list name))
    [(list one) one]
    [_ (refuse "checked arithmetic declaration absent or ambiguous")]))

(: literal-bound (-> Node Integer))
(define (literal-bound node)
  (match (nodes node)
    [(list quote value)
     (unless (builtin? quote #'base:quote) (refuse "checked bound must be a native literal"))
     (define integer (syntax-e value))
     (unless (exact-integer? integer) (refuse "checked bound must be an Integer"))
     integer]
    [_ (refuse "checked bound must be a native literal")]))

(: arithmetic-domain (-> Path-String Arithmetic))
(define (arithmetic-domain path)
  (producer-language path)
  (arithmetic-source-context path)
  (for ([expected '((: i64-max Integer) (: i64-min Integer)
                    (: i64? (-> Integer Boolean)) (: checked (-> Symbol Integer Integer))
                    (: chk+ (-> Integer Integer Integer)) (: chk- (-> Integer Integer Integer))
                    (: div-trunc (-> Integer Integer Integer)))])
    (unless (equal? (filter (lambda ([form : Any])
                             (match form [(list ': name _) (equal? name (cadr expected))] [_ #f]))
                           (source-forms path))
                    (list expected))
      (refuse "checked arithmetic must retain its actual declared input domain")))
  (define root (expanded path))
  (define minimum (declaration root 'i64-min))
  (define maximum (declaration root 'i64-max))
  (define-values (predicate parameters body) (function-parts root 'i64?))
  (match (list parameters (nodes body))
    [(list (list value) (list app comparator low actual high))
     (unless (and (application? app) (builtin? comparator #'base:<=)
                  (builtin? low (car minimum)) (builtin? high (car maximum))
                  (builtin? actual value))
       (refuse "signed admission must use its actual value and bound declarations"))]
    [_ (refuse "signed admission outside checked native fragment")])
  (printf "admission\tdecide ((~a : Int) ≤ value ∧ value ≤ (~a : Int))\n"
          (literal-bound (cdr minimum)) (literal-bound (cdr maximum)))
  (define checked (car (declaration root 'checked)))
  (define-values (plus _plus-parameters _plus-body) (function-parts root 'chk+))
  (define-values (minus _minus-parameters _minus-body) (function-parts root 'chk-))
  (define-values (division division-parameters division-body) (function-parts root 'div-trunc))
  (match (list division-parameters (nodes division-body))
    [(list (list left right) (list app quotient a b))
     (unless (and (application? app) (builtin? quotient #'base:quotient)
                  (builtin? a left) (builtin? b right))
       (refuse "signed division must use its actual quotient operands"))]
    [_ (refuse "signed division outside checked native fragment")])
  (define domain (Arithmetic path checked predicate plus minus division))
  (checked-admission root domain)
  (checked-operation root domain 'chk+)
  (checked-operation root domain 'chk-)
  domain)

(: arithmetic-source-context (-> Path-String Void))
(define (arithmetic-source-context path)
  (for ([form (in-list (source-forms path))])
    (match form
      [(list* (or ': 'provide 'define) _) (void)]
      [_ (refuse "checked arithmetic must retain its closed pure source context")]))
  (define declarations
    (for/list : (Listof Symbol) ([form (in-list (source-forms path))]
                                 #:when (match form [(list* 'define _) #t] [_ #f]))
      (match form
        [(list 'define (? symbol? name) (? exact-integer? _value)) name]
        [(list 'define (list (? symbol? name) parameters ...) bodies ...)
         (unless (and (andmap symbol? parameters) (pair? bodies))
           (refuse "checked arithmetic must retain its closed pure source context"))
         (for ([body (in-list bodies)]) (arithmetic-source-expression body))
         name]
        [_ (refuse "checked arithmetic must retain its closed pure source context")])) )
  (unless (equal? (sort declarations symbol<?)
                  (sort '(i64-max i64-min i64? clamp-i64 sat+ sat- sat* sat-neg sat-abs
                          checked chk+ chk- chk* cost-ceiling bounded+ bounded* i32-max i32-min
                          i32? clamp-i32 i32+ i32- div-trunc rem-trunc div-ceil usub uadd) symbol<?))
    (refuse "checked arithmetic must retain its closed pure source context")))

(: arithmetic-source-expression (-> Any Void))
(define (arithmetic-source-expression expression)
  (match expression
    [(list 'quote (? symbol? _value)) (void)]
    [(list* (? symbol? operator) arguments)
     (unless (memq operator '(if cond else unless <= < > + - * min max abs add1 sub1 quotient remainder
                                 positive? assert exact-nonnegative-integer? exact-positive-integer?
                                 i64? i32? clamp-i64 clamp-i32 checked raise exn:fail format
                                 current-continuation-marks))
       (refuse "checked arithmetic must retain its closed pure source context"))
     (for ([argument (in-list arguments)]) (arithmetic-source-expression argument))]
    [(list* (? list? condition) branches)
     (arithmetic-source-expression condition)
     (for ([branch (in-list branches)]) (arithmetic-source-expression branch))]
    [(or (? symbol?) (? exact-integer?) (? string?) (? boolean?)) (void)]
    [_ (refuse "checked arithmetic must retain its closed pure source context")]))

(: checked-admission (-> Node Arithmetic Void))
(define (checked-admission root domain)
  (match (nodes (cdr (declaration root 'checked)))
    [(list lambda parameters guard returned)
     (unless (builtin? lambda #'base:#%plain-lambda) (refuse "checked native lambda differs"))
     (match (nodes parameters)
       [(list who value)
        (unless (builtin? returned value) (refuse "checked must return its actual admitted result"))
        (match (nodes guard)
          [(list branch condition yes no)
           (unless (builtin? branch #'base:if)
             (refuse "checked admission must keep its native raise-versus-return branches"))
           (define test (admission-condition condition value domain))
           (define admitted
             (cond [(native-void? yes) (check-refusal no who value) test]
                   [(native-void? no) (check-refusal yes who value) (format "(! (~a))" test)]
                   [else (refuse "checked admission must keep its native raise-versus-return branches")]))
           (printf "checked\tif ~a then some value else none\n" admitted)]
          [_ (refuse "checked admission must keep its native raise-versus-return branches")])]
       [_ (refuse "checked diagnostic and result parameters differ")])]
    [_ (refuse "checked native result sequence differs")]))

(: native-void? (-> Node Boolean))
(define (native-void? node)
  (match (syntax->list node)
    [(list app nothing) (and (application? app) (builtin? nothing #'base:void))]
    [_ #f]))

(: admission-condition (-> Node Node Arithmetic String))
(define (admission-condition condition value domain)
  (cond [(quoted? condition #t) "true"] [(quoted? condition #f) "false"]
        [else
         (match (syntax->list condition)
           [(list sequence initial final) #:when (builtin? sequence #'base:begin)
            (unless (or (quoted? initial #t) (quoted? initial #f))
              (refuse "checked condition cannot discard a computed result"))
            (admission-condition final value domain)]
           [(list app predicate actual) #:when (builtin? predicate (Arithmetic-predicate domain))
            (unless (and (application? app) (builtin? predicate (Arithmetic-predicate domain))
                         (builtin? actual value))
              (refuse "checked admission must call its actual signed predicate"))
            "racketI64 value"]
           [(list app negate input)
            (unless (and (application? app) (builtin? negate #'base:not))
              (refuse "checked condition outside native admission fragment"))
            (format "(! (~a))" (admission-condition input value domain))]
           [_ (refuse "checked condition outside native admission fragment")])]))

(: check-refusal (-> Node Node Node Void))
(define (check-refusal node who value)
  (match (nodes node)
    [(list let-values bindings raised)
     (unless (and (builtin? let-values #'base:let-values) (null? (nodes bindings)))
       (refuse "checked refusal native adapter differs"))
     (match (nodes raised)
       [(list app raise exception)
        (unless (and (application? app) (builtin? raise #'base:raise))
          (refuse "checked refusal must raise its actual exception"))
        (match (nodes exception)
          [(list construct constructor message marks)
           (define expected-exception
             (match (syntax->list (expand #'(base:exn:fail "" (base:current-continuation-marks))))
               [(list app actual _message _marks)
                (unless (application? app) (refuse "standard failure constructor exemplar differs"))
                actual]
               [_ (refuse "standard failure constructor exemplar differs")]))
           (unless (and (application? construct) (builtin? constructor expected-exception))
             (refuse "checked refusal must construct its actual failure type"))
           (match (nodes message)
             [(list app format text actual-who actual-value)
              (unless (and (application? app) (builtin? format #'base:format)
                           (quoted? text "~a: ~a is outside the 64 bit range this engine computes in")
                           (builtin? actual-who who) (builtin? actual-value value))
                (refuse "checked refusal must preserve its actual operation and result context"))]
             [_ (refuse "checked diagnostic adapter differs")])
           (match (nodes marks)
             [(list app continuation)
              (unless (and (application? app) (builtin? continuation #'base:current-continuation-marks))
                (refuse "checked refusal must retain its actual continuation"))]
             [_ (refuse "checked refusal continuation adapter differs")])]
          [_ (refuse "checked refusal exception adapter differs")])]
       [_ (refuse "checked refusal must raise its actual exception")])]
    [_ (refuse "checked refusal native adapter differs")]))

(: checked-operation (-> Node Arithmetic Symbol Void))
(define (checked-operation root domain name)
  (define-values (_identity parameters body) (function-parts root name))
  (match (list parameters (nodes body))
    [(list (list left right) (list app checked who result))
     (unless (and (application? app) (builtin? checked (Arithmetic-checked domain)) (quoted? who name))
       (refuse "checked operation must admit its actual result and diagnostic") )
     (match (nodes result)
       [(list app operator a b)
        (unless (and (application? app) (builtin? a left) (builtin? b right))
          (refuse "checked operation must use its actual operands"))
        (define operation
          (cond [(builtin? operator #'base:+) "+"] [(builtin? operator #'base:-) "-"]
                [else (refuse "checked operation outside arithmetic fragment")]))
        (printf "~a\tracketChecked (left ~a right)\n" name operation)]
       [_ (refuse "checked operation outside arithmetic fragment")])]
    [_ (refuse "checked operation must check only its computed result")]))

(: geometry-module (-> Path-String Void))
(define (geometry-module path)
  (match (source-forms path)
    [(list '(require (only-in "arith.rkt" chk+ chk- div-trunc))
           '(provide Span parallel-envelope-step parallel-reading-origin parallel-clearance)
           '(define-type Span (Pairof Integer Integer))
           '(: parallel-envelope-step (-> (Option Span) Integer Natural Span))
           (list 'define '(parallel-envelope-step previous low body) high envelope)
           '(: parallel-reading-origin (-> Span Natural Boolean Integer))
           (list 'define '(parallel-reading-origin body reading leading?) origin)
           '(: parallel-clearance (-> Span Span (Pairof Natural Natural) Span))
           (list 'define '(parallel-clearance unit reading allowed) clearance))
     (for ([expression (in-list (list high envelope origin clearance))])
       (geometry-source-expression expression))]
    [_ (refuse "closed typed parallel geometry module or domain differs")]))

(: geometry-source-expression (-> Any Void))
(define (geometry-source-expression node)
  (match node
    [(or 'previous 'low 'high 'body 'reading 'leading? 'unit 'allowed 0 2) (void)]
    [(list 'define 'high value) (geometry-source-expression value)]
    [(list 'if condition yes no)
     (for ([part (in-list (list condition yes no))]) (geometry-source-expression part))]
    [(list (or 'car 'cdr) value) (geometry-source-expression value)]
    [(list (or 'cons 'min 'max 'chk+ 'chk- 'div-trunc) left right)
     (geometry-source-expression left)
     (geometry-source-expression right)]
    [_ (refuse "parallel geometry source outside checked expression fragment")]))

(: value-expression (-> CheckedTerm ValueKind String))
(define (value-expression value kind)
  (unless (eq? (CheckedTerm-kind value) kind) (refuse "parallel native expression type differs"))
  (CheckedTerm-expression value))

(: geometry-term (-> Node Environment Arithmetic CheckedTerm))
(define (geometry-term node environment domain)
  (cond
    [(identifier? node)
     (match (filter (lambda ([entry : (Pairof Node CheckedTerm)]) (builtin? node (car entry))) environment)
       [(list entry) (cdr entry)]
       [_ (refuse "unbound parallel native identifier")])]
    [else
     (match (nodes node)
       [(list quotation value) #:when (builtin? quotation #'base:quote)
        (define literal (syntax-e value))
        (unless (member literal '(0 2)) (refuse "parallel native literal differs"))
        (CheckedTerm 'integer (format "some (~a : Int)" literal))]
       [(list let-values bindings body) #:when (builtin? let-values #'base:let-values)
        (define-values (name value) (one-binding bindings))
        (define input (geometry-term value environment domain))
        (define variable (format "local~a" (length environment)))
        (define result
          (geometry-term body (cons (cons name (CheckedTerm (CheckedTerm-kind input) (format "some ~a" variable)))
                                    environment) domain))
        (CheckedTerm (CheckedTerm-kind result)
                     (format "(~a).bind (fun ~a => ~a)" (CheckedTerm-expression input) variable
                             (CheckedTerm-expression result)))]
       [(list branch condition yes no) #:when (builtin? branch #'base:if)
        (unless (identifier? condition)
          (refuse "parallel conditional must use its actual bound condition"))
        (define test (geometry-term condition environment domain))
        (define predicate
          (if (eq? (CheckedTerm-kind test) 'span)
              (format "(~a).isSome" (CheckedTerm-expression test))
              (value-expression test 'boolean)))
        (define left (geometry-term yes environment domain))
        (define right (geometry-term no environment domain))
        (unless (eq? (CheckedTerm-kind left) (CheckedTerm-kind right))
          (refuse "parallel native conditional result types differ"))
        (CheckedTerm (CheckedTerm-kind left)
                     (format "if ~a then (~a) else (~a)" predicate (CheckedTerm-expression left)
                             (CheckedTerm-expression right)))]
       [(list app operator argument) #:when (application? app)
        (define part
          (value-expression (geometry-term argument environment domain) 'span))
        (define projection
          (cond [(or (builtin? operator #'base:car) (builtin? operator #'unsafe-car)) "1"]
                [(or (builtin? operator #'base:cdr) (builtin? operator #'unsafe-cdr)) "2"]
                [else (refuse "parallel native projection must use its actual pair accessor")]))
        (CheckedTerm 'integer (format "(~a).map (fun value => value.~a)" part projection))]
       [(list app operator left right) #:when (application? app)
        (geometry-binary operator (geometry-term left environment domain)
                         (geometry-term right environment domain) domain)]
       [_ (refuse "parallel native expression outside checked fragment")])]))

(: geometry-binary (-> Node CheckedTerm CheckedTerm Arithmetic CheckedTerm))
(define (geometry-binary operator left right domain)
  (define a (value-expression left 'integer))
  (define b (value-expression right 'integer))
  (define-values (kind expression)
    (cond
      [(builtin? operator #'base:cons) (values 'span "some (a, b)")]
      [(builtin? operator #'base:min) (values 'integer "some (min a b)")]
      [(builtin? operator #'base:max) (values 'integer "some (max a b)")]
      [(imported? operator (Arithmetic-path domain) 'chk+ "engines/racket/parallel-geometry.rkt")
       (values 'integer "racketCheckedPlus a b")]
      [(imported? operator (Arithmetic-path domain) 'chk- "engines/racket/parallel-geometry.rkt")
       (values 'integer "racketCheckedMinus a b")]
      [(imported? operator (Arithmetic-path domain) 'div-trunc "engines/racket/parallel-geometry.rkt")
       (unless (equal? b "some (2 : Int)") (refuse "parallel signed division must use its actual nonzero two"))
       (values 'integer "some (a.tdiv b)")]
      [else (refuse "parallel native operator binding differs")]))
  (CheckedTerm kind (format "(~a).bind (fun a => (~a).bind (fun b => ~a))" a b expression)))

(: geometry-main (-> Path-String Void))
(define (geometry-main path)
  (geometry-module path)
  (define domain (arithmetic-domain (build-path (or (path-only path) (current-directory)) "arith.rkt")))
  (define root (expanded path))
  (for ([name '(parallel-envelope-step parallel-reading-origin parallel-clearance)])
    (define-values (_identity parameters body) (function-parts root name))
    (match parameters
      [(list first second third)
       (define inputs : (Listof (Listof CheckedTerm))
         (case name
           [(parallel-envelope-step)
            (for/list : (Listof (Listof CheckedTerm))
              ([previous (in-list '("(none : Option (Int × Int))" "some previous"))])
              (list (CheckedTerm 'span previous) (CheckedTerm 'integer "some low")
                    (CheckedTerm 'integer "some body")))]
           [(parallel-reading-origin)
            (list (list (CheckedTerm 'span "some body") (CheckedTerm 'integer "some reading")
                        (CheckedTerm 'boolean "leading")))]
           [else (list (list (CheckedTerm 'span "some unit") (CheckedTerm 'span "some reading")
                            (CheckedTerm 'span "some allowed")))]))
       (for ([input (in-list inputs)] [rank : Natural (in-naturals)])
         (define environment : Environment
           (for/list : Environment ([parameter : Node (in-list parameters)]
                                    [value : CheckedTerm (in-list input)])
             (cons parameter value)))
         (printf "~a.~a\t~a\n" name rank
                 (CheckedTerm-expression (geometry-term body environment domain))))]
      [_ (refuse "parallel native parameter inventory differs")])) )

(module+ main
  (unless (equal? (version) "9.3") (refuse "expected Racket 9.3"))
  (match (vector->list (current-command-line-arguments))
    [(list "leaf" path) (geometry-main path)]
    [_ (refuse "usage: parallel-frontend.rkt leaf SOURCE")]))
