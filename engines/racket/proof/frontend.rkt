#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require racket/list racket/match racket/path (prefix-in base: racket/base)
         (only-in racket/vector vector-copy)
         (only-in racket/unsafe/ops unsafe-struct-ref unsafe-vector-ref unsafe-car unsafe-cdr
                  unsafe-string-length unsafe-fx+))

(provide Node Definitions source-forms source-function producer-language expanded
         functions-in function-parts builtin? imported? application? nodes quoted?
         one-binding refuse)

(define-type Term (U String Boolean Symbol))
(define-type Node (Syntaxof Any))
(define-type Environment (Listof (Pairof Node Term)))
(define-type Definitions (Listof (Pairof Node Node)))
(define-type BindingGroups (Listof (Pairof (Listof Node) Node)))
(define-type Shape (Rec Shape (U Symbol Boolean Integer Char (Listof Shape))))
(define-type ShapeEnvironment (Listof (Pairof Node Shape)))
(struct CharacterInteger ([expression : String]) #:transparent)
(struct CharacterBoolean ([expression : (U Boolean String)]) #:transparent)
(struct CharacterExposure ([expression : String]) #:transparent)
(define-type CharacterTerm (U CharacterInteger CharacterBoolean CharacterExposure))
(define-type CharacterEnvironment (Listof (Pairof Node CharacterTerm)))
(struct Findings ([definitions : Definitions]
                  [calls : (Listof (Listof Node))]
                  [references : Natural]
                  [groups : BindingGroups]) #:transparent)
(struct RecordLayout ([source : Path-String] [name : Symbol] [fields : (Listof Symbol)]) #:transparent)

(define cluster-layout
  (RecordLayout "engines/racket/model.rkt" 'cluster '(start end advance size frame role)))
(define shaped-layout
  (RecordLayout "engines/racket/model.rkt" 'shaped-value '(source size frame clusters)))
(define annotation-payload-layout
  (RecordLayout "engines/racket/model.rkt" 'annotation-payload '(annotation subscript?)))
(define paragraph-layout
  (RecordLayout "engines/racket/model.rkt" 'paragraph
                '(source size frame clusters line-extent breaks constructs tab-stops first-line-indent
                         alignment widow-minimum writing-mode style)))
(define annotation-layout
  (RecordLayout "engines/racket/ruby.rkt" 'annotation '(start end advance size class orientation)))
(define base-layout
  (RecordLayout "engines/racket/ruby.rkt" 'base '(index start advance leading-class trailing-class)))
(define ornament-piece-layout
  (RecordLayout "engines/racket/ornament.rkt" 'ornament-piece '(start end advance size transform)))
(define attachment-layout
  (RecordLayout "engines/racket/spacing.rkt" 'attachment
                '(construct anchor span whole offset start end advance size transform symbol)))
(define attached-layout
  (RecordLayout "engines/racket/compose.rkt" 'attached
                '(construct start end inline block advance size writing-mode transform symbol)))
(define item-layout
  (RecordLayout "engines/racket/spacing.rkt" 'item
                '(index start end advance size frame role class transform kind members complex
                        separation tail held-before held-after attachments structure trailing)))
(define ruby-layout
  (RecordLayout "engines/racket/ruby.rkt" 'ruby '(index kind start end em runs)))
(define ornament-layout
  (RecordLayout "engines/racket/ornament.rkt" 'ornament '(index kind start end mark annotation)))
(define ruby-mark-layout
  (RecordLayout "engines/racket/compose.rkt" 'ruby-mark '(construct part)))
(define group-layout
  (RecordLayout "engines/racket/spacing.rkt" 'group '(kind index part)))
(define construct-layout
  (RecordLayout "engines/racket/model.rkt" 'construct '(kind start end payload)))
(define line-layout
  (RecordLayout "engines/racket/compose.rkt" 'line
                '(start end inline-origin block-origin inline-extent block-extent clusters attachments trims)))
(define tab-stop-layout
  (RecordLayout "engines/racket/model.rkt" 'tab-stop '(position alignment character)))
(define tab-span-layout
  (RecordLayout "engines/racket/tabs.rkt" 'tab-span '(advance text)))
(define jidori-floor-layout
  (RecordLayout "engines/racket/compose.rkt" 'jidori-floor '(low high extent tab)))

(: refuse (-> String Nothing))

(define (refuse message) (error 'reference-tab-proof "~a" message))

(: source-expression (-> Any Void))
(define (source-expression expression)
  (match expression
    [(or 'required 'gap 0 1 2 3) (void)]
    [(list (or '+ '- '* 'min 'max) left right)
     (source-expression left)
     (source-expression right)]
    [(list 'add1 value) (source-expression value)]
    [_ (refuse "source expression outside reservation fragment")]))

(: source-body (-> Any Void))
(define (source-body body)
  (match body
    [(list 'if (list (or '<= '<) 'required 'gap) 0
           (list 'case 'exposure branches ...))
     (define cases
       (for/list : (Listof Symbol) ([branch (in-list branches)])
         (match branch
           [(list (list name) expression)
            (source-expression expression)
            (unless (symbol? name) (refuse "case tag must be a symbol"))
            name]
           [_ (refuse "case syntax differs")])))
     (unless (equal? (sort cases symbol<?) '(half-even half-odd unaffected whole))
       (refuse "case domain differs"))]
    [_ (refuse "reservation source branching differs")]))

(: module-shape (-> Path-String Void))
(define (module-shape path)
  (call-with-input-file path
    (lambda ([port : Input-Port])
      (unless (equal? (read-line port) "#lang typed/racket/base")
        (refuse "production reader differs"))
      (define forms
        (parameterize ([read-accept-reader #f] [read-accept-lang #f])
          (let loop : (Listof Any) ()
            (define form (read-syntax path port))
            (if (eof-object? form) '() (cons (syntax->datum form) (loop))))))
      (match forms
        [(list '(provide Exposure reservation)
               '(define-type Exposure (U 'unaffected 'whole 'half-even 'half-odd))
               '(: reservation (-> Natural Natural Exposure Natural))
               (list 'define '(reservation required gap exposure) body)) (source-body body)]
        [_ (refuse "closed typed production module or domain differs")]))))

(: source-forms (-> Path-String (Listof Any)))
(define (source-forms path)
  (map syntax->datum (source-nodes path)))

(: source-nodes (-> Path-String (Listof Node)))
(define (source-nodes path)
  (call-with-input-file path
    (lambda ([port : Input-Port])
      (unless (equal? (read-line port) "#lang typed/racket/base")
        (refuse "production reader differs"))
      (parameterize ([read-accept-reader #f] [read-accept-lang #f])
        (let loop : (Listof Node) ()
          (define form (read-syntax (path->complete-path path) port))
          (if (eof-object? form) '() (cons form (loop))))))))

(: ruby-source-expression (-> Any Void))
(define (ruby-source-expression expression)
  (match expression
    [(or 'before 'after 'writing-mode 'frame 24 27 28) (void)]
    [(list 'quote (or 'vertical-rl 'proportional 'rotate-clockwise 'identity)) (void)]
    [(list (or '= 'eq? 'and 'or) left right)
     (ruby-source-expression left)
     (ruby-source-expression right)]
    [(list 'if condition yes no)
     (ruby-source-expression condition)
     (ruby-source-expression yes)
     (ruby-source-expression no)]
    [_ (refuse "source expression outside ruby fragment")]))

(: ruby-module-shape (-> Path-String Void))
(define (ruby-module-shape path)
  (match (source-forms path)
    [(list '(require "model.rkt")
           '(provide ruby-solid-boundary annotation-transform)
           '(: ruby-solid-boundary (-> Integer Integer Boolean))
           (list 'define '(ruby-solid-boundary before after) solid)
           '(: annotation-transform (-> WritingMode Frame (U 'identity 'rotate-clockwise)))
           (list 'define '(annotation-transform writing-mode frame) orientation))
     (ruby-source-expression solid)
     (ruby-source-expression orientation)]
    [_ (refuse "closed typed ruby module or domain differs")])
  (define model (source-forms (build-path (or (path-only path) (current-directory)) "model.rkt")))
  (for ([expected (in-list '((define-type Frame (U 'full-em 'proportional 'half-em))
                             (define-type WritingMode (U 'horizontal-tb 'vertical-rl))))])
    (define name (cadr expected))
    (define actual
      (filter (lambda ([form : Any])
                (match form [(list 'define-type identifier _) (equal? identifier name)] [_ #f])) model))
    (unless (equal? actual (list expected)) (refuse "ruby model constructor domain differs"))))

(: character-source-expression (-> Any Void))
(define (character-source-expression expression)
  (match expression
    [(or 'found 'whole 'high 0 #f) (void)]
    [(list 'quote (or 'unaffected 'whole)) (void)]
    [(list (or '< '<= 'and) left right)
     (character-source-expression left)
     (character-source-expression right)]
    [(list 'if condition yes no)
     (character-source-expression condition)
     (character-source-expression yes)
     (character-source-expression no)]
    [_ (refuse "source expression outside character option fragment")]))

(: character-module-shape (-> Path-String Void))
(define (character-module-shape path)
  (match (source-forms path)
    [(list '(require "jidori-tabs.rkt")
           '(provide character-tab-offset character-tab-exposure)
           '(: character-tab-offset (-> (Option Integer) Integer Integer))
           (list 'define '(character-tab-offset found whole) offset)
           '(: character-tab-exposure (-> (Option Natural) Natural Exposure))
           (list 'define '(character-tab-exposure found high) exposure))
     (character-source-expression offset)
     (character-source-expression exposure)]
    [_ (refuse "closed typed character option module or domain differs")])
  (module-shape (build-path (or (path-only path) (current-directory)) "jidori-tabs.rkt")))

(: character-value (-> CharacterTerm String))
(define (character-value value)
  (match value
    [(CharacterInteger expression) expression]
    [(CharacterExposure expression) expression]
    [_ (refuse "character result has a Boolean type")]))

(: character-truth (-> CharacterTerm (U Boolean String)))
(define (character-truth value)
  (match value
    [(CharacterBoolean expression) expression]
    [(CharacterInteger _) #t]
    [_ (refuse "character condition has an exposure type")]))

(: character-branch (-> String CharacterTerm CharacterTerm CharacterTerm))
(define (character-branch condition yes no)
  (cond [(and (CharacterBoolean? yes) (CharacterBoolean? no))
         (CharacterBoolean (format "(if ~a then ~a else ~a)" condition
                                   (character-proposition yes) (character-proposition no)))]
        [(and (CharacterInteger? yes) (CharacterInteger? no))
         (CharacterInteger (format "(if ~a then ~a else ~a)" condition
                                   (character-value yes) (character-value no)))]
        [(and (CharacterExposure? yes) (CharacterExposure? no))
         (CharacterExposure (format "(if ~a then ~a else ~a)" condition
                                    (character-value yes) (character-value no)))]
        [else (refuse "character branch result types differ")]))

(: character-proposition (-> CharacterBoolean String))
(define (character-proposition value)
  (define expression (CharacterBoolean-expression value))
  (cond [(eq? expression #t) "True"] [(eq? expression #f) "False"] [else expression]))

(: character-boolean-value (-> CharacterTerm String))
(define (character-boolean-value value)
  (unless (CharacterBoolean? value) (refuse "annotation decision must have a Boolean result"))
  (define expression (CharacterBoolean-expression value))
  (cond [(eq? expression #t) "true"] [(eq? expression #f) "false"]
        [else (format "decide (~a)" expression)]))

(: character-term (-> Node CharacterEnvironment CharacterTerm))
(define (character-term node environment)
  (cond
    [(identifier? node)
     (define matches (filter (lambda ([entry : (Pairof Node CharacterTerm)])
                               (builtin? node (car entry))) environment))
     (match matches [(list entry) (cdr entry)] [_ (refuse "unbound character option identifier")])]
    [else
     (match (nodes node)
       [(list head value) #:when (builtin? head #'base:quote)
        (match (syntax-e value)
          [0 (CharacterInteger "0")]
          [#f (CharacterBoolean #f)]
          [#t (CharacterBoolean #t)]
          ['unaffected (CharacterExposure "Exposure.unaffected")]
          ['whole (CharacterExposure "Exposure.whole")]
          [_ (refuse "unsupported character option literal")])]
       [(list head condition yes no) #:when (builtin? head #'base:if)
        (define test (character-truth (character-term condition environment)))
        (cond [(eq? test #t) (character-term yes environment)]
              [(eq? test #f) (character-term no environment)]
              [else (character-branch test (character-term yes environment) (character-term no environment))])]
       [(list head bindings body) #:when (builtin? head #'base:let-values)
        (cond [(null? (nodes bindings)) (character-term body environment)]
              [else
               (define-values (name value) (one-binding bindings))
               (character-term body (cons (cons name (character-term value environment)) environment))])]
       [(list app operator value) #:when (application? app)
        (unless (builtin? operator #'base:not) (refuse "unresolved character Boolean operator"))
        (define test (character-truth (character-term value environment)))
        (CharacterBoolean
         (cond [(eq? test #t) #f] [(eq? test #f) #t] [else (format "¬ (~a)" test)]))]
       [(list app operator left right) #:when (application? app)
        (define a (character-term left environment))
        (define b (character-term right environment))
        (unless (and (CharacterInteger? a) (CharacterInteger? b))
          (refuse "character comparison requires actual integers"))
        (define relation
          (cond [(builtin? operator #'base:<) "<"] [(builtin? operator #'base:<=) "≤"]
                [(builtin? operator #'base:>) ">"]
                [else (refuse "unresolved character comparison")]))
        (CharacterBoolean (format "~a ~a ~a" (CharacterInteger-expression a) relation
                                  (CharacterInteger-expression b)))]
       [_ (refuse "native expression outside character option fragment")])]))

(: character-main (-> Path-String Void))
(define (character-main path)
  (character-module-shape path)
  (define root-node (expanded path))
  (for ([entry : (List Symbol String) (in-list '((character-tab-offset "whole")
                                                (character-tab-exposure "high")))])
    (define name (car entry))
    (define-values (_identity parameters body) (function-parts root-node name))
    (match parameters
      [(list found fallback)
       (for ([kind '(none some)])
         (define input : CharacterTerm
           (if (eq? kind 'none) (CharacterBoolean #f) (CharacterInteger "_found")))
         (printf "~a.~a\t~a\n" name kind
                 (character-value
                  (character-term body (list (cons found input)
                                             (cons fallback (CharacterInteger (format "_~a" (cadr entry)))))))))]
      [_ (refuse "character option parameter inventory differs")])))

(: annotation-source-expression (-> Any Void))
(define (annotation-source-expression expression)
  (match expression
    [(or 'tcy? 'previous 'candidate 'writing-mode 'kind #f #t) (void)]
    [(list 'quote (or 'horizontal-tb 'vertical-rl 'ruby 'tate-chu-yoko 'warichu 'formula
                     'emphasis-dots 'furiwake 'jidori 'reference-mark 'script)) (void)]
    [(list 'not value) (annotation-source-expression value)]
    [(list (or '< '<= '> 'eq? 'and 'or) left right)
     (annotation-source-expression left)
     (annotation-source-expression right)]
    [(list 'if condition yes no)
     (annotation-source-expression condition)
     (annotation-source-expression yes)
     (annotation-source-expression no)]
    [_ (refuse "source expression outside annotation decision fragment")]))

(: annotation-module-shape (-> Path-String Void))
(define (annotation-module-shape path)
  (match (source-forms path)
    [(list '(require (only-in "model.rkt" WritingMode ConstructKind))
           '(provide annotation-precedes? grouping-construct?)
           '(: annotation-precedes? (-> Boolean (Option Natural) Natural Boolean))
           (list 'define '(annotation-precedes? tcy? previous candidate) priority)
           '(: grouping-construct? (-> WritingMode ConstructKind Boolean))
           (list 'define '(grouping-construct? writing-mode kind) grouping))
     (annotation-source-expression priority)
     (annotation-source-expression grouping)]
    [_ (refuse "closed typed annotation decision module or domain differs")])
  (define model-path (build-path (or (path-only path) (current-directory)) "model.rkt"))
  (producer-language model-path)
  (define model (source-forms model-path))
  (unless (equal? (filter (lambda ([form : Any])
                            (match form [(list* 'provide _) #t] [_ #f])) model)
                  '((provide Frame WritingMode Alignment BreakKind Role RubyKind ConstructKind StyleInput
                             (struct-out extent) (struct-out cluster) (struct-out brk)
                             (struct-out construct) (struct-out no-payload) (struct-out mark-payload)
                             (struct-out count-payload) (struct-out furiwake-payload)
                             (struct-out annotation-payload) (struct-out ruby-run-input)
                             (struct-out ruby-payload) (struct-out shaped-value) (struct-out tab-stop)
                             (struct-out paragraph) (struct-out parallel-area) parallel-width
                             (struct-out page-grid) (struct-out block-heading)
                             (struct-out inline-title) (struct-out endnote)
                             (struct-out measured-block) (struct-out measured-document)
                             (struct-out measured-note) (struct-out picture) (struct-out wrap-setting)
                             (struct-out measured-table) parse-document recorded-page parse-request
                             cluster-text cluster-size-of cluster-frame-of source-slice fail-input)))
    (refuse "annotation model must directly export its actual type aliases"))
  (for ([expected
         '((define-type WritingMode (U 'horizontal-tb 'vertical-rl))
           (define-type ConstructKind
             (U 'ruby 'tate-chu-yoko 'warichu 'formula 'emphasis-dots 'furiwake 'jidori
                'reference-mark 'script)))])
    (unless (equal? (filter (lambda ([form : Any])
                             (match form [(list 'define-type name _) (equal? name (cadr expected))]
                               [_ #f])) model)
                    (list expected))
      (refuse "annotation mode or construct domain differs"))))

(: annotation-main (-> Path-String Void))
(define (annotation-main path)
  (annotation-module-shape path)
  (define root-node (expanded path))
  (define-values (_priority parameters body) (function-parts root-node 'annotation-precedes?))
  (match parameters
    [(list tcy? previous candidate)
     (for* ([fixed? : Boolean '(#f #t)] [kind '(none some)])
       (define input : CharacterTerm
         (if (eq? kind 'none) (CharacterBoolean #f) (CharacterInteger "_previous")))
       (printf "priority.~a.~a\t~a\n" (if fixed? "tcy" "ordinary") kind
               (character-boolean-value
                (character-term body (list (cons tcy? (CharacterBoolean fixed?))
                                           (cons previous input)
                                           (cons candidate (CharacterInteger "_candidate")))))))]
    [_ (refuse "annotation priority parameter inventory differs")])
  (define-values (_grouping grouping-parameters grouping-body) (function-parts root-node 'grouping-construct?))
  (match grouping-parameters
    [(list mode construct)
     (for* ([writing-mode '(horizontal-tb vertical-rl)]
            [kind '(ruby tate-chu-yoko warichu formula emphasis-dots furiwake jidori reference-mark script)])
       (define result (term grouping-body (list (cons mode writing-mode) (cons construct kind))))
       (unless (boolean? result) (refuse "grouping decision must have a Boolean result"))
       (printf "grouping.~a.~a\t~a\n" writing-mode kind (lean-value result)))]
    [_ (refuse "grouping parameter inventory differs")]))

(: builtin? (-> Node Node Boolean))
(define (builtin? name expected)
  (and (identifier? name) (identifier? expected) (free-identifier=? name expected)))

(: imported? (-> Node Path-String Symbol Path-String Boolean))
(define (imported? identifier helper exported source)
  (and (identifier? identifier)
       (let ([binding (identifier-binding identifier)])
         (and (list? binding) (pair? binding) (pair? (cdr binding))
              (module-path-index? (car binding)) (eq? (cadr binding) exported)
              (let ([owner (parameterize ([current-load-relative-directory (path-only (path->complete-path source))])
                             (resolved-module-path-name (module-path-index-resolve (car binding))))])
                (and (path? owner)
                     (equal? (simplify-path owner)
                             (simplify-path (path->complete-path helper)))))))))

(: application? (-> Node Boolean))
(define (application? name)
  (or (builtin? name #'base:#%app) (builtin? name #'base:#%plain-app)))

(: nodes (-> Node (Listof Node)))
(define (nodes node)
  (or (syntax->list node) (refuse "expected native syntax list")))

(: quoted? (-> Node Any Boolean))
(define (quoted? node expected)
  (match (nodes node)
    [(list head value) (and (builtin? head #'base:quote) (equal? (syntax-e value) expected))]
    [_ #f]))

(: one-binding (-> Node (Values Node Node)))
(define (one-binding node)
  (match (nodes node)
    [(list group)
     (match (nodes group)
       [(list names value)
        (match (nodes names)
          [(list name) (values name value)]
          [_ (refuse "binding identifier count differs")])]
       [_ (refuse "binding shape differs")])]
    [_ (refuse "binding count differs")]))

(: shared-base-namespace Namespace)
(define shared-base-namespace (make-base-namespace))

(: expanded (-> Path-String Node))
(define (expanded path)
  (define absolute (path->complete-path path))
  (parameterize ([read-accept-reader #t]
                 [current-load-relative-directory (path-only absolute)]
                 [current-namespace shared-base-namespace])
    (expand (call-with-input-file absolute (lambda ([port : Input-Port]) (read-syntax absolute port))))))

(: scalar-bound (-> Node Void))
(define (scalar-bound expression)
  (match (nodes expression)
    [(list outer bindings inner-node)
     (unless (builtin? outer #'base:let-values) (refuse "caller scalar outer binding differs"))
     (define-values (value input) (one-binding bindings))
     (match (nodes inner-node)
       [(list inner predicate-bindings branch-node)
        (unless (builtin? inner #'base:let-values) (refuse "caller predicate binding differs"))
        (define-values (predicate test) (one-binding predicate-bindings))
        (match (nodes branch-node)
          [(list branch condition yes no)
           (unless (and (builtin? branch #'base:if)
                        (builtin? test #'base:exact-nonnegative-integer?) (builtin? value yes))
             (refuse "caller scalar assertion binding differs"))
           (: predicate-call (-> Node Boolean))
           (define (predicate-call expression)
             (match (nodes expression)
               [(list app pred val) (and (application? app) (builtin? pred predicate) (builtin? val value))]
               [_ #f]))
           (unless
               (or (predicate-call condition)
                   (match (nodes condition)
                     [(list sequence predicate-call-node truth)
                      (and (builtin? sequence #'base:begin) (quoted? truth #t)
                           (predicate-call predicate-call-node)
                           (match (nodes input)
                             [(list app maximum zero integer)
                              (and (application? app) (builtin? maximum #'base:max) (quoted? zero 0))]
                             [_ #f]))]
                     [_ #f]))
             (refuse "caller scalar predicate differs"))
           (match (nodes no)
             [(list app failure detail)
              (unless (and (application? app) (builtin? failure #'base:error))
                (refuse "caller scalar failure branch differs"))]
             [_ (refuse "caller scalar failure differs")])]
          [_ (refuse "caller scalar conditional differs")])]
       [_ (refuse "caller scalar inner binding differs")])]
    [_ (refuse "caller scalar assertion differs")]))

(: scan-node (-> Node (-> Node Boolean) Findings))
(define (scan-node root-node helper?)
  (: walk (-> Node Findings Findings))
  (define (walk node state)
    (define referenced
      (if (helper? node)
          (struct-copy Findings state [references (add1 (Findings-references state))])
          state))
    (define parts (syntax->list node))
    (cond
      [(or (not parts) (null? parts)
           (builtin? (car parts) #'base:quote) (builtin? (car parts) #'base:quote-syntax)) referenced]
      [else
       (define entered
         (match parts
           [(list* operator bindings rest)
            (define definitions
              (if (or (builtin? operator #'base:let-values) (builtin? operator #'base:letrec-values))
                  (for/fold ([definitions : Definitions (Findings-definitions referenced)])
                            ([group (in-list (nodes bindings))])
                    (match (nodes group)
                      [(list names value)
                       (match (nodes names)
                         [(list identifier) (cons (cons identifier value) definitions)]
                         [_ definitions])]
                      [_ definitions]))
                  (Findings-definitions referenced)))
            (Findings definitions
                      (if (and (application? operator) (helper? bindings))
                          (cons rest (Findings-calls referenced))
                          (Findings-calls referenced))
                      (Findings-references referenced)
                      (if (or (builtin? operator #'base:let-values) (builtin? operator #'base:letrec-values))
                          (for/fold ([groups : BindingGroups (Findings-groups referenced)])
                                    ([group (in-list (nodes bindings))])
                            (match (nodes group)
                              [(list names value) (cons (cons (nodes names) value) groups)]
                              [_ groups]))
                          (Findings-groups referenced)))]
           [_ referenced]))
       (for/fold ([found : Findings entered]) ([part (in-list parts)]) (walk part found))]))
  (walk root-node (Findings '() '() 0 '())))

(: scan (-> Path-String Symbol Path-String (Values Definitions (Listof (Listof Node)) Natural)))
(define (scan helper exported source)
  (define found
    (scan-node (expanded source)
               (lambda ([identifier : Node]) (imported? identifier helper exported source))))
  (values (Findings-definitions found) (Findings-calls found) (Findings-references found)))

(: caller (-> Path-String Path-String Void))
(define (caller helper source)
  (define-values (definitions calls references) (scan helper 'reservation source))
  (unless (= references 1) (refuse "reservation binding must have one direct use"))
  (match calls
    [(list (list required gap exposure))
     (for ([argument (in-list (list required gap))])
       (unless (identifier? argument) (refuse "caller argument is not a bound scalar"))
       (define found (filter (lambda ([pair : (Pairof Node Node)]) (builtin? argument (car pair))) definitions))
       (unless (= (length found) 1) (refuse "caller scalar binding absent or ambiguous"))
       (scalar-bound (cdar found)))]
    [_ (refuse "actual reservation call inventory differs")]))

(: graph (-> Void))
(define (graph)
  (for ([edge '(("engines/racket/compose.rkt" compose "engines/racket/protocol.rkt")
                ("engines/racket/protocol.rkt" answer "engines/racket/main.rkt"))])
    (define-values (definitions calls references) (apply scan edge))
    (unless (and (= references 1) (= (length calls) 1)) (refuse "production module call graph differs")))
  (for ([entry '(("engines/ocaml/lib/dune" (library (name jlreq) (libraries jlreq_specdata)))
                 ("engines/ocaml/proto/dune" (library (name jlreq_proto) (libraries jlreq)))
                 ("engines/ocaml/bin/dune" (executable (name jlreq_ocaml_engine) (libraries jlreq jlreq_proto))))])
    (call-with-input-file (car entry)
      (lambda ([port : Input-Port])
        (parameterize ([read-accept-reader #f] [read-accept-lang #f])
          (unless (and (equal? (read port) (cadr entry)) (eof-object? (read port)))
            (refuse "Dune production module graph differs")))))))

(: term (-> Node Environment Term))
(define (term node environment)
  (define parts (syntax->list node))
  (cond
    [(identifier? node)
     (match (filter (lambda ([entry : (Pairof Node Term)]) (builtin? node (car entry))) environment)
       [(list entry) (cdr entry)]
       [_ (refuse "unbound expanded identifier")])]
    [(or (not parts) (null? parts)) (refuse "unexpected expanded atom")]
    [else
     (define head (car parts))
     (cond
       [(builtin? head #'base:quote)
        (match (map syntax->datum (cdr parts))
          [(list (? exact-integer? number))
           (unless (member number '(0 1 2 3 24 27 28)) (refuse "unsupported literal"))
           (format "(~a : Int)" number)]
          [(list (? boolean? value)) value]
          [(list (? symbol? value))
           (unless (memq value '(unaffected whole half-even half-odd horizontal-tb vertical-rl
                                full-em half-em proportional identity rotate-clockwise
                                ruby tate-chu-yoko warichu formula emphasis-dots furiwake jidori reference-mark script))
             (refuse "unsupported finite tag"))
           value]
          [_ (refuse "unsupported quoted value")])]
       [(builtin? head #'base:if)
        (match (cdr parts)
          [(list condition yes no)
           (define test (term condition environment))
           (cond [(eq? test #t) (term yes environment)]
                 [(eq? test #f) (term no environment)]
                 [(string? test)
                  (format "(if ~a then ~a else ~a)" test
                          (lean-value (term yes environment)) (lean-value (term no environment)))]
                 [else (refuse "nonboolean conditional")])]
          [_ (refuse "conditional arity differs")])]
       [(builtin? head #'base:let-values)
        (match (cdr parts)
          [(list bindings body)
           (define groups (nodes bindings))
           (cond
             [(null? groups) (term body environment)]
             [(= (length groups) 1)
              (match (syntax->list (car groups))
                [(list names value)
                 (define identifiers (syntax->list names))
                 (unless (and identifiers (= (length identifiers) 1))
                   (refuse "local value binding arity differs"))
                 (term body (cons (cons (car identifiers) (term value environment)) environment))]
                [_ (refuse "local value binding differs")])]
             [else (refuse "multiple local bindings unsupported")])]
          [_ (refuse "local binding body differs")])]
       [(builtin? head #'base:begin)
        (match (cdr parts)
          [(list comparison last)
           (unless (boolean? (term comparison environment))
             (refuse "effectful sequence unsupported"))
           (term last environment)]
          [_ (refuse "sequence differs")])]
       [(application? head)
        (apply-term (cdr parts) environment)]
       [else (refuse "expanded expression outside reservation fragment")])]))

(: apply-term (-> (Listof Node) Environment Term))
(define (apply-term parts environment)
  (match parts
    [(list operator argument)
     (unless (builtin? operator #'base:add1) (refuse "unresolved unary operator"))
     (format "(~a + (1 : Int))" (term argument environment))]
    [(list operator left right)
     (define a (term left environment))
     (define b (term right environment))
     (cond
       [(or (builtin? operator #'base:equal?) (builtin? operator #'base:eq?))
        (unless (and (symbol? a) (symbol? b)) (refuse "nonsymbol case comparison"))
        (eq? a b)]
       [else
        (unless (and (string? a) (string? b)) (refuse "noninteger arithmetic"))
        (cond
          [(builtin? operator #'base:<=) (format "(~a ≤ ~a)" a b)]
          [(builtin? operator #'base:<) (format "(~a < ~a)" a b)]
          [(builtin? operator #'base:=) (format "(decide (~a = ~a))" a b)]
          [(builtin? operator #'base:-) (format "(~a - ~a)" a b)]
          [(builtin? operator #'base:+) (format "(~a + ~a)" a b)]
          [(builtin? operator #'base:min) (format "(min ~a ~a)" a b)]
          [(builtin? operator #'base:max) (format "(max ~a ~a)" a b)]
          [(builtin? operator #'base:*)
           (unless (member a '("(2 : Int)" "(3 : Int)"))
             (refuse "multiplication requires a bounded literal"))
           (format "(~a * ~a)" a b)]
          [else (refuse "unresolved standard operator")])])]
    [_ (refuse "application arity differs")]))

(: lean-value (-> Term String))
(define (lean-value value)
  (cond [(string? value) value]
        [(eq? value #t) "true"]
        [(eq? value #f) "false"]
        [else (refuse "finite tag escaped scalar translation")]))

(: functions-in (-> Node (Listof Symbol) Definitions))
(define (functions-in root-node expected-names)
  (match (nodes root-node)
    [(list _module _name _language module-body)
     (filter-map
      (lambda ([form : Node]) : (Option (Pairof Node Node))
        (match (nodes form)
          [(list head names body)
           (and (builtin? head #'base:define-values)
                (match (nodes names)
                  [(list name)
                   (and (memq (syntax-e name) expected-names)
                        (cons name body))]
                  [_ #f]))]
          [_ #f]))
      (cdr (nodes module-body)))]
    [_ (refuse "expanded ruby module differs")]))

(: named-functions (-> Path-String (Listof Symbol) Definitions))
(define (named-functions path names)
  (functions-in (expanded path) names))

(: function-parts (-> Node Symbol (Values Node (Listof Node) Node)))
(define (function-parts root-node name)
  (match (functions-in root-node (list name))
    [(list definition)
     (match (nodes (cdr definition))
       [(list head parameters body)
        (unless (builtin? head #'base:#%plain-lambda) (refuse "native producer lambda differs"))
        (values (car definition) (nodes parameters) body)]
       [_ (refuse "native producer body differs")])]
    [_ (refuse (format "native producer absent or ambiguous: ~a" name))]))

(: ruby-main (-> Path-String Void))
(define (ruby-main path)
  (ruby-module-shape path)
  (define definitions (named-functions path '(ruby-solid-boundary annotation-transform)))
  (unless (= (length definitions) 2) (refuse "expanded ruby function inventory differs"))
  (for ([definition (in-list definitions)])
    (match (nodes (cdr definition))
      [(list lambda arguments body)
       (unless (builtin? lambda #'base:#%plain-lambda) (refuse "ruby lambda differs"))
       (match (nodes arguments)
         [(list left right)
          (case (syntax-e (car definition))
            [(ruby-solid-boundary)
             (printf "solid_boundary\t~a\n"
                     (lean-value (term body (list (cons left "before") (cons right "after")))))]
            [(annotation-transform)
             (for* ([mode '(horizontal-tb vertical-rl)] [frame '(full-em half-em proportional)])
               (define transformed (term body (list (cons left mode) (cons right frame))))
               (define result
                 (case transformed
                   [(identity) "AnnotationTransform.identity"]
                   [(rotate-clockwise) "AnnotationTransform.clockwise"]
                   [else (refuse "annotation transform result differs")]))
               (printf "annotation.~a.~a\t~a\n" mode frame result))]
            [else (refuse "unknown ruby function")])]
         [_ (refuse "ruby parameter inventory differs")])]
      [_ (refuse "ruby function body differs")])))

(: shape-operator (-> Node Path-String Symbol))
(define (shape-operator identifier source)
  (cond
    [(builtin? identifier #'base:eq?) 'eq?]
    [(or (builtin? identifier #'base:vector-ref) (builtin? identifier #'unsafe-vector-ref)) 'vector-ref]
    [(builtin? identifier #'unsafe-struct-ref) 'unsafe-struct-ref]
    [(builtin? identifier #'base:bytes->string/utf-8) 'bytes->string/utf-8]
    [(builtin? identifier #'base:subbytes) 'subbytes]
    [(builtin? identifier #'base:hash-ref) 'hash-ref]
    [else
     (or
      (for/or : (Option Symbol)
        ([entry : (List Path-String Symbol)
                (in-list '(("engines/racket/model.rkt" cluster-start)
                           ("engines/racket/model.rkt" cluster-end)
                           ("engines/racket/model.rkt" cluster-frame)
                           ("engines/racket/model.rkt" source-slice)
                           ("engines/racket/classes.rkt" folded-key)
                           ("engines/racket/classes.rkt" classify)
                           ("engines/racket/ruby-rules.rkt" annotation-transform)
                           ("engines/racket/annotation-order.rkt" annotation-precedes?)))])
        (and (imported? identifier (car entry) (cadr entry) source) (cadr entry)))
      (refuse (format "unresolved ruby producer operator: ~a ~a" (syntax-e identifier)
                      (and (identifier? identifier) (identifier-binding identifier)))))]))

(: check-layout (-> RecordLayout Void))
(define (check-layout layout)
  (define matches
    (filter-map
     (lambda ([form : Any]) : (Option (Listof Symbol))
       (match form
         [(list 'struct name fields '#:transparent)
          #:when (equal? name (RecordLayout-name layout))
          (unless (list? fields) (refuse "native record fields differ"))
          (for/list : (Listof Symbol) ([field (in-list fields)])
            (match field
              [(list (? symbol? name) ': _) name]
              [_ (refuse "native record field contract differs")]))]
         [_ #f]))
     (source-forms (RecordLayout-source layout))))
  (unless (equal? matches (list (RecordLayout-fields layout)))
    (refuse (format "native record layout differs: ~a" (RecordLayout-name layout)))))

(: field-index (-> RecordLayout Symbol Natural))
(define (field-index layout field)
  (or (index-of (RecordLayout-fields layout) field)
      (refuse "unknown checked record field")))

(: field-shape (-> Symbol RecordLayout Symbol Shape))
(define (field-shape owner layout field)
  (list 'unsafe-struct-ref owner (list 'quote (field-index layout field))))

(: field-owner (-> Node RecordLayout Symbol Node))
(define (field-owner node layout field)
  (match (nodes node)
    [(list app operator owner index)
     (unless (and (application? app) (builtin? operator #'unsafe-struct-ref)
                  (identifier? owner) (quoted? index (field-index layout field)))
       (refuse "native field owner or index differs"))
     owner]
    [_ (refuse "native field expression differs")]))

(: local-structure (-> Node Symbol Node))
(define (local-structure root-node name)
  (match (nodes root-node)
    [(list _module _name _language module-body)
     (define matches
       (filter-map
        (lambda ([form : Node]) : (Option Node)
          (match (nodes form)
            [(list head names _body)
             (and (builtin? head #'base:define-values)
                  (match (nodes names)
                    [(list* structure constructor _)
                     (and (eq? (syntax-e structure)
                               (string->symbol (format "struct:~a" name))) constructor)]
                    [_ #f]))]
            [_ #f]))
        (cdr (nodes module-body))))
     (match matches [(list identifier) identifier] [_ (refuse "native record identity differs")])]
    [_ (refuse "native record module differs")]))

(: imported-constructor? (-> Node RecordLayout Path-String Boolean))
(define (imported-constructor? callee layout source)
  (define original (syntax-property callee 'constructor-for))
  (and (identifier? original)
       (let ([binding (identifier-binding original)])
         (and (list? binding)
              (match binding
                [(list owner _actual _nominal-owner name _phase _import-phase _nominal-phase)
                 (and (module-path-index? owner) (eq? name (RecordLayout-name layout))
                      (let ([resolved (parameterize ([current-load-relative-directory (path-only (path->complete-path source))])
                                        (resolved-module-path-name (module-path-index-resolve owner)))])
                        (and (path? resolved)
                             (equal? (simplify-path resolved)
                                     (simplify-path (path->complete-path (RecordLayout-source layout)))))))]
                [_ #f])))))

(: local-constructor? (-> Node Node Boolean))
(define (local-constructor? callee identity)
  (builtin? callee identity))

(: record-argument (-> (Listof Node) RecordLayout Symbol Node))
(define (record-argument arguments layout field)
  (unless (= (length arguments) (length (RecordLayout-fields layout)))
    (refuse "native record constructor arity differs"))
  (define found
    (for/list : (Listof Node) ([name (in-list (RecordLayout-fields layout))]
                               [argument (in-list arguments)] #:when (eq? name field)) argument))
  (match found [(list value) value] [_ (refuse "native record constructor field differs")]))

(: direct-arguments (-> Node Node (Listof Node)))
(define (direct-arguments node callee)
  (match (nodes node)
    [(list* head actual arguments)
     (unless (and (application? head) (builtin? actual callee))
       (refuse "ruby producer must call its actual checked helper"))
     arguments]
    [_ (refuse "ruby producer application differs")]))

(: require-shape (-> Node ShapeEnvironment Path-String Shape String Void))
(define (require-shape node environment source expected reason)
  (unless (equal? (shape node environment source) expected) (refuse reason)))

(: reading-producer (-> Node Void))
(define (reading-producer root-node)
  (define path "engines/racket/ruby.rkt")
  (define-values (ordinary _ordinary-parameters _ordinary-body) (function-parts root-node 'ordinary-class))
  (define-values (_construct parameters body) (function-parts root-node 'ruby-constructs))
  (define constructor (local-structure root-node 'annotation))
  (define found (scan-node body (lambda ([callee : Node]) (local-constructor? callee constructor))))
  (match (list parameters (Findings-calls found))
    [(list (list para style) (list arguments))
     (define class-node (record-argument arguments annotation-layout 'class))
     (define class-arguments (direct-arguments class-node ordinary))
     (match class-arguments
       [(list source held frame mode policy)
        (unless (identifier? held) (refuse "reading class requires actual cluster binding"))
        (define shaped (field-owner source shaped-layout 'source))
        (vector-origin held found shaped shaped-layout 'clusters)
        (define environment : ShapeEnvironment
          (list (cons para 'para) (cons style 'style) (cons shaped 'shaped) (cons held 'held)))
        (define actual
          (map (lambda ([argument : Node]) (shape argument environment path)) class-arguments))
        (unless (equal? actual
                        (list (field-shape 'shaped shaped-layout 'source) 'held
                              (field-shape 'shaped shaped-layout 'frame)
                              (field-shape 'para paragraph-layout 'writing-mode) 'style))
          (refuse "reading classifier must use actual source frame mode and style"))
        (for ([field '(start end)])
          (require-shape (record-argument arguments annotation-layout field) environment path
                         (field-shape 'held cluster-layout field)
                         "reading classification must belong to emitted annotation range"))
        (define override (field-shape 'held cluster-layout 'frame))
        (require-shape (record-argument arguments annotation-layout 'orientation) environment path
                       (list 'annotation-transform (field-shape 'para paragraph-layout 'writing-mode)
                             (list 'if override override (field-shape 'shaped shaped-layout 'frame)))
                       "reading orientation must use actual parent mode and effective frame")]
       [_ (refuse "reading classifier argument inventory differs")])]
    [_ (refuse "reading annotation constructor inventory differs")]))

(: ornament-producer (-> Node Void))
(define (ornament-producer root-node)
  (define path "engines/racket/ornament.rkt")
  (define-values (_identity parameters body) (function-parts root-node 'shaped-pieces))
  (define constructor (local-structure root-node 'ornament-piece))
  (define found (scan-node body (lambda ([callee : Node]) (local-constructor? callee constructor))))
  (match (list parameters (Findings-calls found))
    [(list (list shaped writing-mode) (list arguments))
     (define held (field-owner (record-argument arguments ornament-piece-layout 'start) cluster-layout 'start))
     (vector-origin held found shaped shaped-layout 'clusters)
     (define environment : ShapeEnvironment
       (list (cons shaped 'shaped) (cons writing-mode 'writing-mode) (cons held 'held)))
     (require-shape (record-argument arguments ornament-piece-layout 'end) environment path
                    (field-shape 'held cluster-layout 'end) "ornament source range differs")
     (define override (field-shape 'held cluster-layout 'frame))
     (require-shape (record-argument arguments ornament-piece-layout 'transform) environment path
                    (list 'annotation-transform 'writing-mode
                          (list 'if override override (field-shape 'shaped shaped-layout 'frame)))
                    "ornament orientation must use actual parent mode and effective frame")]
    [_ (refuse "ornament constructor inventory differs")]))

(: base-producer (-> Node Void))
(define (base-producer root-node)
  (define path "engines/racket/compose.rkt")
  (define-values (_identity parameters body) (function-parts root-node 'with-ruby))
  (define classified
    (scan-node body (lambda ([callee : Node])
                      (imported? callee "engines/racket/ruby.rkt" 'ordinary-class path))))
  (define constructed
    (scan-node body (lambda ([callee : Node]) (imported-constructor? callee base-layout path))))
  (match (list parameters (Findings-calls classified) (Findings-calls constructed))
    [(list (list para style _items) (list (list source held frame mode policy)) (list arguments))
     (define environment : ShapeEnvironment (list (cons para 'para) (cons style 'style) (cons held 'held)))
     (vector-origin held classified para paragraph-layout 'clusters)
     (unless (equal? (map (lambda ([node : Node]) (shape node environment path))
                          (list source held frame mode policy))
                     (list (field-shape 'para paragraph-layout 'source) 'held
                           (field-shape 'para paragraph-layout 'frame)
                           (field-shape 'para paragraph-layout 'writing-mode) 'style))
       (refuse "base classifier must use actual source frame mode and style"))
     (define ordinary-bindings
       (filter (lambda ([entry : (Pairof Node Node)])
                 (match (syntax->list (cdr entry))
                   [(list* head callee _)
                    (and (application? head)
                         (imported? callee "engines/racket/ruby.rkt" 'ordinary-class path))]
                   [_ #f]))
               (Findings-definitions classified)))
     (define ordinary
       (match ordinary-bindings [(list entry) (car entry)]
         [_ (refuse "base ordinary classification binding differs")]))
     (define found (field-owner (record-argument arguments base-layout 'start) item-layout 'start))
     (define stores (Findings-calls (scan-node body (lambda ([callee : Node]) (builtin? callee #'base:hash-set!)))))
     (for ([edge '(leading-class trailing-class)] [boundary '(start end)])
       (match (nodes (record-argument arguments base-layout edge))
         [(list app lookup table key)
          (unless (and (application? app) (builtin? lookup #'base:hash-ref) (identifier? table))
            (refuse "collapsed base class must use actual boundary map"))
          (require-shape key (list (cons found 'found)) path (field-shape 'found item-layout boundary)
                         "collapsed base class must use its actual start or end")
          (define matching-stores
            (filter (lambda ([call : (Listof Node)])
                      (match call [(list destination _ _) (builtin? destination table)] [_ #f])) stores))
          (match matching-stores
            [(list (list _destination index value))
             (unless (builtin? value ordinary) (refuse "base class map must store actual ordinary classification"))
             (require-shape index environment path (field-shape 'held cluster-layout boundary)
                            "base class map must use actual cluster boundary")]
            [_ (refuse "base boundary map producer inventory differs")])]
         [_ (refuse "collapsed base class lookup differs")]))]
    [_ (refuse "base ordinary classifier or constructor inventory differs")]))

(: vector-origin (-> Node Findings Node RecordLayout Symbol Void))
(define (vector-origin held findings owner layout field)
  (unless (builtin? (field-owner (vector-input held findings) layout field) owner)
    (refuse "native cluster iterator must use actual source clusters")))

(: vector-input (-> Node Findings Node))
(define (vector-input held findings)
  (define bindings
    (filter (lambda ([entry : (Pairof Node Node)]) (builtin? held (car entry)))
            (Findings-definitions findings)))
  (define vector-name
    (match bindings
      [(list entry)
       (match (nodes (cdr entry))
         [(list app getter vector index)
          (unless (and (application? app) (builtin? getter #'unsafe-vector-ref)
                       (identifier? vector) (identifier? index))
            (refuse "native cluster must come from actual vector iteration"))
          vector]
         [_ (refuse "native cluster iterator expression differs")])]
      [_ (refuse "native cluster iterator binding differs")]))
  (define groups
    (filter (lambda ([entry : (Pairof (Listof Node) Node)])
              (and (pair? (car entry)) (builtin? vector-name (caar entry))))
            (Findings-groups findings)))
  (match groups
    [(list group)
     (match (nodes (cdr group))
       [(list* outer declarations _)
        (unless (builtin? outer #'base:let-values) (refuse "native vector iteration setup differs"))
        (define-values (_vector source) (one-binding declarations))
        source]
       [_ (refuse "native vector iterator setup expression differs")])]
    [_ (refuse "native vector iterator inventory differs")]))

(: attachment-carriers (-> Node Path-String Symbol RecordLayout Symbol Boolean Void))
(define (attachment-carriers root-node path name input-layout transform-field allow-dots?)
  (define-values (_identity _parameters body) (function-parts root-node name))
  (define calls
    (Findings-calls (scan-node body (lambda ([callee : Node])
                                     (imported-constructor? callee attachment-layout path)))))
  (unless (= (length calls) (if allow-dots? 2 1)) (refuse "annotation attachment inventory differs"))
  (define transformed
    (filter (lambda ([arguments : (Listof Node)])
              (not (quoted? (record-argument arguments attachment-layout 'transform) 'identity))) calls))
  (unless (= (length transformed) 1) (refuse "annotation attachment must preserve its actual transform"))
  (for ([arguments (in-list transformed)])
    (define found (field-owner (record-argument arguments attachment-layout 'start) input-layout 'start))
    (define environment : ShapeEnvironment (list (cons found 'found)))
    (for ([output '(end transform)] [input (list 'end transform-field)])
      (require-shape (record-argument arguments attachment-layout output) environment path
                     (field-shape 'found input-layout input)
                     "annotation range and transform must use the same actual piece"))))

(: rendered-carrier (-> Node Void))
(define (rendered-carrier root-node)
  (define path "engines/racket/compose.rkt")
  (define-values (_identity parameters body) (function-parts root-node 'marks-of))
  (define constructor (local-structure root-node 'attached))
  (define calls (Findings-calls (scan-node body (lambda ([callee : Node]) (local-constructor? callee constructor)))))
  (match (list parameters calls)
    [(list (list _para _one _cursor _block writing-mode _designed _offset _count _depth) (list arguments))
     (define found (field-owner (record-argument arguments attached-layout 'start) attachment-layout 'start))
     (define environment : ShapeEnvironment (list (cons found 'found) (cons writing-mode 'writing-mode)))
     (for ([field '(end transform)])
       (require-shape (record-argument arguments attached-layout field) environment path
                      (field-shape 'found attachment-layout field)
                      "rendered annotation must preserve actual range and transform"))
     (require-shape (record-argument arguments attached-layout 'writing-mode) environment path
                    'writing-mode "rendered annotation must preserve its actual writing mode")]
    [_ (refuse "rendered annotation constructor inventory differs")]))

(: source-function (-> Path-String Symbol Any))
(define (source-function path name)
  (define matches
    (filter (lambda ([form : Any])
              (match form [(list* 'define (list* actual _) _) (eq? actual name)] [_ #f]))
            (source-forms path)))
  (match matches [(list definition) definition] [_ (refuse "source producer absent or ambiguous")]))

(: producer-language (-> Path-String Void))
(define (producer-language path)
  (for ([form (in-list (source-forms path))])
    (match form
      [(list* (or ': 'provide 'define-type 'struct) _) (void)]
      [(list* 'require imports)
       (for ([import (in-list imports)])
         (unless (or (string? import)
                     (memq import '(racket/list racket/match racket/vector racket/string
                                   racket/port racket/hash json))
                     (and (equal? path "engines/racket/protocol.rkt")
                          (equal? import '(only-in "style.rkt" resolve-style)))
                     (equal? import '(prefix-in tables: "tables.rkt")))
           (refuse "producer imports outside checked native language")))]
      [(list* 'define declaration _)
       (define name
         (match declaration [(? symbol? name) name] [(list* (? symbol? name) _) name]
           [_ (refuse "producer declaration outside checked native language")]))
       (when (memq name '(for for/list for/vector for/and for/fold let: define cond if and or let lambda
                            in-list in-vector map cdr car list append length positive? ormap vector-length vector-ref match = eq? <= >))
         (refuse "producer cannot shadow checked standard syntax or operators"))]
      [_ (refuse "producer module outside checked native language")])))

(: source-occurrences (-> Any Any Natural))
(define (source-occurrences tree expected)
  (match tree
    [(list* (or 'quote 'quasiquote 'syntax 'quasisyntax) _) 0]
    [_ (if (equal? tree expected) 1
           (if (list? tree)
               (for/sum : Natural ([child (in-list tree)]) (source-occurrences child expected)) 0))]))

(: require-source-part (-> Any Any String Void))
(define (require-source-part tree expected reason)
  (unless (= (source-occurrences tree expected) 1) (refuse reason)))

(: named-producer-binding (-> Findings Symbol (Pairof Node Node)))
(define (named-producer-binding findings name)
  (define matches
    (filter (lambda ([entry : (Pairof Node Node)]) (eq? (syntax-e (car entry)) name))
            (Findings-definitions findings)))
  (match matches [(list entry) entry]
    [_ (refuse "ruby class producer binding absent or shadowed")]))

(: class-distribution-bindings (-> Node Void))
(define (class-distribution-bindings root-node)
  (define-values (distribution-id _parameters _body) (function-parts root-node 'distribution-weights))
  (define-values (_plan-id parameters body) (function-parts root-node 'plan-distributed))
  (define findings (scan-node body (lambda ([callee : Node]) (builtin? callee distribution-id))))
  (define reading (named-producer-binding findings 'reading-classes))
  (define leading (named-producer-binding findings 'leading-classes))
  (define trailing (named-producer-binding findings 'trailing-classes))
  (match parameters
    [(list _one bases readings _lead _trail _style flush)
     (define accessor (local-field root-node annotation-layout 'class))
     (match (nodes (cdr reading))
       [(list app mapper getter input)
        (unless (and (application? app) (builtin? mapper #'base:map)
                     (builtin? getter accessor) (builtin? input readings))
          (refuse "ruby reading classes must map the actual annotation accessor over actual readings"))]
       [_ (refuse "ruby reading class producer expression differs")])
     (for ([entry (in-list (list leading trailing))] [field '(leading-class trailing-class)])
       (define fields (scan-node (cdr entry) (lambda ([callee : Node]) (builtin? callee #'unsafe-struct-ref))))
       (match (Findings-calls fields)
         [(list (list found index))
          (unless (and (identifier? found) (quoted? index (field-index base-layout field))
                       (builtin? (vector-input found fields) bases))
            (refuse "ruby base classes must project actual fields from the actual bases parameter"))]
         [_ (refuse "ruby base class projection inventory differs")]))
     (define calls (Findings-calls findings))
     (unless (= (length calls) 2) (refuse "ruby distribution must use the actual checked weight producer"))
     (for ([expected (in-list (list (list (car reading) (car reading) flush)
                                    (list (car leading) (car trailing) flush)))])
       (define matches
         (filter (lambda ([arguments : (Listof Node)])
                   (and (= (length arguments) (length expected))
                        (andmap (lambda ([actual : Node] [wanted : Node]) (builtin? actual wanted))
                                arguments expected))) calls))
       (unless (= (length matches) 1)
         (refuse "ruby distribution must use actual class producer bindings")))]
    [_ (refuse "ruby distribution parameter inventory differs")]))

(: local-field (-> Node RecordLayout Symbol Node))
(define (local-field root-node layout field)
  (match (nodes root-node)
    [(list _module _name _language module-body)
     (define matches
       (append-map
        (lambda ([form : Node]) : (Listof Node)
          (match (nodes form)
            [(list head names _body)
             (if (builtin? head #'base:define-values)
                 (match (nodes names)
                   [(list* structure _)
                    (if (eq? (syntax-e structure)
                             (string->symbol (format "struct:~a" (RecordLayout-name layout))))
                        (filter (lambda ([name : Node])
                                  (eq? (syntax-e name)
                                       (string->symbol (format "~a-~a" (RecordLayout-name layout) field))))
                                (nodes names)) '())]
                   [_ '()]) '())]
            [_ '()]))
        (cdr (nodes module-body))))
     (match matches [(list identifier) identifier] [_ (refuse "native record accessor identity differs")])]
    [_ (refuse "native record accessor module differs")]))

(: group-distribution (-> Node Path-String Void))
(define (group-distribution root-node path)
  (unless (equal? (source-function path 'plan-ruby)
                  '(define (plan-ruby one bases lead trail style mode)
                     (define compound? : Boolean
                       (and (eq? (ruby-kind one) 'jukugo)
                            (for/or : Boolean ([piece : run (in-list (ruby-runs one))])
                              (>= (length (run-annotations piece)) 3))))
                     (define group? (eq? (ruby-kind one) 'group))
                     (define reading (whole-reading one))
                     (define beyond-one-base?
                       (and (= (vector-length bases) 1)
                            (> (total-of (map annotation-advance reading)) (base-advance (vector-ref bases 0)))))
                     (cond
                       [(or group? (and compound? (answer-is? style "ruby.jukugo_layout" "group")))
                        (if beyond-one-base?
                            (plan-per-run one bases lead trail style mode)
                            (plan-distributed one bases reading lead trail style
                                              (and group? (answer-is? style "ruby.group_distribution" "flush"))))]
                       [compound? (plan-compound one bases lead trail style)]
                       [else (plan-per-run one bases lead trail style mode)])))
    (refuse "group ruby must distribute a shorter reading even on one base"))
  (define-values (_dispatch _parameters body) (function-parts root-node 'plan-ruby))
  (for ([name '(plan-distributed plan-per-run total-of whole-reading)] [count '(1 2 1 1)])
    (define-values (identity _arguments _body) (function-parts root-node name))
    (define uses (scan-node body (lambda ([callee : Node]) (builtin? callee identity))))
    (unless (and (= (Findings-references uses) count) (= (length (Findings-calls uses)) count))
      (refuse "group ruby must call the actual planners and reading measure"))))

(: pair-producers (-> Node Void))
(define (pair-producers root-node)
  (define path "engines/racket/ruby.rkt")
  (group-distribution root-node path)
  (define distribution (source-function path 'distribution-weights))
  (unless
      (equal? distribution
              '(define (distribution-weights leading trailing flush?)
                 (define count (length leading))
                 (cond
                   [(<= count 1) (if flush? (list 0 0) (list 1 1))]
                   [else
                    (define interior : (Listof Integer)
                      (for/list : (Listof Integer)
                        ([before : Integer (in-list trailing)]
                         [after : Integer (in-list (cdr leading))])
                        (if (ruby-solid-boundary before after) 0 (if flush? 1 2))))
                    (define edge (if (and flush? (ormap positive? interior)) 0 1))
                    (append (list edge) interior (list edge))])))
    (refuse "ruby weights must protect the actual adjacent class pair"))
  (define plan (source-function path 'plan-distributed))
  (for ([expected
         (in-list
          '((define reading-classes (map annotation-class readings))
            (define leading-classes
              (for/list : (Listof Integer) ([found : base (in-vector bases)]) (base-leading-class found)))
            (define trailing-classes
              (for/list : (Listof Integer) ([found : base (in-vector bases)]) (base-trailing-class found)))
            (distribution-weights reading-classes reading-classes flush?)
            (distribution-weights leading-classes trailing-classes flush?)
            (define solid?
              (and (> (vector-length bases) 1)
                   (for/and : Boolean ([before : Integer (in-list trailing-classes)]
                                      [after : Integer (in-list (cdr leading-classes))])
                     (ruby-solid-boundary before after))))))])
    (require-source-part plan expected "ruby distribution must consume actual reading or collapsed base classes"))
  (for ([name '(distribution-weights plan-distributed)])
    (define-values (_identity _parameters body) (function-parts root-node name))
    (define _standard-bindings
      (scan-node body
                 (lambda ([identifier : Node])
                   (when (identifier? identifier)
                     (for ([entry : (Pairof Symbol Node)
                                   (in-list (list (cons 'ormap #'base:ormap)
                                                  (cons 'vector-length #'base:vector-length)
                                                  (cons 'map #'base:map)
                                                  (cons 'length #'base:length)
                                                  (cons 'cdr #'base:cdr)
                                                  (cons 'car #'base:car)
                                                  (cons 'list #'base:list)
                                                  (cons 'append #'base:append)
                                                  (cons 'positive? #'base:positive?)
                                                  (cons '<= #'base:<=)
                                                  (cons '> #'base:>)))])
                       (when (and (eq? (syntax-e identifier) (car entry))
                                  (not (builtin? identifier (cdr entry))))
                         (refuse "ruby producer standard operator binding differs"))))
                   #f)))
    (define calls
      (Findings-calls
       (scan-node body (lambda ([callee : Node])
                         (imported? callee "engines/racket/ruby-rules.rkt" 'ruby-solid-boundary path)))))
    (match calls
      [(list (list before after))
       (unless (and (identifier? before) (identifier? after) (not (builtin? before after)))
         (refuse "ruby predicate must receive distinct native neighbor bindings"))]
      [_ (refuse "ruby pair predicate native call inventory differs")]))
  (class-distribution-bindings root-node))

(: ornament-parent (-> Node Void))
(define (ornament-parent root-node)
  (define path "engines/racket/ornament.rkt")
  (define-values (pieces-id _pieces-parameters _pieces-body) (function-parts root-node 'shaped-pieces))
  (define-values (_identity parameters body) (function-parts root-node 'ornament-constructs))
  (define calls (Findings-calls (scan-node body (lambda ([callee : Node]) (builtin? callee pieces-id)))))
  (match (list parameters calls)
    [(list (list para) (list (list shaped mode)))
     (define _payload (field-owner shaped annotation-payload-layout 'annotation))
     (require-shape mode (list (cons para 'para)) path (field-shape 'para paragraph-layout 'writing-mode)
                    "ornament must use the actual parent writing mode")]
    [_ (refuse "ornament parent mode call inventory differs")]))

(: protocol-carrier (-> Void))
(define (protocol-carrier)
  (define path "engines/racket/protocol.rkt")
  (define root-node (expanded path))
  (define-values (transform _transform-parameters _transform-body) (function-parts root-node 'transform->json))
  (define-values (_identity parameters body) (function-parts root-node 'attachment->json))
  (define calls (Findings-calls (scan-node body (lambda ([callee : Node]) (builtin? callee transform)))))
  (match (list parameters calls)
    [(list (list one) (list (list value)))
     (require-shape value (list (cons one 'one)) path (field-shape 'one attached-layout 'transform)
                    "protocol must serialize the actual annotation transform")]
    [_ (refuse "protocol annotation transform call inventory differs")])
  (define fields (direct-arguments body #'base:hasheq))
  (define transform-values
    (let walk : (Listof Node) ([remaining : (Listof Node) fields])
      (match remaining
        ['() '()]
        [(list* key value rest)
         (if (quoted? key 'transform) (cons value (walk rest)) (walk rest))]
        [_ (refuse "protocol annotation fields differ")])))
  (match transform-values
    [(list value) (unless (= (length (direct-arguments value transform)) 1)
                    (refuse "protocol transform key must carry actual serialized transform"))]
    [_ (refuse "protocol transform key inventory differs")])
  (require-source-part (source-function path 'attachment->json)
                       '(transform->json (attached-transform one)) "protocol annotation transform differs")
  (unless (equal? (source-function path 'transform->json)
                  '(define (transform->json value)
                     (case value [(rotate-clockwise) "rotate-clockwise"]
                       [(tate-chu-yoko) "tate-chu-yoko"] [else "identity"])))
    (refuse "protocol transform serialization differs")))

(: shape (-> Node ShapeEnvironment Path-String Shape))
(define (shape node environment source)
  (cond
    [(identifier? node)
     (define found
       (filter (lambda ([entry : (Pairof Node Shape)]) (builtin? node (car entry))) environment))
     (match found
       [(list entry) (cdr entry)]
       [_ (refuse "unbound ruby producer argument")])]
    [else
     (match (nodes node)
       [(list head value)
        (unless (builtin? head #'base:quote) (refuse "ruby producer quote differs"))
        (define datum (syntax-e value))
        (if (or (symbol? datum) (boolean? datum) (exact-integer? datum) (char? datum))
            (list 'quote datum)
            (refuse "unsupported ruby producer literal"))]
       [(list head bindings body)
        #:when (builtin? head #'base:let-values)
        (cond
          [(null? (nodes bindings)) (shape body environment source)]
          [else
           (define-values (name value) (one-binding bindings))
           (shape body (cons (cons name (shape value environment source)) environment) source)])]
       [(list head condition yes no)
        #:when (builtin? head #'base:if)
        (list 'if (shape condition environment source)
              (shape yes environment source) (shape no environment source))]
       [(list* head operator arguments)
        (unless (application? head) (refuse "ruby producer expression differs"))
        (cons (shape-operator operator source)
              (map (lambda ([argument : Node]) (shape argument environment source)) arguments))]
       [_ (refuse "ruby producer expression differs")])]))

(: function-shape (-> Node Path-String Symbol (Listof Symbol) Shape Void))
(define (function-shape root-node path name arguments expected)
  (define definitions (functions-in root-node (list name)))
  (match definitions
    [(list definition)
     (match (nodes (cdr definition))
       [(list lambda-head parameters body)
        (unless (and (builtin? lambda-head #'base:#%plain-lambda)
                     (= (length (nodes parameters)) (length arguments)))
          (refuse "ruby producer parameter inventory differs"))
        (define environment : ShapeEnvironment
          (map (lambda ([parameter : Node] [argument : Symbol]) (cons parameter argument))
               (nodes parameters) arguments))
        (unless (equal? (shape body environment path) expected)
          (refuse (format "ruby producer source connection differs: ~a" name)))]
       [_ (refuse "ruby producer function differs")])]
    [_ (refuse (format "ruby producer definition absent or ambiguous: ~a" name))]))

(: ruby-producers (-> Void))
(define (ruby-producers)
  (for ([path '("engines/racket/ruby.rkt" "engines/racket/ornament.rkt"
                "engines/racket/compose.rkt" "engines/racket/protocol.rkt")])
    (producer-language path))
  (for ([layout (in-list (list cluster-layout shaped-layout annotation-payload-layout paragraph-layout annotation-layout
                               base-layout ornament-piece-layout attachment-layout attached-layout item-layout))])
    (check-layout layout))
  (define model (source-forms "engines/racket/model.rkt"))
  (unless (member '(struct cluster ([start : Natural] [end : Natural] [advance : Natural]
                                   [size : (Option extent)] [frame : (Option Frame)]
                                   [role : (Option Role)]) #:transparent) model)
    (refuse "native cluster field layout differs"))
  (define ruby (expanded "engines/racket/ruby.rkt"))
  (function-shape (expanded "engines/racket/model.rkt") "engines/racket/model.rkt" 'source-slice '(source start end)
                  '(bytes->string/utf-8 (subbytes source start end) (quote #\uFFFD)))
  (function-shape ruby "engines/racket/ruby.rkt" 'ordinary-class
                  '(source held default-frame writing-mode style)
                  '(classify (folded-key (source-slice source (unsafe-struct-ref held (quote 0))
                                                     (unsafe-struct-ref held (quote 1))))
                             (if (unsafe-struct-ref held (quote 4)) (unsafe-struct-ref held (quote 4)) default-frame)
                             writing-mode (quote text) style))
  (define ornament (expanded "engines/racket/ornament.rkt"))
  (define compose (expanded "engines/racket/compose.rkt"))
  (reading-producer ruby)
  (pair-producers ruby)
  (ornament-producer ornament)
  (ornament-parent ornament)
  (base-producer compose)
  (attachment-carriers ruby "engines/racket/ruby.rkt" 'place-annotations annotation-layout 'orientation #f)
  (attachment-carriers ruby "engines/racket/ruby.rkt" 'plan-distributed annotation-layout 'orientation #f)
  (attachment-carriers ornament "engines/racket/ornament.rkt" 'plan-ornament ornament-piece-layout 'transform #t)
  (rendered-carrier compose)
  (protocol-carrier)
  (character-producers compose))

(: producer-binding (-> Findings Node Node))
(define (producer-binding findings name)
  (define matches
    (filter (lambda ([entry : (Pairof Node Node)]) (builtin? name (car entry)))
            (Findings-definitions findings)))
  (match matches [(list entry) (cdr entry)] [_ (refuse "character producer binding absent or ambiguous")]))

(: producer-reference (-> Node Symbol Node))
(define (producer-reference expression name)
  (define references : (Listof Node)
    (let walk : (Listof Node) ([node : Node expression])
      (cond [(identifier? node) (if (eq? (syntax-e node) name) (list node) '())]
            [else
             (define parts (syntax->list node))
             (if (or (not parts) (null? parts) (builtin? (car parts) #'base:quote)) '()
                 (append-map walk parts))])))
  (match references
    [(cons first rest)
     (unless (andmap (lambda ([node : Node]) (builtin? node first)) rest)
       (refuse "character producer reference is shadowed"))
     first]
    [_ (refuse "character producer reference absent")]))

(: character-operator (-> Node Path-String Symbol))
(define (character-operator name source)
  (or
   (for/or : (Option Symbol)
     ([entry : (Pairof Symbol Node)
             (in-list (list (cons 'null? #'base:null?) (cons 'member #'base:member)
                            (cons 'string->list #'base:string->list) (cons '>= #'base:>=)
                            (cons '+ #'base:+) (cons 'add1 #'base:add1)
                            (cons 'vector-copy #'vector-copy)
                            (cons 'vector-ref #'base:vector-ref) (cons 'car #'unsafe-car)
                            (cons 'cdr #'unsafe-cdr) (cons 'field #'unsafe-struct-ref)
                            (cons '< #'base:<) (cons 'char=? #'base:char=?)
                            (cons 'string-ref #'base:string-ref)
                            (cons 'string-length #'unsafe-string-length) (cons 'fixnum+ #'unsafe-fx+)))])
     (and (builtin? name (cdr entry)) (car entry)))
   (for/or : (Option Symbol)
     ([entry : (List Path-String Symbol)
             (in-list '(("engines/racket/model.rkt" source-slice)
                        ("engines/racket/arith.rkt" chk+)
                        ("engines/racket/arith.rkt" chk-)))])
     (and (imported? name (car entry) (cadr entry) source) (cadr entry)))
   (refuse (format "unresolved character producer operator: ~s ~s" (syntax-e name)
                   (and (identifier? name) (identifier-binding name))))))

(: character-producer-shape (-> Node ShapeEnvironment Path-String Shape))
(define (character-producer-shape node environment source)
  (define (extend [names : (Listof Node)]) : ShapeEnvironment
    (for/fold ([extended : ShapeEnvironment environment]) ([name (in-list names)])
      (define label (syntax-e name))
      (unless (and (identifier? name) (symbol? label)
                   (not (member label (map (lambda ([entry : (Pairof Node Shape)]) (cdr entry)) extended))))
        (refuse "character producer lexical binding differs"))
      (cons (cons name label) extended)))
  (cond
    [(identifier? node)
     (define matches (filter (lambda ([entry : (Pairof Node Shape)]) (builtin? node (car entry))) environment))
     (match matches [(list entry) (cdr entry)] ['() (character-operator node source)]
       [_ (refuse "ambiguous character producer identifier")])]
    [else
     (match (nodes node)
       [(list head value) #:when (builtin? head #'base:quote)
        (define literal (syntax-e value))
        (unless (or (exact-integer? literal) (boolean? literal))
          (refuse "unsupported character producer literal"))
        (list 'quote literal)]
       [(list head bindings body)
        #:when (or (builtin? head #'base:let-values) (builtin? head #'base:letrec-values))
        (cond [(null? (nodes bindings)) (character-producer-shape body environment source)]
              [else
               (define-values (name value) (one-binding bindings))
               (define extended (extend (list name)))
               (list (if (builtin? head #'base:letrec-values) 'letrec 'let)
                     (list (cdar extended)
                           (character-producer-shape value
                             (if (builtin? head #'base:letrec-values) extended environment) source))
                     (character-producer-shape body extended source))])]
       [(list head parameters body) #:when (builtin? head #'base:#%plain-lambda)
        (define extended (extend (nodes parameters)))
        (list 'lambda (map (lambda ([name : Node]) : Shape
                            (define label (syntax-e name))
                            (if (symbol? label) label (refuse "character parameter name differs")))
                          (nodes parameters))
              (character-producer-shape body extended source))]
       [(list head condition yes no) #:when (builtin? head #'base:if)
        (list 'if (character-producer-shape condition environment source)
              (character-producer-shape yes environment source) (character-producer-shape no environment source))]
       [(list* app operator arguments) #:when (application? app)
        (cons 'call (map (lambda ([part : Node]) (character-producer-shape part environment source))
                         (cons operator arguments)))]
       [_ (refuse "native expression outside character producer fragment")])]))

(: character-calls (-> Node Path-String Symbol Symbol (Values (Listof Node) Findings (Listof Node))))
(define (character-calls root-node path function helper)
  (define-values (_identity parameters body) (function-parts root-node function))
  (define found (scan-node body (lambda ([name : Node])
                                 (imported? name "engines/racket/character-tabs.rkt" helper path))))
  (unless (= (Findings-references found) 1) (refuse "character helper must have one direct native use"))
  (match (Findings-calls found)
    [(list (list left right))
     (unless (and (identifier? left) (identifier? right)) (refuse "character helper requires actual producer bindings"))
     (values parameters found (list left right))]
    [_ (refuse "character helper native call inventory differs")]))

(: character-target (-> Node Void))
(define (character-target root-node)
  (define path "engines/racket/tabs.rkt")
  (define-values (parameters findings arguments) (character-calls root-node path 'tab-target 'character-tab-offset))
  (define offset (producer-binding findings (car arguments)))
  (define whole (producer-binding findings (cadr arguments)))
  (define-values (contains _parameters _body) (function-parts root-node 'contains-character?))
  (match parameters
    [(list stop widths)
     (define wanted (producer-reference offset 'wanted))
     (unless (builtin? (field-owner (producer-binding findings wanted) tab-stop-layout 'character) stop)
       (refuse "character target must use the actual stop character"))
     (define actual
       (character-producer-shape offset (list (cons widths 'widths) (cons wanted 'wanted)
                                              (cons contains 'contains-character?)) path))
     (unless (equal? actual
                    '(call (letrec (walk (lambda (rest at)
                                          (if (call null? rest) (quote #f)
                                              (if (call contains-character? (call field (call car rest) (quote 1)) wanted)
                                                  at (call walk (call cdr rest)
                                                           (call chk+ at (call field (call car rest) (quote 0)))))))) walk)
                           widths (quote 0)))
       (refuse "character target search must consume actual field spans"))
     (match (nodes whole)
       [(list head _accumulator inner)
        (unless (builtin? head #'base:let-values) (refuse "character whole extent fold differs"))
        (match (nodes inner)
          [(list* next inputs _body)
           (unless (builtin? next #'base:let-values) (refuse "character whole extent iteration differs"))
           (define-values (_iterator input) (one-binding inputs))
           (unless (builtin? input widths) (refuse "character whole extent must consume actual field spans"))]
          [_ (refuse "character whole extent iteration differs")])]
       [_ (refuse "character whole extent fold differs")])
     (define additions (scan-node whole (lambda ([name : Node])
                                         (imported? name "engines/racket/arith.rkt" 'chk+ path))))
     (unless (and (= (Findings-references additions) 1) (= (length (Findings-calls additions)) 1))
       (refuse "character whole extent must use actual checked addition"))]
    [_ (refuse "character target parameter inventory differs")])
  (define source (source-function path 'tab-target))
  (require-source-part source
                       '(define whole
                          (for/fold ([sum : Integer 0]) ([one : tab-span (in-list widths)])
                            (chk+ sum (tab-span-advance one))))
                       "character whole extent producer differs")
  (require-source-part source '(chk- position (character-tab-offset offset whole))
                       "character offset must feed actual target subtraction")
  (define-values (_target _target-parameters target-body) (function-parts root-node 'tab-target))
  (define subtractions (scan-node target-body (lambda ([name : Node])
                                              (imported? name "engines/racket/arith.rkt" 'chk- path))))
  (define consumers
    (filter (lambda ([arguments : (Listof Node)])
              (and (= (length arguments) 2)
                   (= (length (Findings-calls
                               (scan-node (cadr arguments) (lambda ([name : Node])
                                                            (imported? name "engines/racket/character-tabs.rkt"
                                                                       'character-tab-offset path))))) 1)))
            (Findings-calls subtractions)))
  (match consumers
    [(list (list position _offset))
     (unless (builtin? (field-owner (producer-binding findings position) tab-stop-layout 'position)
                       (car parameters))
       (refuse "character target must subtract from the actual stop position"))]
    [_ (refuse "character offset must feed one actual checked subtraction")]))

(: character-exposure (-> Node Void))
(define (character-exposure root-node)
  (define path "engines/racket/compose.rkt")
  (define-values (parameters findings arguments) (character-calls root-node path 'jidori-line 'character-tab-exposure))
  (define-values (_line _line-parameters line-body) (function-parts root-node 'jidori-line))
  (define reservations (Findings-calls (scan-node line-body (lambda ([name : Node])
                                                             (imported? name "engines/racket/jidori-tabs.rkt"
                                                                        'reservation path)))))
  (match reservations
    [(list (list _required _gap exposure))
     (define consumer (scan-node (producer-binding findings exposure)
                                 (lambda ([name : Node])
                                   (imported? name "engines/racket/character-tabs.rkt" 'character-tab-exposure path))))
     (unless (and (= (Findings-references consumer) 1) (= (length (Findings-calls consumer)) 1))
       (refuse "character exposure must feed actual reservation"))]
    [_ (refuse "character reservation consumer inventory differs")])
  (define found (producer-binding findings (car arguments)))
  (define high (producer-binding findings (cadr arguments)))
  (define floor (field-owner high jidori-floor-layout 'high))
  (define at (producer-reference found 'at))
  (unless (builtin? (field-owner (producer-binding findings at) jidori-floor-layout 'tab) floor)
    (refuse "character exposure must use the same reservation floor"))
  (define character (producer-reference found 'character))
  (define field-end (producer-reference found 'field-end))
  (define _stop (field-owner (producer-binding findings character) tab-stop-layout 'character))
  (define environment : ShapeEnvironment
    (append (map (lambda ([name : Node]) : (Pairof Node Shape)
                   (define label (syntax-e name))
                   (if (symbol? label) (cons name label) (refuse "character caller parameter differs"))) parameters)
            (list (cons at 'at) (cons character 'character) (cons field-end 'field-end))))
  (unless (equal? (character-producer-shape found environment path)
                  '(if character
                       (call (letrec (walk (lambda (offset)
                                             (if (call >= offset field-end) (quote #f)
                                                 (if (call member character
                                                           (call string->list
                                                                 (call source-slice (call field para (quote 0))
                                                                       (call field (call vector-ref items (call + first offset)) (quote 1))
                                                                       (call field (call vector-ref items (call + first offset)) (quote 2)))))
                                                     offset (call walk (call add1 offset)))))) walk)
                             (call add1 at))
                       (quote #f)))
    (refuse "character exposure search must consume actual paragraph field"))
  (define-values (line-sign _sign-parameters _sign-body) (function-parts root-node 'line-sign?))
  (unless (equal? (character-producer-shape (producer-binding findings field-end)
                                           (cons (cons line-sign 'line-sign?) environment) path)
                  '(call (letrec (walk (lambda (offset)
                                        (if (let (or-part (call >= offset count))
                                              (if or-part or-part
                                                  (call line-sign? para (call vector-ref items (call + first offset)))))
                                            offset (call walk (call add1 offset))))) walk)
                         (call add1 at)))
    (refuse "character exposure must search the actual tab field boundary")))

(: character-field (-> Node Void))
(define (character-field root-node)
  (define path "engines/racket/compose.rkt")
  (define-values (field parameters body) (function-parts root-node 'string-after))
  (define findings
    (scan-node body (lambda ([name : Node]) (imported-constructor? name tab-span-layout path))))
  (define-values (_walk walk-parameters walk-body) (function-parts root-node 'tab-walk))
  (define targets
    (Findings-calls (scan-node walk-body (lambda ([name : Node])
                                         (imported? name "engines/racket/tabs.rkt" 'tab-target path)))))
  (match (list targets walk-parameters)
    [(list (list (list _stop spans)) (list para items first _last count shaped gaps fixed _indent pads))
     (match (direct-arguments spans field)
       [(list actual-para actual-items actual-first actual-count offset out actual-gaps actual-fixed actual-pads)
        (unless (andmap (lambda ([actual : Node] [expected : Node]) (builtin? actual expected))
                        (list actual-para actual-items actual-first actual-count actual-gaps actual-fixed actual-pads)
                        (list para items first count gaps fixed pads))
          (refuse "character target must receive the actual paragraph field"))
        (unless (and (identifier? offset) (identifier? out))
          (refuse "character target must use actual cursor and advance bindings"))
        (define walk-findings (scan-node walk-body (lambda ([name : Node]) #f)))
        (unless (equal? (character-producer-shape (producer-binding walk-findings out)
                                                 (list (cons shaped 'shaped)) path)
                        '(call vector-copy shaped))
          (refuse "character target must use the actual mutable advance vector"))]
       [_ (refuse "character target field producer arity differs")])]
    [_ (refuse "character target production call inventory differs")])
  (match (Findings-calls findings)
    [(list (list advance text))
     (define environment : ShapeEnvironment
       (map (lambda ([name : Node]) : (Pairof Node Shape)
              (define label (syntax-e name))
              (if (symbol? label) (cons name label) (refuse "character field parameter differs"))) parameters))
     (define one (producer-reference text 'one))
     (define at (producer-reference (producer-binding findings one) 'at))
     (define field-end (producer-reference advance 'field-end?))
     (define extended : ShapeEnvironment
       (append (list (cons one 'one) (cons at 'at) (cons field-end 'field-end?)) environment))
     (unless (and
              (equal? (character-producer-shape (producer-binding findings one) extended path)
                      '(call vector-ref items (call + first at)))
              (equal? (character-producer-shape text extended path)
                      '(call source-slice (call field para (quote 0))
                             (call field one (quote 1)) (call field one (quote 2)))))
       (refuse "character field must preserve actual cluster source intervals"))
     (unless (equal? (character-producer-shape advance extended path)
                     '(call chk- (call chk+ (call chk+ (call vector-ref advances at)
                                                 (call vector-ref gaps (call add1 at)))
                                      (call vector-ref fixed (call add1 at)))
                            (if field-end? (call vector-ref pads (call add1 at)) (quote 0))))
       (refuse "character field must preserve actual advance and boundary pressure"))]
    [_ (refuse "character field span constructor inventory differs")]))

(: character-producers (-> Node Void))
(define (character-producers compose)
  (character-module-shape "engines/racket/character-tabs.rkt")
  (producer-language "engines/racket/tabs.rkt")
  (for ([layout (in-list (list tab-stop-layout tab-span-layout jidori-floor-layout))]) (check-layout layout))
  (define tabs (expanded "engines/racket/tabs.rkt"))
  (define-values (_contains parameters body) (function-parts tabs 'contains-character?))
  (match parameters
    [(list text wanted)
     (unless (equal? (character-producer-shape body (list (cons text 'text) (cons wanted 'wanted))
                                                   "engines/racket/tabs.rkt")
                     '(call (letrec (walk (lambda (index)
                                           (if (call < index (call string-length text))
                                               (let (or-part (call char=? (call string-ref text index) wanted))
                                                 (if or-part or-part (call walk (call fixnum+ index (quote 1)))))
                                               (quote #f)))) walk) (quote 0)))
       (refuse "character membership must inspect actual field text"))]
    [_ (refuse "character membership parameter inventory differs")])
  (character-target tabs)
  (character-exposure compose)
  (character-field compose))

(: annotation-ordinal (-> Node Path-String Symbol RecordLayout Void))
(define (annotation-ordinal root-node path function layout)
  (define source (source-function path function))
  (define loop
    (match source
      [(list 'define _ (list* 'for/list ': _ clauses _)) clauses]
      [_ (refuse "annotation ordinal must come from its actual construct iteration")]))
  (match loop
    [(list (list 'one ': 'construct (list 'in-list '(paragraph-constructs para)))
           '(index : Natural (in-naturals)) '#:when condition)
     (unless (equal? condition
                     (if (eq? function 'ruby-constructs)
                         '(eq? (construct-kind one) 'ruby)
                         '(memq (construct-kind one) '(emphasis-dots script reference-mark))))
       (refuse "annotation iteration must retain its actual eligible construct kinds"))]
    [_ (refuse "annotation ordinal must retain the global declaration sequence before filtering")])
  (define-values (_identity parameters body) (function-parts root-node function))
  (define constructor (local-structure root-node (RecordLayout-name layout)))
  (define findings (scan-node body (lambda ([callee : Node]) (local-constructor? callee constructor))))
  (match (list parameters (Findings-calls findings))
    [(list (list para _rest ...) (list arguments))
     (define index (record-argument arguments layout 'index))
     (unless (and (identifier? index) (eq? (syntax-e index) 'index))
       (refuse "annotation constructor must consume its actual declaration ordinal"))
     (define one (field-owner (record-argument arguments layout 'start) construct-layout 'start))
     (list-iteration-origin one index findings para body)
     (require-shape (record-argument arguments layout 'end) (list (cons one 'one)) path
                    (field-shape 'one construct-layout 'end)
                    "annotation interval must retain its actual construct")
     (define fields (scan-node body (lambda ([callee : Node]) (builtin? callee #'unsafe-struct-ref))))
     (unless (ormap (lambda ([arguments : (Listof Node)])
                     (match arguments
                       [(list owner field)
                        (and (builtin? owner para)
                             (quoted? field (field-index paragraph-layout 'constructs)))]
                       [_ #f])) (Findings-calls fields))
       (refuse "annotation iteration must consume its actual paragraph constructs"))]
    [_ (refuse "annotation ordinal constructor inventory differs")]))

(: optional-binding (-> Findings Node Node))
(define (optional-binding findings name)
  (match (filter (lambda ([entry : (Pairof Node Node)]) (builtin? name (car entry)))
                 (Findings-definitions findings))
    ['() name]
    [(list entry) (cdr entry)]
    [_ (refuse "native iteration alias is ambiguous")]))

(: list-iteration-origin (-> Node (Option Node) Findings Node Node Void))
(define (list-iteration-origin one ordinal findings para root-body)
  (unless (builtin? (field-owner (list-iterator-input one ordinal findings root-body) paragraph-layout 'constructs) para)
    (refuse "annotation iterator must consume the actual paragraph construct list")))

(: list-iterator-input (-> Node (Option Node) Findings Node Node))
(define (list-iterator-input one ordinal findings root-body)
  (define member-value (producer-binding findings one))
  (define list-position
    (match (syntax->list member-value)
      [(list app getter position)
       (unless (and (application? app) (builtin? getter #'unsafe-car) (identifier? position))
         (refuse "annotation iterator must read its actual list member"))
       position]
      [_ (refuse (format "annotation list member producer differs: ~s" (syntax->datum member-value)))]))
  (define counter (and ordinal (optional-binding findings ordinal)))
  (when (and counter (not (identifier? counter)))
    (refuse "annotation ordinal must retain its actual loop counter"))
  (define loops
    (filter-map
     (lambda ([entry : (Pairof Node Node)]) : (Option (List Node (Listof Node) Node))
       (match (syntax->list (cdr entry))
         [(list head parameters body)
          (and (builtin? head #'base:#%plain-lambda)
               (ormap (lambda ([name : Node]) (builtin? name list-position)) (nodes parameters))
               (or (not counter) (ormap (lambda ([name : Node]) (builtin? name counter)) (nodes parameters)))
               (list (car entry) (nodes parameters) body))]
         [_ #f]))
     (Findings-definitions findings)))
  (match loops
    [(list (list loop parameters body))
     (define recursive (Findings-calls (scan-node body (lambda ([name : Node]) (builtin? name loop)))))
     (unless (pair? recursive) (refuse "annotation iterator must retain its actual recurrence"))
     (for ([arguments (in-list recursive)])
       (unless (= (length arguments) (length parameters)) (refuse "annotation iterator recurrence arity differs"))
       (match (syntax->list (optional-binding findings (loop-argument parameters arguments list-position)))
         [(list app tail input)
          (unless (and (application? app) (builtin? tail #'unsafe-cdr) (builtin? input list-position))
            (refuse "annotation iterator must advance through its actual construct tail"))]
         [_ (refuse "annotation list tail recurrence differs")])
       (when counter
         (define next (optional-binding findings (loop-argument parameters arguments counter)))
         (unless (match (syntax->list next)
                       [(list app add input one)
                        (and (application? app) (builtin? add #'base:+) (builtin? input counter) (quoted? one 1))]
                       [(list app add input)
                        (and (application? app) (builtin? add #'base:add1) (builtin? input counter))]
                       [_ #f])
           (refuse "annotation ordinal recurrence must advance by one per declaration"))))
     (define initial
       (let collect : (Listof (Listof Node)) ([node : Node root-body])
         (define parts (syntax->list node))
         (cond
           [(or (not parts) (null? parts) (builtin? (car parts) #'base:quote)) '()]
           [else
            (define here : (Listof (Listof Node))
              (match parts
                [(list* app closure arguments) #:when (application? app)
                 (match (syntax->list closure)
                   [(list head bindings result) #:when (builtin? head #'base:letrec-values)
                    (define-values (name _body) (one-binding bindings))
                    (if (and (builtin? name loop) (builtin? result loop)) (list arguments) '())]
                   [_ '()])]
                [_ '()]))
            (append here (append-map collect parts))])))
     (match initial
       [(list arguments)
        (define input (optional-binding findings (loop-argument parameters arguments list-position)))
        (when counter
          (unless (quoted? (optional-binding findings (loop-argument parameters arguments counter)) 0)
            (refuse "annotation ordinal must start at the original zero declaration")))
        input]
       [_ (refuse (format "annotation iterator initial call inventory differs: ~s / ~s"
                           (map (lambda ([args : (Listof Node)]) (map syntax->datum args)) initial)
                           (map (lambda ([args : (Listof Node)]) (map syntax->datum args)) recursive)))])]
    [_ (refuse "annotation list and ordinal must share their actual loop")]))

(: loop-argument (-> (Listof Node) (Listof Node) Node Node))
(define (loop-argument parameters arguments wanted)
  (unless (= (length parameters) (length arguments)) (refuse "annotation iterator call arity differs"))
  (define pairs : (Listof (Pairof Node Node))
    (map (lambda ([parameter : Node] [argument : Node]) (cons parameter argument)) parameters arguments))
  (match (filter (lambda ([entry : (Pairof Node Node)]) (builtin? wanted (car entry))) pairs)
    [(list entry) (cdr entry)]
    [_ (refuse "annotation iterator parameter binding differs")]))

(: annotation-priority-source (-> Void))
(define (annotation-priority-source)
  (define source (source-function "engines/racket/compose.rkt" 'with-ruby))
  (match source
    [(list 'define '(with-ruby para style items)
           '(define constructs (ruby-constructs para style))
           '(define ornaments (ornament-constructs para))
           (list 'cond '[(null? (paragraph-constructs para)) items]
                 (list* 'else '(define count (vector-length items))
                        '(define marks : (HashTable Natural ruby-mark) (make-hasheqv))
                        ruby-loop (list 'define 'reclassified ': 'Items ruby-classes)
                        (list 'define 'ornamented ornament-classes) remaining)))
     (unless (equal? ruby-loop
                     '(for ([one : ruby (in-list constructs)])
                        (for ([piece : run (in-list (ruby-runs one))] [rank : Natural (in-naturals)])
                          (for ([index : Natural (in-range count)])
                            (define found (vector-ref items index))
                            (define previous (hash-ref marks index #f))
                            (when (and (>= (item-start found) (run-base-start piece))
                                       (< (item-start found) (run-base-end piece))
                                       (annotation-precedes? (eq? (item-kind found) 'tate-chu-yoko)
                                                             (and previous (ruby-index (ruby-mark-construct previous)))
                                                             (ruby-index one)))
                              (hash-set! marks index (ruby-mark one rank)))))))
       (refuse "annotation priority must guard the actual Ruby mark update"))
     (unless (equal? ruby-classes
                     '(for/vector : Items ([one : item (in-vector items)] [index : Natural (in-naturals)])
                        (define found (hash-ref marks index #f))
                        (cond [(not found) one]
                          [else
                           (define construct (ruby-mark-construct found))
                           (struct-copy item one [class (ruby-class-of construct)]
                                        [complex (if (eq? (ruby-kind construct) 'jukugo)
                                                     (group 'ruby (ruby-index construct) #f)
                                                     (group 'ruby (ruby-index construct) (ruby-mark-part found)))])])))
       (refuse "annotation priority must feed the actual Ruby class and complex"))
     (unless (equal? ornament-classes
                     '(normalize-frames
                       para
                       (for/vector : Items ([one : item (in-vector reclassified)] [_index : Natural (in-naturals)])
                         (define found (ornament-containing ornaments (item-start one)))
                         (define previous (item-complex one))
                         (cond
                           [(or (not found)
                                (not (annotation-precedes? (eq? (item-kind one) 'tate-chu-yoko)
                                                          (and previous (group-index previous))
                                                          (ornament-index found)))) one]
                           [else
                            (define name
                              (if (eq? (ornament-kind found) 'emphasis-dots)
                                  (group 'ornament (ornament-index found) (item-start one))
                                  (group 'ornament (ornament-index found) #f)))
                            (struct-copy item one [class (if (eq? (ornament-kind found) 'reference-mark) 20 21)]
                                         [complex name])]))))
       (refuse "annotation priority must guard both the actual ornament class and complex"))
     (unless (and (list? remaining) (pair? remaining)
                  (equal? (last remaining)
                          '(for/vector : Items ([one : item (in-vector ornamented)] [index : Natural (in-naturals)])
                             (struct-copy item one
                                          [separation (hash-ref separations index (lambda () 0))]
                                          [tail (hash-ref tails index (lambda () 0))]
                                          [held-before (hash-ref held-before index (lambda () 0))]
                                          [held-after (hash-ref held-after index (lambda () 0))]
                                          [attachments (reverse (hash-ref attachments index (lambda () '())))]))))
       (refuse "annotation classification must reach the actual returned items"))]
    [_ (refuse "annotation class pipeline must retain its actual producer sequence")])
  (unless (equal? (source-function "engines/racket/compose.rkt" 'ornament-containing)
                  '(define (ornament-containing ornaments offset)
                     (let walk ([rest : (Listof ornament) ornaments])
                       (cond [(null? rest) #f]
                         [(and (>= offset (ornament-start (car rest))) (< offset (ornament-end (car rest)))) (car rest)]
                         [else (walk (cdr rest))]))))
    (refuse "annotation lookup must retain the first matching ornament")))

(: annotation-priority-native (-> Node Void))
(define (annotation-priority-native compose)
  (define path "engines/racket/compose.rkt")
  (define-values (_identity parameters body) (function-parts compose 'with-ruby))
  (define findings (scan-node body (lambda ([callee : Node])
                                    (imported? callee "engines/racket/annotation-order.rkt" 'annotation-precedes? path))))
  (unless (and (= (Findings-references findings) 2) (= (length (Findings-calls findings)) 2))
    (refuse "annotation priority must have exactly two actual native guard uses"))
  (define ruby-classes
    (scan-node body (lambda ([callee : Node]) (imported? callee "engines/racket/ruby.rkt" 'ruby-class-of path))))
  (unless (and (= (Findings-references ruby-classes) 1) (= (length (Findings-calls ruby-classes)) 1))
    (refuse "annotation Ruby replacement must consume its actual class producer"))
  (for ([module '("engines/racket/ruby.rkt" "engines/racket/ornament.rkt")]
        [name '(ruby-constructs ornament-constructs)]
        [wanted (in-list (list (take parameters 2) (list (car parameters))))])
    (define producer (scan-node body (lambda ([callee : Node]) (imported? callee module name path))))
    (match (Findings-calls producer)
      [(list actual)
       (unless (and (= (length actual) (length wanted))
                    (andmap (lambda ([a : Node] [b : Node]) (builtin? a b)) actual wanted))
         (refuse "annotation candidates must use the actual paragraph and style"))]
      [_ (refuse "annotation actual candidate producer inventory differs")]))
  (for ([arguments (in-list (Findings-calls findings))])
    (match arguments
      [(list tcy? previous candidate)
       (define held
         (match (direct-arguments tcy? #'base:eq?)
           [(list kind tag)
            (unless (quoted? tag 'tate-chu-yoko) (refuse "annotation priority must identify actual TCY items"))
            (field-owner kind item-layout 'kind)]
           [_ (refuse "annotation TCY priority flag differs")]))
       (define owner (field-owner candidate ruby-layout 'index))
       (define prior (producer-reference previous 'previous))
       (define environment : ShapeEnvironment
         (list (cons held 'held) (cons owner 'owner) (cons prior 'previous)))
       (cond
         [(eq? (syntax-e owner) 'one)
          (require-shape previous environment path
                         (list 'if 'previous
                               (list 'unsafe-struct-ref (field-shape 'previous ruby-mark-layout 'construct)
                                     (list 'quote (field-index ruby-layout 'index))) '(quote #f))
                         "annotation Ruby priority must compare the actual previous declaration index")
          (match (direct-arguments (producer-binding findings prior) #'base:hash-ref)
            [(list marks index fallback)
             (unless (quoted? fallback #f) (refuse "annotation owner absence must remain distinct from zero"))
             (match (direct-arguments (producer-binding findings held) #'base:vector-ref)
               [(list items at)
                (unless (and (= (length parameters) 3) (builtin? items (caddr parameters)) (builtin? at index))
                  (refuse "annotation priority must use the actual item and mark key"))]
               [_ (refuse "annotation Ruby priority must use its actual item")])
             (define stores
               (filter (lambda ([arguments : (Listof Node)])
                         (match arguments [(list table _key _value) (builtin? table marks)] [_ #f]))
                       (Findings-calls (scan-node body (lambda ([callee : Node]) (builtin? callee #'base:hash-set!))))))
             (match stores
               [(list (list _table key value))
                (unless (builtin? key index) (refuse "annotation mark update must retain the actual item key"))
                (define mark (local-structure compose 'ruby-mark))
                (match (direct-arguments value mark)
                  [(list actual _rank)
                   (unless (builtin? actual owner) (refuse "annotation mark must retain the actual candidate owner"))]
                  [_ (refuse "annotation mark update must store the actual Ruby mark")])
                (annotation-guarded-use body findings #'base:hash-set! (car stores))]
               [_ (refuse "annotation mark update must use the actual standard hash setter")])]
            [_ (refuse "annotation Ruby priority must consume the actual mark lookup")])]
         [(eq? (syntax-e owner) 'found)
          (require-shape previous environment path
                         (list 'if 'previous (field-shape 'previous group-layout 'index) '(quote #f))
                         "annotation ornament priority must compare the actual complex declaration index")
          (require-shape (producer-binding findings prior) environment path
                         (field-shape 'held item-layout 'complex)
                         "annotation ornament priority must consume the actual existing complex")
          (define-values (lookup _arguments _body) (function-parts compose 'ornament-containing))
          (match (direct-arguments (producer-binding findings owner) lookup)
            [(list ornaments offset)
             (unless (builtin? (field-owner offset item-layout 'start) held)
               (refuse "annotation ornament candidate must match the actual item boundary"))
             (match (direct-arguments (producer-binding findings ornaments)
                                      (producer-reference body 'ornament-constructs))
               [(list para)
                (unless (builtin? para (car parameters))
                  (refuse "annotation ornament candidate must use the actual paragraph"))]
               [_ (refuse "annotation ornament candidate producer differs")])]
            [_ (refuse "annotation ornament candidate must use its actual first matching lookup")])]
         [else (refuse "annotation priority must use the actual candidate declaration")])]
      [_ (refuse "annotation priority native guard arity differs")]))
  (define replacements
    (filter (lambda ([arguments : (Listof Node)])
              (match (syntax->list (optional-binding findings (record-argument arguments item-layout 'class)))
                [(list head _condition yes no)
                 (and (builtin? head #'base:if) (quoted? yes 20) (quoted? no 21))]
                [_ #f]))
            (Findings-calls (scan-node body (lambda ([callee : Node]) (imported-constructor? callee item-layout path))))))
  (match replacements
    [(list arguments)
     (define name (optional-binding findings (record-argument arguments item-layout 'complex)))
     (unless (and (identifier? name) (eq? (syntax-e name) 'name))
       (refuse "annotation replacement must update both the actual class and complex"))
     (annotation-guarded-use body findings item-layout arguments)]
    [_ (refuse "annotation ornament class replacement inventory differs")]))

(: annotation-false-values (-> Node Findings (Listof Boolean)))
(define (annotation-false-values node findings)
  (: evaluate (-> Node (Listof (Pairof Node Boolean)) (Listof Boolean)))
  (define (evaluate node assumptions)
    (cond
      [(identifier? node)
       (define known (filter (lambda ([entry : (Pairof Node Boolean)]) (builtin? node (car entry))) assumptions))
       (cond
         [(pair? known) (list (cdar known))]
         [else
          (define value (optional-binding findings node))
          (if (and (not (builtin? node value))
                   (positive? (length (Findings-calls
                                       (scan-node value (lambda ([callee : Node])
                                                          (imported? callee "engines/racket/annotation-order.rkt"
                                                                     'annotation-precedes? "engines/racket/compose.rkt")))))))
              (evaluate value assumptions) '(#t #f))])]
      [else
       (match (syntax->list node)
         [(list head value) #:when (builtin? head #'base:quote)
          (list (not (eq? (syntax-e value) #f)))]
         [(list head _bindings body) #:when (builtin? head #'base:let-values)
          (evaluate body assumptions)]
         [(list head condition yes no) #:when (builtin? head #'base:if)
          (remove-duplicates
           (append-map (lambda ([value : Boolean])
                         (evaluate (if value yes no) (cons (cons condition value) assumptions)))
                       (evaluate condition assumptions)))]
         [(list* app callee _arguments)
          #:when (and (application? app)
                      (imported? callee "engines/racket/annotation-order.rkt" 'annotation-precedes?
                                 "engines/racket/compose.rkt")) '(#f)]
         [(list app operator value) #:when (and (application? app) (builtin? operator #'base:not))
          (map not (evaluate value assumptions))]
         [_ '(#t #f)])]))
  (evaluate node '()))

(: annotation-guarded-use (-> Node Findings (U Node RecordLayout) (Listof Node) Void))
(define (annotation-guarded-use root-node findings callee arguments)
  (: walk (-> Node Boolean Natural))
  (define (walk node excluded?)
    (define parts (syntax->list node))
    (cond
      [(or (not parts) (null? parts) (builtin? (car parts) #'base:quote)) 0]
      [else
       (match parts
         [(list head condition yes no) #:when (builtin? head #'base:if)
          (define values (annotation-false-values condition findings))
          (+ (walk condition excluded?)
             (walk yes (or excluded? (not (member #t values))))
             (walk no (or excluded? (not (member #f values)))))]
         [_
          (define here
            (match parts
              [(list* app target actual)
               (cond
                 [(and (application? app)
                       (if (RecordLayout? callee) (imported-constructor? target callee "engines/racket/compose.rkt")
                           (builtin? target callee))
                       (= (length actual) (length arguments))
                       (andmap (lambda ([a : Node] [b : Node]) (eq? a b)) actual arguments))
                  (unless excluded? (refuse "annotation priority must dominate the actual native replacement"))
                  1]
                 [else 0])]
              [_ 0]))
          (+ here (for/sum : Natural ([part (in-list parts)]) (walk part excluded?)))])]))
  (define hits (walk root-node #f))
  (unless (= hits 1) (refuse "annotation guarded native replacement inventory differs")))

(: annotation-grouping (-> Node Void))
(define (annotation-grouping compose)
  (define path "engines/racket/compose.rkt")
  (unless (equal? (source-function path 'grouping-constructs)
                  '(define (grouping-constructs para)
                     (for/list : (Listof (Pairof Natural construct))
                       ([one : construct (in-list (paragraph-constructs para))]
                        #:when (grouping-construct? (paragraph-writing-mode para) (construct-kind one)))
                       (cons (construct-start one) one))))
    (refuse "grouping admission must guard the actual returned construct"))
  (define-values (grouping parameters body) (function-parts compose 'grouping-constructs))
  (define findings
    (scan-node body (lambda ([callee : Node])
                      (imported? callee "engines/racket/annotation-order.rkt" 'grouping-construct? path))))
  (match (list parameters (Findings-calls findings) (Findings-references findings))
    [(list (list para) (list (list mode kind)) 1)
     (unless (builtin? (field-owner mode paragraph-layout 'writing-mode) para)
       (refuse "grouping admission must use the actual paragraph mode"))
     (define one (field-owner kind construct-layout 'kind))
     (unless (eq? (syntax-e one) 'one) (refuse "grouping admission must use its actual construct kind"))
     (list-iteration-origin one #f findings para body)]
    [_ (refuse "grouping admission native call inventory differs")])
  (define source (source-function path 'items-of))
  (unless (equal? source
                  '(define (items-of para style)
                     (define clusters (paragraph-clusters para))
                     (define count (vector-length clusters))
                     (define formulae (formula-constructs para))
                     (define runs (grouping-constructs para))
                     (define built : (Listof item)
                       (let walk ([index : Natural 0] [next : Natural 0])
                         (cond
                           [(>= index count) '()]
                           [else
                            (define found (assv (cluster-start (vector-ref clusters index)) runs))
                            (cond
                              [found
                               (define inside (indices-before clusters index (construct-end (cdr found))))
                               (define held : (Listof cluster)
                                 (for/list : (Listof cluster) ([at : Natural (in-list inside)])
                                   (vector-ref clusters at)))
                               (define grouped
                                 (if (eq? (construct-kind (cdr found)) 'furiwake)
                                     (furiwake-item para style (cdr found) held inside next formulae)
                                     (run-item para held inside next)))
                               (cons grouped (walk (+ index (length inside)) (add1 next)))]
                              [else
                               (cons (plain-item para style (vector-ref clusters index) index formulae)
                                     (walk (add1 index) (add1 next)))])])))
                     (list->vector built)))
    (refuse "grouping consumer must return the actual built group lookup path"))
  (require-source-part source '(define runs (grouping-constructs para))
                       "grouping admission must produce the actual item groups")
  (require-source-part source '(define found (assv (cluster-start (vector-ref clusters index)) runs))
                       "grouping admission must feed the actual group lookup")
  (define-values (_items arguments item-body) (function-parts compose 'items-of))
  (define item-findings (scan-node item-body (lambda ([callee : Node]) (builtin? callee grouping))))
  (match (direct-arguments (returned-expression item-body) #'base:list->vector)
    [(list built)
     (define produced (producer-binding item-findings built))
     (define lookups (Findings-calls (scan-node produced (lambda ([callee : Node]) (builtin? callee #'base:assv)))))
     (match lookups
       [(list (list _boundary runs))
        (match (direct-arguments (producer-binding item-findings runs) grouping)
          [(list para)
           (unless (builtin? para (car arguments)) (refuse "grouping lookup must consume its actual paragraph"))]
          [_ (refuse "grouping lookup must consume its actual admitted construct list")])]
       [_ (refuse "grouping return must retain its actual standard group lookup")])]
    [_ (refuse "grouping consumer must return the actual standard vector of built items")])
  (match (list arguments (Findings-calls (scan-node item-body (lambda ([callee : Node]) (builtin? callee grouping)))))
    [(list (list para _style) (list (list actual)))
     (unless (builtin? para actual) (refuse "item grouping must consume its actual paragraph"))]
    [_ (refuse "item grouping native consumer differs")]))

(: returned-expression (-> Node Node))
(define (returned-expression node)
  (match (syntax->list node)
    [(list head _bindings body)
     #:when (or (builtin? head #'base:let-values) (builtin? head #'base:letrec-values))
     (returned-expression body)]
    [(list* head body) #:when (and (builtin? head #'base:begin) (pair? body))
     (returned-expression (last body))]
    [_ node]))

(: annotation-producers (-> Void))
(define (annotation-producers)
  (for ([path '("engines/racket/compose.rkt" "engines/racket/ruby.rkt"
                "engines/racket/ornament.rkt" "engines/racket/model.rkt")]) (producer-language path))
  (for ([layout (in-list (list paragraph-layout item-layout ruby-layout ornament-layout ruby-mark-layout
                              group-layout construct-layout line-layout))]) (check-layout layout))
  (define ruby (expanded "engines/racket/ruby.rkt"))
  (define ornament (expanded "engines/racket/ornament.rkt"))
  (annotation-ordinal ruby "engines/racket/ruby.rkt" 'ruby-constructs ruby-layout)
  (annotation-ordinal ornament "engines/racket/ornament.rkt" 'ornament-constructs ornament-layout)
  (annotation-priority-source)
  (define compose (expanded "engines/racket/compose.rkt"))
  (annotation-priority-native compose)
  (annotation-grouping compose)
  (annotation-attachments compose))

(: depth-seed (-> Node Node Symbol))
(define (depth-seed rhs paragraph)
  (define extent-layout (RecordLayout "engines/racket/model.rkt" 'extent '(inline block)))
  (check-layout extent-layout)
  (match (nodes rhs)
    [(list outer bindings _loop)
     (unless (builtin? outer #'base:let-values) (refuse "line depth fold initializer differs"))
     (define-values (_acc initial) (one-binding bindings))
     (define seed (shape initial (list (cons paragraph 'para)) "engines/racket/compose.rkt"))
     (cond
       [(equal? seed '(quote 0)) 'zero]
       [(equal? seed (list 'unsafe-struct-ref (field-shape 'para paragraph-layout 'size)
                           (list 'quote (field-index extent-layout 'block)))) 'paragraph]
       [else (refuse "line depth must start from the paragraph block axis")])]
    [_ (refuse "line depth fold bindings differ")]))

(: depth-operator (-> Node Symbol))
(define (depth-operator fold)
  (define maxima (scan-node fold (lambda ([id : Node]) (builtin? id #'base:max))))
  (define minima (scan-node fold (lambda ([id : Node]) (builtin? id #'base:min))))
  (match (list (Findings-calls maxima) (Findings-calls minima))
    [(list (list (list _acc _depth)) '()) 'max]
    [(list '() (list (list _acc _depth))) 'min]
    [_ (refuse "line depth must use one native binary reduction")]))

(: line-depth (-> Node Void))
(define (line-depth compose)
  (define path "engines/racket/compose.rkt")
  (check-layout paragraph-layout)
  (check-layout line-layout)
  (define-values (_identity parameters body) (function-parts compose 'lay-out))
  (define constructor (local-structure compose 'line))
  (define findings (scan-node body (lambda ([callee : Node]) (local-constructor? callee constructor))))
  (match (list parameters (Findings-calls findings))
    [(list (list para _style _items breaks _alignment _short) (list arguments))
     (annotation-line-result body findings constructor arguments breaks)
     (define returned (producer-binding findings (record-argument arguments line-layout 'block-extent)))
     (match (nodes returned)
       [(list app sum before after)
        (unless (and (application? app) (imported? sum "engines/racket/arith.rkt" 'chk+ path)
                     (builtin? after (car (named-producer-binding findings 'annotation-room))))
          (refuse "returned line must add the annotation band to its body"))
        (define reduction (producer-binding findings before))
        (define start (depth-seed reduction para))
        (define op (depth-operator reduction))
        (define initial (if (eq? start 'paragraph) '(extent-block (paragraph-size para)) 0))
        (define expected
          `(define body-depth
             (for/fold ([most : Integer ,initial]) ([offset : Natural (in-range span)])
               (define one (vector-ref items (+ first offset)))
               (define found (hash-ref spots (+ first offset) #f))
               (,op most
                    (cond
                      [found
                       (if (= (+ first offset) (spot-run found))
                           (extent-block (paragraph-size para))
                           0)]
                      [else (block-room one)])))))
        (require-source-part (source-function path 'lay-out) expected "line depth reduction differs")
        (source-binding-origin path expected findings before)
        (printf "depth\t~a\t~a\n" start op)]
       [_ (refuse "line depth does not reach the constructed line")])]
    [_ (refuse "line depth caller differs")]))

(: annotation-attachments (-> Node Void))
(define (annotation-attachments compose)
  (define path "engines/racket/compose.rkt")
  (define-values (_identity parameters body) (function-parts compose 'lay-out))
  (define breaks
    (match parameters
      [(list _para _style _items ranges _alignment _short) ranges]
      [_ (refuse "attachment layout parameter inventory differs")]))
  (define constructor (local-structure compose 'line))
  (define findings (scan-node body (lambda ([callee : Node]) (local-constructor? callee constructor))))
  (match (Findings-calls findings)
    [(list arguments)
     (annotation-line-result body findings constructor arguments breaks)
     (define ordered (optional-binding findings (record-argument arguments line-layout 'attachments)))
     (match (annotation-sort-arguments ordered findings)
       [(list marks callback)
        (unless (and (identifier? marks) (eq? (syntax-e marks) 'marks))
          (refuse "returned attachments must sort the actual shifted annotation list"))
        (annotation-marks compose findings marks)
        (match (syntax->list callback)
          [(list head parameters comparator)
           (unless (builtin? head #'base:#%plain-lambda) (refuse "attachment comparator must be its actual callback"))
           (match (nodes parameters)
             [(list before after)
              (define environment : ShapeEnvironment (list (cons before 'before) (cons after 'after)))
              (require-shape comparator environment path
                             (list 'annotation-precedes? '(quote #f)
                                   (field-shape 'after attached-layout 'construct)
                                   (field-shape 'before attached-layout 'construct))
                             "attachment comparator must use actual before and after construct ordinals")]
             [_ (refuse "attachment comparator callback arity differs")])]
          [_ (refuse "attachment comparator callback expression differs")])]
       [_ (refuse "returned attachments must use the actual stable annotation comparator")])]
    [_ (refuse "returned attachment line constructor inventory differs")]))

(: annotation-marks (-> Node Findings Node Void))
(define (annotation-marks compose findings marks)
  (define-values (_layout parameters _layout-body) (function-parts compose 'lay-out))
  (require-source-part
   (source-function "engines/racket/compose.rkt" 'lay-out)
   '(define-values (raw-placements raw-marks)
      (place para style items first last found origin block-origin body-depth))
   "attachment sort must consume its actual placement outputs")
  (require-source-part
   (source-function "engines/racket/compose.rkt" 'lay-out)
   '(define block-extent (chk+ body-depth annotation-room))
   "line depth must reserve the annotation band exactly once")
  (define expected-marks
    '(define marks : (Listof attached)
      (if (zero? shift)
          raw-marks
          (for/list : (Listof attached) ([found : attached (in-list raw-marks)])
            (struct-copy attached found [block (chk+ (attached-block found) shift)])))))
  (require-source-part
   (source-function "engines/racket/compose.rkt" 'lay-out) expected-marks
   "attachment sort must preserve its actual shifted marks producer")
  (source-binding-origin "engines/racket/compose.rkt" expected-marks findings marks)
  (match (syntax->list (producer-binding findings marks))
    [(list head condition raw shifted)
     (unless (builtin? head #'base:if) (refuse "attachment sort must consume its actual shifted marks binding"))
     (define shift
       (match (direct-arguments condition #'base:zero?)
         [(list one) one] [_ (refuse "attachment mark shift condition differs")]))
     (define groups
       (filter (lambda ([entry : (Pairof (Listof Node) Node)])
                 (ormap (lambda ([name : Node]) (builtin? raw name)) (car entry)))
               (Findings-groups findings)))
     (define-values (place _parameters _body) (function-parts compose 'place))
     (match groups
       [(list entry)
        (match (car entry)
          [(list _placements raw-output)
           (unless (builtin? raw raw-output) (refuse "attachment sort must retain the actual marks output position"))]
          [_ (refuse "attachment marks output inventory differs")])
        (match (direct-arguments (cdr entry) place)
          [(list actual-para actual-style actual-items _rest ...)
           (unless (and (builtin? actual-para (car parameters))
                        (builtin? actual-style (cadr parameters))
                        (builtin? actual-items (caddr parameters)))
             (refuse "attachment placement must consume the actual paragraph style and items"))]
          [_ (refuse "attachment sort must consume its actual placement producer")])]
       [_ (refuse "attachment raw marks binding differs")])
     (define copies (Findings-calls (scan-node shifted (lambda ([callee : Node])
                                                       (local-constructor? callee (local-structure compose 'attached))))))
     (match copies
       [(list arguments)
        (define held (field-owner (optional-binding findings (record-argument arguments attached-layout 'construct))
                                  attached-layout 'construct))
        (define alias (optional-binding findings held))
        (define member (if (identifier? alias) alias held))
        (unless (builtin? (list-iterator-input member #f findings shifted) raw)
          (refuse "attachment mark shift must iterate the actual raw annotation list"))
        (for ([field '(start end inline advance size writing-mode transform symbol)])
          (unless (builtin? (field-owner (optional-binding findings (record-argument arguments attached-layout field))
                                        attached-layout field) held)
            (refuse "attachment mark shift must preserve actual annotation fields")))
        (define shifted-block (optional-binding findings (record-argument arguments attached-layout 'block)))
        (match (syntax->list shifted-block)
          [(list app add block delta)
           (unless (and (application? app) (imported? add "engines/racket/arith.rkt" 'chk+ "engines/racket/compose.rkt")
                        (builtin? (field-owner block attached-layout 'block) member) (builtin? shift delta))
             (refuse "attachment mark shift must consume its actual annotation block and shift"))]
          [_ (refuse "attachment mark block shift expression differs")])]
       [_ (refuse "attachment shifted mark constructor inventory differs")])]
    [_ (refuse "attachment sort must consume its actual shifted marks binding")]))

(: source-binding-origin (-> Path-String Any Findings Node Void))
(define (source-binding-origin path expected findings name)
  (define declarations : (Listof Node)
    (let collect : (Listof Node) ([nodes : (Listof Node) (source-nodes path)])
      (append-map
       (lambda ([node : Node]) : (Listof Node)
         (define parts (syntax->list node))
         (cond
           [(equal? (syntax->datum node) expected)
            (match parts [(list* _head binding _) (list binding)] [_ (refuse "source binding declaration differs")])]
           [(or (not parts) (null? parts) (eq? (syntax-e (car parts)) 'quote)) '()]
           [else (collect parts)])) nodes)))
  (define actual
    (match (filter (lambda ([entry : (Pairof Node Node)]) (builtin? name (car entry)))
                   (Findings-definitions findings))
      [(list entry) (car entry)] [_ (refuse "native source binding absent or ambiguous")]))
  (match declarations
    [(list declared)
     (unless (and (syntax-position declared) (equal? (syntax-position actual) (syntax-position declared))
                  (equal? (syntax-source actual) (syntax-source declared))
                  (equal? (syntax-span actual) (syntax-span declared)))
       (refuse "attachment sort must consume the actual checked marks declaration"))]
    [_ (refuse "checked attachment marks declaration absent or ambiguous")]))

(: annotation-line-result (-> Node Findings Node (Listof Node) Node Void))
(define (annotation-line-result body findings constructor arguments breaks)
  (define lines
    (filter (lambda ([entry : (Pairof Node Node)])
              (match (syntax->list (returned-expression (cdr entry)))
                [(list* app callee actual)
                 (and (application? app) (builtin? callee constructor) (= (length actual) (length arguments))
                      (andmap (lambda ([a : Node] [b : Node]) (eq? a b)) actual arguments))]
                [_ #f]))
            (Findings-definitions findings)))
  (define one (match lines [(list entry) (car entry)] [_ (refuse "sorted attachment line must retain its actual result binding")]))
  (define loops
    (filter-map (lambda ([entry : (Pairof Node Node)]) : (Option (List Node (Listof Node) Node))
                  (match (syntax->list (cdr entry))
                    [(list head parameters loop-body)
                     (and (builtin? head #'base:#%plain-lambda) (eq? (syntax-e (car entry)) 'walk)
                          (list (car entry) (nodes parameters) loop-body))]
                    [_ #f]))
                (Findings-definitions findings)))
  (match loops
    [(list (list walk parameters loop-body))
     (define accumulated
       (match (filter (lambda ([name : Node]) (eq? (syntax-e name) 'lines)) parameters)
         [(list name) name] [_ (refuse "sorted attachment line accumulator differs")]))
     (define remaining
       (match (filter (lambda ([name : Node]) (eq? (syntax-e name) 'rest)) parameters)
         [(list name) name] [_ (refuse "sorted attachment remaining ranges differ")]))
     (define branches
       (match (syntax->list (returned-expression loop-body))
         [(list head condition completed continue)
          (unless (builtin? head #'base:if) (refuse "returned line completion branch differs"))
          (match (syntax->list (optional-binding findings condition))
            [(list app empty? actual)
             (unless (and (application? app) (builtin? empty? #'base:null?) (builtin? actual remaining))
               (refuse "sorted attachment completion must test its actual remaining ranges"))]
            [_ (refuse "sorted attachment completion must test its actual remaining ranges")])
          (cons completed continue)]
         [_ (refuse "returned line completion expression differs")]))
     (define calls (Findings-calls (scan-node loop-body (lambda ([name : Node]) (builtin? name walk)))))
     (match calls
       [(list call)
        (match (syntax->list (optional-binding findings (loop-argument parameters call remaining)))
          [(list app tail previous)
           (unless (and (application? app) (or (builtin? tail #'base:cdr) (builtin? tail #'unsafe-cdr))
                        (builtin? previous remaining))
             (refuse "sorted attachment recurrence must consume its actual remaining ranges"))]
          [_ (refuse "sorted attachment recurrence must consume its actual remaining ranges")])
        (match (direct-arguments (optional-binding findings (loop-argument parameters call accumulated)) #'base:cons)
          [(list current previous)
           (unless (and (builtin? current one) (builtin? previous accumulated))
             (refuse "returned line list must consume the actual sorted attachment line"))]
          [_ (refuse "returned line list must consume the actual sorted attachment line")])]
       [_ (refuse "returned line recurrence inventory differs")])
     (match (syntax->list (returned-expression body))
       [(list* app closure initial)
        (unless (application? app) (refuse "returned line walk application differs"))
        (match (syntax->list closure)
          [(list head bindings result)
           (unless (builtin? head #'base:letrec-values) (refuse "returned line walk closure differs"))
           (define-values (name _value) (one-binding bindings))
           (unless (and (builtin? name walk) (builtin? result walk))
             (refuse "layout must return the actual sorted line walk"))
           (unless (quoted? (loop-argument parameters initial accumulated) '())
             (refuse "returned line walk must start with its actual empty accumulator"))
           (unless (builtin? (optional-binding findings (loop-argument parameters initial remaining)) breaks)
             (refuse "sorted attachment walk must consume its actual layout break ranges"))]
          [_ (refuse "returned line walk closure expression differs")])]
       [_ (refuse "layout must return the actual sorted line walk")])
     (define results
       (begin
         (match (syntax->list (returned-expression (cdr branches)))
           [(list* app target returned)
            (unless (and (application? app) (builtin? target walk)
                         (match calls
                           [(list call)
                            (and (= (length returned) (length call))
                                 (andmap (lambda ([a : Node] [b : Node]) (eq? a b)) returned call))]
                           [_ #f]))
              (refuse "layout must return its actual sorted line recurrence"))]
           [_ (refuse "layout must return its actual sorted line recurrence")])
         (direct-arguments (returned-expression (car branches)) #'base:values)))
     (match results
       [(list held _notes)
        (match (direct-arguments (optional-binding findings held) #'base:reverse)
          [(list actual)
           (unless (builtin? actual accumulated) (refuse "layout must return its actual accumulated sorted lines"))]
          [_ (refuse "layout must return its actual standard line reversal")])]
       [_ (refuse "returned line completion inventory differs")])]
    [_ (refuse "returned line walk binding inventory differs")]))

(: annotation-sort-arguments (-> Node Findings (Listof Node)))
(define (annotation-sort-arguments node findings)
  (define standard
    (parameterize ([current-namespace (make-base-namespace)])
      (expand #'(base:sort '() (base:lambda (before after) #f)))))
  (: branches (-> Node (Values Node Node Node Node Node)))
  (define (branches expression)
    (match (syntax->list (returned-expression expression))
      [(list head condition fast slow) #:when (builtin? head #'base:if)
       (match (list (nodes fast) (nodes slow))
         [(list (list app fast-id key cache input callback) (list call slow-id slow-input slow-callback))
          (unless (and (application? app) (application? call) (quoted? key #f) (quoted? cache #f)
                       (builtin? input slow-input) (builtin? callback slow-callback))
            (refuse "returned attachments must use the actual stable annotation comparator"))
          (match (syntax->list condition)
            [(list app constant? reference)
             (unless (and (application? app) (builtin? constant? #'base:variable-reference-constant?))
               (refuse "attachment sort must use the actual standard dispatch"))
             (match (syntax->list reference)
               [(list operator public)
                (unless (and (builtin? operator #'base:#%variable-reference) (builtin? public slow-id))
                  (refuse "attachment sort dispatch must retain its actual public procedure"))]
               [_ (refuse "attachment sort dispatch reference differs")])]
            [_ (refuse "attachment sort dispatch expression differs")])
          (values fast-id slow-id condition input callback)]
         [_ (refuse "returned attachments must use the actual stable annotation comparator")])]
      [_ (refuse "returned attachments must use the actual stable annotation comparator")]))
  (define-values (fast slow _condition input callback) (branches node))
  (define-values (standard-fast standard-slow _standard-condition _input _callback) (branches standard))
  (unless (and (builtin? fast standard-fast) (builtin? slow standard-slow))
    (refuse "attachment sort must retain the actual standard procedure bindings"))
  (list (optional-binding findings input) (optional-binding findings callback)))

(: main (-> Path-String Void))
(define (main path)
  (unless (equal? (version) "9.3") (refuse "expected Racket 9.3"))
  (module-shape path)
  (match (nodes (expanded path))
    [(list module name language module-body)
     (let ([definitions
            (filter-map
             (lambda ([form : Node]) : (Option Node)
               (match (nodes form)
                 [(list head names body)
                  (and (builtin? head #'base:define-values)
                       (match (nodes names)
                         [(list name) (and (eq? (syntax-e name) 'reservation) body)]
                         [_ #f]))]
                 [_ #f]))
             (cdr (nodes module-body)))])
       (unless (= (length definitions) 1) (refuse "reservation binding absent or ambiguous"))
       (match (nodes (car definitions))
         [(list lambda arguments body)
          (unless (builtin? lambda #'base:#%plain-lambda) (refuse "reservation lambda differs"))
          (match (nodes arguments)
            [(list required gap exposure)
             (for ([kind '(unaffected whole half-even half-odd)]
                   [name '(unaffected whole even odd)])
               (printf "~a\t~a\n" name
                       (term body (list (cons required "required")
                                        (cons gap "gap")
                                        (cons exposure kind)))))]
            [_ (refuse "reservation parameters differ")])]
         [_ (refuse "reservation lambda differs")]))]
    [_ (refuse "expanded module differs")]))

(module+ main
 (match (vector->list (current-command-line-arguments))
  [(list "graph") (graph)]
  [(list "ruby" path)
   (ruby-module-shape path)
   (module-shape "engines/racket/jidori-tabs.rkt")
   (ruby-producers)
   (ruby-main path)]
  [(list "ruby-producers") (ruby-producers)]
  [(list "character" path) (character-main path)]
  [(list "line-depth") (line-depth (expanded "engines/racket/compose.rkt"))]
  [(list "annotation-order-leaf" path) (annotation-main path)]
  [(list "annotation-order" path) (annotation-producers) (annotation-main path)]
  [(list "character-producers") (character-producers (expanded "engines/racket/compose.rkt"))]
  [(list path source) (module-shape path) (caller path source) (main path)]
  [_ (refuse "usage: frontend.rkt SOURCE CALLER")]))
