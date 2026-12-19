#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require (only-in '#%kernel [exn:fail kernel-failure] [apply kernel-apply])
         (only-in racket/vector vector-member)
         (only-in racket/match/runtime match:error syntax-srclocs)
         (only-in racket/unsafe/undefined unsafe-undefined)
         racket/match racket/list (only-in '#%paramz break-enabled-key parameterization-key extend-parameterization) (prefix-in base: racket/base)
         (only-in racket/unsafe/ops unsafe-fx- unsafe-fx+ unsafe-fx= unsafe-string-length unsafe-bytes-length unsafe-bytes-ref unsafe-vector-length unsafe-struct-ref unsafe-car unsafe-cdr
                  unsafe-fx< unsafe-fx> unsafe-fx>= unsafe-fxmax unsafe-fx* unsafe-vector-set! unsafe-vector-ref unsafe-vector*-length unsafe-vector*-ref)
         "frontend.rkt")

(define main-path "engines/racket/main.rkt")
(define protocol-path "engines/racket/protocol.rkt")
(define json-path "engines/racket/json.rkt")

(: reject (-> Any Nothing))
(define (reject context) (refuse (format "reader expression differs at ~a" context)))

(: definition (-> Node Symbol (Pairof Node Node)))
(define (definition root name)
  (match (functions-in root (list name))
    [(list item) item]
    [_ (reject name)]))

(define-type Operands (HashTable Symbol Natural))

;;; Each lexical role first appears at its binder and must keep that binding throughout the expression.
(: check (->* (Node Path-String Node Any) (Operands) Void))
(define (check root path expression expected [limits (ann (make-hasheq) Operands)])
  (define roles : (HashTable Symbol Node) (make-hasheq))
  (: visit (-> Node Any Void))
  (define (visit actual pattern)
    (match pattern
      [(? identifier? operator)
       (unless (builtin? actual operator) (reject (syntax-e operator)))]
      ['app (unless (application? actual) (reject pattern))]
      [(list 'variadic first tail)
       (match (syntax-e actual)
         [(cons (? identifier? head) (? identifier? rest))
          (visit head first)
          (visit rest tail)]
         [_ (reject 'rest)])]
      [(list 'literal value)
       (unless (and (syntax->list actual) (quoted? actual value)) (reject pattern))]
      [(list 'scalar (? symbol? role))
       (match (nodes actual)
         [(list head value)
          (define ch (syntax-e value))
          (unless (and (builtin? head #'base:quote) (char? ch)) (reject role))
          (hash-set! limits role (char->integer ch))]
         [_ (reject role)])]
      [(list 'json-guard (? symbol? role))
       (define-values (rank form) (json-guard root actual))
       (hash-set! limits role rank)
       (visit actual form)]
      [(list 'presence condition failure)
       (match (nodes actual)
         [(list _ _ yes _)
          (define paired?
            (match (nodes yes)
              [(list head op) (and (application? head) (builtin? op #'base:void))]
              [_ #f]))
          (define pass `(app ,#'base:void))
          (visit actual `(,#'base:if ,condition ,(if paired? pass failure) ,(if paired? failure pass)))
          (hash-set! limits 'pair (if paired? 1 0))]
         [_ (reject 'presence)])]
      ['line-extent
       (define length? (builtin? actual (car (definition root 'recorded-length))))
       (unless (or length? (builtin? actual (car (definition root 'recorded-positive))))
         (reject 'line-extent))
       (hash-set! limits 'line (if length? 0 1))]
      ['leading-rule
       (unless (or (quoted? actual #t) (quoted? actual #f)) (reject pattern))
       (hash-set! limits 'leading (if (quoted? actual #t) 0 1))]
      [(list 'page-coordinate (? symbol? coordinate) vertical horizontal)
       (match (nodes actual)
         [(list head guard selected ordinary)
          (visit head #'base:if)
          (visit guard 'vertical?)
          (visit ordinary horizontal)
          (define reversed? (builtin? selected ordinary))
          (visit selected (if reversed? horizontal vertical))
          (hash-set! limits coordinate (if reversed? 1 0))]
         [_ (reject coordinate)])]
      ['column-limit
       (match (nodes actual)
         [(list head op index count)
          (define inclusive? (builtin? op #'base:<=))
          (unless (and (application? head) (or inclusive? (builtin? op #'base:<))) (reject pattern))
          (visit index `(app (local result-index) row (literal column)))
          (visit count `(app (external ,model-path page-grid-columns) layout))
          (hash-set! limits 'column (if inclusive? 1 0))]
         [_ (reject pattern)])]
      ['first-separator
       (define flipped? (not (identifier? actual)))
       (visit actual (if flipped? `(app ,#'base:not moved?) 'moved?))
       (hash-set! limits 'separator (if flipped? 1 0))]
      ['blank-label
       (define blank?
         (match (nodes actual)
           [(list head op _) (and (application? head) (builtin? op #'base:null?))]
           [_ #f]))
       (visit actual `(app ,(if blank? #'base:null? #'base:pair?) (app (local result-array) page (literal columns))))
       (hash-set! limits 'label (if blank? 1 0))]
      [(or 'heading-start 'empty-spreads)
       (define reversed?
         (match (nodes actual)
           [(list head op _) (and (application? head) (builtin? op #'base:not))]
           [_ #f]))
       (define heading? (eq? pattern 'heading-start))
       (define test (if heading? `(app ,#'base:zero? start) `(app ,#'base:null? spreads)))
       (visit actual (if reversed? `(app ,#'base:not ,test) test))
       (hash-set! limits (if heading? 'heading 'spread) (if reversed? 1 0))]
      ['match-location
       (match (nodes actual)
         [(list head label)
          (unless (and (builtin? head #'base:quote-syntax) (eq? (syntax-e label) 'srcloc)) (reject pattern))]
         [_ (reject pattern)])]
      [(list 'page-closure (? exact-nonnegative-integer? arity))
       (match (nodes actual)
         [(list head params _)
          (visit head #'base:#%plain-lambda)
          (visit params (build-list arity (lambda ([i : Natural]) (gensym 'argument))))]
         [_ (reject 'page-closure)])]
      [(list 'signature type)
       (match (nodes actual)
         [(list head declaration scope)
          (unless (and (builtin? head #'base:quote-syntax)
                       (equal? (syntax->datum declaration) type)
                       (eq? (syntax-e scope) '#:local))
            (reject 'declaration))]
         [_ (reject 'declaration)])]
      [(list 'datum value)
       (match (nodes actual)
         [(list head literal)
          (unless (and (builtin? head #'base:quote) (equal? (syntax->datum literal) value)) (reject 'constant))]
         [_ (reject 'constant)])]
      [(list 'natural (? symbol? role))
       (match (nodes actual)
         [(list head value)
          (define n (syntax-e value))
          (unless (and (builtin? head #'base:quote) (exact-nonnegative-integer? n)) (reject role))
          (hash-set! limits role n)]
         [_ (reject role)])]
      [(list 'local (? symbol? name))
       (unless (builtin? actual (car (definition root name))) (reject name))]
      [(list 'external (? string? file) (? symbol? name))
       (unless (imported? actual file name path) (reject name))]
      [(? symbol? role)
       (unless (and (identifier? actual) (eq? 'lexical (identifier-binding actual)))
         (reject role))
       (define bound (hash-ref roles role #f))
       (if bound
           (unless (builtin? actual bound) (reject role))
           (hash-set! roles role actual))]
      [(? list? items)
       (define parts (or (syntax->list actual) (reject (syntax->datum actual))))
       (unless (= (length items) (length parts)) (reject (syntax->datum actual)))
       (for ([part (in-list parts)] [item (in-list items)]) (visit part item))]
      [_ (reject pattern)]))
  (visit expression expected))

(: comparison (-> Node Node Char))
(define (comparison input expression)
  (match (nodes expression)
    [(list app op character literal)
     (unless (and (application? app) (builtin? op #'base:char=?) (builtin? input character))
       (reject 'char=?))
     (match (nodes literal)
       [(list head value)
        (define ch (syntax-e value))
        (if (and (builtin? head #'base:quote) (char? ch)) ch (reject 'literal))]
       [_ (reject 'character)])]
    [_ (reject 'comparison)]))

(: alphabet (-> Node Node (Listof Char)))
(define (alphabet input body)
  (match (nodes body)
    [(list head bindings conditional)
     #:when (builtin? head #'base:let-values)
     (define-values (part test) (one-binding bindings))
     (match (nodes conditional)
       [(list branch condition success rest)
        (unless (and (builtin? branch #'base:if) (builtin? condition part) (builtin? success part))
          (reject 'disjunction))
        (cons (comparison input test) (alphabet input rest))]
       [_ (reject 'condition)])]
    [_ (list (comparison input body))]))

(: characters (-> Node (Listof Char)))
(define (characters root)
  (check root json-path (cdr (definition root 'json-blank?))
         `(,#'base:#%plain-lambda (text)
            (app ,#'base:= (app (local skip-whitespace) text (literal 0))
                 (app ,#'unsafe-string-length text))))
  (check root json-path (cdr (definition root 'skip-whitespace))
         `(,#'base:#%plain-lambda (text start)
            (app (,#'base:letrec-values
                  (((loop)
                    (,#'base:#%plain-lambda (at)
                     (,#'base:if
                      (,#'base:if (app ,#'base:< at (app ,#'unsafe-string-length text))
                       (app (local whitespace?) (app ,#'base:string-ref text at))
                       (literal #f))
                      (app loop (app ,#'unsafe-fx+ at (literal 1)))
                      at)))) loop)
                 start)))
  (define-values (_test arguments body) (function-parts root 'whitespace?))
  (match arguments
    [(list input) (alphabet input body)]
    [_ (reject 'whitespace?)]))

(: formatting (->* (Node Path-String) (Symbol) Void))
(define (formatting root path [name 'fail])
  (check root path (cdr (definition root name))
         `(,#'base:#%plain-lambda (variadic template arguments)
            (app ,#'base:raise
                 (app ,#'kernel-failure (app ,#'kernel-apply ,#'base:format template arguments)
                      (app ,#'base:current-continuation-marks))))))

;;; Match the generated descriptor, parent and selectors before using a constructor in a request.
(: request-record (->* (Node Symbol (Option Node) (Listof Symbol)) (Path-String) (Values Node Node Node)))
(define (request-record root name parent fields [path protocol-path])
  (define-values (descriptor build predicate _) (record-fields root name parent fields path))
  (values descriptor build predicate))

;;; Keep the resolved accessor bindings when a procedure receives a selector as an argument.
(: record-fields (-> Node Symbol (Option Node) (Listof Symbol) Path-String (Values Node Node Node (Listof Node))))
(define (record-fields root name parent fields path)
  (define (tag [suffix : String]) (string->symbol (string-append (symbol->string name) suffix)))
  (define descriptor (string->symbol (format "struct:~a" name)))
  (define groups
    (for/list : Definitions ([form (in-list (cdr (nodes (last (nodes root)))))]
                             #:when (match (nodes form)
                                      [(list head names _)
                                       (and (builtin? head #'base:define-values)
                                            (pair? (nodes names))
                                            (eq? descriptor (syntax-e (car (nodes names)))))]
                                      [_ #f]))
      (cons (cadr (nodes form)) (last (nodes form)))))
  (match groups
    [(list (cons names expression))
     (define count (length fields))
     (define accessors
       (for/list : (Listof Any) ([field (in-list fields)] [i (in-naturals)])
         `(app ,#'base:make-struct-field-accessor ref (literal ,i) (literal ,field))))
     (check root path expression
            `(,#'base:let-values
              (((type new is? ref set-field!)
                (,#'base:let-values ()
                 (,#'base:let-values ()
                  (app ,#'base:make-struct-type (literal ,name) ,(or parent '(literal #f))
                       (literal ,count) (literal 0) (literal #f) ,#'base:null
                       (literal #f) (literal #f) (datum ,(range count)) (literal #f) (literal ,name))))))
              (app ,#'base:values type new is? ,@accessors)))
     (match (nodes names)
       [(list descriptor-id constructor predicate selectors ...)
        (unless (and (eq? (syntax-e predicate) (tag "?"))
                     (equal? (map (lambda ([s : Node]) (syntax-e s)) selectors)
                             (map (lambda ([f : Symbol]) (tag (format "-~a" f))) fields)))
          (reject name))
        (values descriptor-id constructor predicate selectors)]
       [_ (reject name)])]
    [_ (reject name)]))

(define loop-source (path->string (collection-file-path "for.rkt" "racket" "private")))
(define loop-ready `(,#'base:begin (literal #t) (literal #t)))
(define check-sequence
  `(,#'base:if (app ,#'base:variable-reference-from-unsafe? (,#'base:#%variable-reference))
     (app ,#'base:void)
     (,#'base:let-values () (app (external ,loop-source check-list) items))))

(: nonempty-name (-> Symbol Any Any))
(define (nonempty-name name success)
  `(,#'base:if (app ,#'base:string? ,name)
     (,#'base:if (app ,#'base:positive? (app ,#'unsafe-string-length ,name)) ,success (literal #f))
     (literal #f)))

;;; Follow the loop accumulator and every shortcut introduced by for/and.
(: all-items (->* (Symbol Symbol Any) (#:paired? Boolean) Any))
(define (all-items sequence item body #:paired? [paired? #f])
  (define ready (if paired? '(literal #t) loop-ready))
  (define step
    `(,#'base:let-values
       (((checked) (,#'base:let-values () (,#'base:let-values () ,body))))
       (app ,#'base:values checked)))
  (define continue?
    `(,#'base:if
       (,#'base:if ,ready
         (app ,#'base:not (app (,#'base:#%plain-lambda ignored (app ,#'base:not result)) ,item))
         (literal #f))
       (app ,#'base:not (literal #f)) (literal #f)))
  (define advance
    `(,#'base:if ,ready
       (,#'base:let-values ()
        (,#'base:let-values (((result) ,step))
         (,#'base:if ,continue? (app loop result rest) result)))
       prior))
  (define head `((,item) (app ,#'unsafe-car remaining)))
  (define tail `((rest) (app ,#'unsafe-cdr remaining)))
  (define iteration
    (if paired?
        `(,#'base:let-values (,head ,tail) ,advance)
        `(,#'base:let-values (,head) (,#'base:let-values (,tail) ,advance))))
  (define loop
    `(,#'base:#%plain-lambda (prior remaining)
       (,#'base:let-values ()
        (,#'base:if (app ,#'base:pair? remaining) ,iteration prior))))
  `(,#'base:let-values (((initial) (,#'base:let-values (((seed) (literal #t))) seed)))
    (,#'base:let-values (((items) ,sequence))
     ,check-sequence
     (app (,#'base:letrec-values (((loop) ,loop)) loop) initial items))))

(: suite-labels (-> Node Void))
(define (suite-labels root)
  (define fresh
    `(,#'base:if (app ,#'base:not (app ,#'base:hash-has-key? seen label))
        (,#'base:begin (app ,#'base:hash-set! seen label (literal #t)) (literal #t)) (literal #f)))
  (check root protocol-path (cdr (definition root 'suite-rules?))
         `(,#'base:#%plain-lambda (value)
            (,#'base:if (app ,#'base:list? value)
             (,#'base:if (app ,#'base:pair? value)
              (,#'base:let-values (((seen) (app ,#'base:make-hash)))
               ,(all-items 'value 'label (nonempty-name 'label fresh)))
              (literal #f))
             (literal #f)))))

(: conjunction (-> Any Any Any))
(define (conjunction test body)
  `(,#'base:if ,test ,body (literal #f)))

(: disjunction (-> Any Any Any))
(define (disjunction first second)
  (define result (gensym 'result))
  `(,#'base:let-values (((,result) ,first)) (,#'base:if ,result ,result ,second)))

(: result-field (-> Symbol Any Any))
(define (result-field key predicate)
  `(app ,#'base:cons (literal ,key) ,predicate))

(: result-fields (-> Any * Any))
(define (result-fields . fields)
  `(app (local recorded-fields) ,@fields))

(: result-choice (-> String * Any))
(define (result-choice . choices)
  `(app (local recorded-choice) ,@(for/list : (Listof Any) ([name (in-list choices)]) `(literal ,name))))

(: result-items (-> Symbol Any))
(define (result-items predicate)
  `(app (local recorded-items) (local ,predicate)))

;;; Every field must be present even when its value may be null.
(: result-predicates (-> Node Node Void))
(define (result-predicates root missing?)
  (: verify (-> Symbol Any Void))
  (define (verify name expression) (check root protocol-path (cdr (definition root name)) expression))
  (define member
    `(,#'base:let-values (((field) (app (local member*) value (app ,#'unsafe-car entry))))
       ,(conjunction `(app ,#'base:not (app ,missing? field)) `(app (app ,#'unsafe-cdr entry) field))))
  (define count `(app ,#'unsafe-fx= (app ,#'base:hash-count value) (app ,#'base:length checks)))
  (verify 'recorded-fields
          `(,#'base:#%plain-lambda checks
             (,#'base:#%plain-lambda (value)
               ,(conjunction `(app (external ,json-path json-object?) value)
                             (conjunction count (all-items 'checks 'entry member))))))
  (verify 'recorded-items
          `(,#'base:#%plain-lambda (predicate)
             (,#'base:#%plain-lambda (value)
               ,(conjunction `(app ,#'base:list? value) `(app ,#'base:andmap predicate value)))))
  (verify 'recorded-choice
          `(,#'base:#%plain-lambda names
             (,#'base:#%plain-lambda (value)
               ,(conjunction `(app ,#'base:string? value)
                             (conjunction `(app ,#'base:member value names) '(literal #t))))))
  (verify 'recorded-text?
          `(,#'base:#%plain-lambda (value)
             ,(conjunction `(app ,#'base:string? value)
                           `(app ,#'base:positive? (app ,#'unsafe-string-length value)))))
  (verify 'recorded-ordinal `(,#'base:#%plain-lambda (value) (app ,#'base:exact-nonnegative-integer? value)))
  (define tail `(app ,#'unsafe-cdr value))
  (define first `(app ,#'unsafe-car value))
  (define second `(app ,#'unsafe-car ,tail))
  (define pair
    (list `(app ,#'base:list? value) `(app ,#'base:pair? value) `(app ,#'base:pair? ,tail)
          `(app ,#'base:null? (app ,#'unsafe-cdr ,tail))
          `(app ,#'base:exact-nonnegative-integer? ,first) `(app ,#'base:exact-nonnegative-integer? ,second)))
  (verify 'recorded-range
          `(,#'base:#%plain-lambda (order)
             (,#'base:#%plain-lambda (value)
               ,(foldr conjunction `(app order ,first ,second) pair))))
  (for ([name (in-list '(recorded-int recorded-length recorded-positive))]
        [low (in-list '(-2147483648 0 1))])
    (verify name
            `(,#'base:#%plain-lambda (value)
               ,(conjunction `(app ,#'base:exact-integer? value)
                             `(app ,#'base:<= (literal ,low) value (literal 2147483647)))))))

;;; Cluster and annotation placements use the same metrics but different source ranges.
(: result-placements (-> Node Void))
(define (result-placements root)
  (: verify (-> Symbol Any Void))
  (define (verify name expression) (check root protocol-path (cdr (definition root name)) expression))
  (verify 'recorded-size (result-fields (result-field 'inline '(local recorded-positive))
                                        (result-field 'block '(local recorded-positive))))
  (: origin (-> Symbol Any))
  (define (origin key) `(app ,(result-fields (result-field key '(local recorded-ordinal))) value))
  (verify 'recorded-origin
          `(,#'base:#%plain-lambda (value) ,(disjunction (origin 'cluster) (origin 'construct))))
  (verify 'recorded-mode (result-choice "horizontal-tb" "vertical-rl"))
  (verify 'recorded-transform (result-choice "identity" "rotate-clockwise" "tate-chu-yoko"))
  (define metrics
    (list (result-field 'inline '(local recorded-int)) (result-field 'block '(local recorded-int))
          (result-field 'advance '(local recorded-length)) (result-field 'size '(local recorded-size))))
  (define axes
    (list (result-field 'writing_mode '(local recorded-mode)) (result-field 'transform '(local recorded-transform))))
  (define frame (result-field 'frame (result-choice "full-em" "half-em" "proportional")))
  (verify 'recorded-cluster
          (apply result-fields (result-field 'origin '(local recorded-origin))
                 (result-field 'range `(app (local recorded-range) ,#'base:<)) (append metrics (list frame) axes)))
  (define scalar (conjunction `(app ,#'base:string? value)
                              `(app ,#'unsafe-fx= (literal 1) (app ,#'unsafe-string-length value))))
  (verify 'recorded-mark
          `(,#'base:#%plain-lambda (value) ,(disjunction `(app ,#'base:eq? value (literal null)) scalar)))
  (define offsets
    `(,#'base:if (app ,#'base:eq? (app (local member*) value (literal symbol)) (literal null))
       (app (local recorded-range) ,#'base:<) (app (local recorded-range) ,#'base:=)))
  (define attachment
    (apply result-fields (result-field 'construct '(local recorded-ordinal)) (result-field 'range 'offsets)
           (append metrics axes (list (result-field 'symbol '(local recorded-mark))))))
  (verify 'recorded-attachment
          `(,#'base:#%plain-lambda (value)
             ,(conjunction `(app (external ,json-path json-object?) value)
                           `(,#'base:let-values (((offsets) ,offsets)) (app ,attachment value))))))

;;; Read the selected inline extent predicate from the line reached by the paragraph response.
(: result-paragraph (-> Node Operands Void))
(define (result-paragraph root limits)
  (: verify (-> Symbol Any Void))
  (define (verify name expression)
    (check root protocol-path (cdr (definition root name)) expression limits))
  (verify 'recorded-trim
          (result-fields (result-field 'cluster '(local recorded-ordinal))
                         (result-field 'amount '(local recorded-length))
                         (result-field 'side (result-choice "before" "after"))
                         (result-field 'rule '(local recorded-text?))))
  (define run `(app (local recorded-range) ,#'base:<))
  (verify 'recorded-line
          (result-fields (result-field 'range run)
                         (result-field 'inline_origin '(local recorded-int))
                         (result-field 'block_origin '(local recorded-int))
                         (result-field 'inline_extent 'line-extent)
                         (result-field 'block_extent '(local recorded-length))
                         (result-field 'clusters (result-items 'recorded-cluster))
                         (result-field 'attachments (result-items 'recorded-attachment))
                         (result-field 'trims (result-items 'recorded-trim))))
  (define location
    `(,#'base:#%plain-lambda (entry)
       ,(disjunction `(app ,#'base:eq? entry (literal null)) `(app ,run entry))))
  (verify 'recorded-diagnostic
          (result-fields (result-field 'code '(local recorded-text?))
                         (result-field 'jlreq '(local recorded-text?))
                         (result-field 'severity (result-choice "info" "warning" "error"))
                         (result-field 'range location)))
  (define accepted
    (result-fields (result-field 'lines (result-items 'recorded-line))
                   (result-field 'diagnostics (result-items 'recorded-diagnostic))))
  (define reason
    (result-fields (result-field 'code (result-choice "input.break-inside-construct"))
                   (result-field 'range `(app (local recorded-range) ,#'base:<=))))
  (define refused (result-fields (result-field 'refusal reason)))
  (define whole `(,#'base:#%plain-lambda (first last) (app ,#'base:zero? first)))
  (define limit
    (result-fields (result-field 'code (result-choice "compose.construct-limit" "compose.tab-stop-limit" "compose.transition-limit"))
                   (result-field 'range `(app (local recorded-range) ,whole))))
  (define excess (result-fields (result-field 'refusal limit)))
  (verify 'suite-response?
          `(,#'base:#%plain-lambda (value)
             ,(disjunction `(app ,accepted value)
                           (disjunction `(app ,refused value) `(app ,excess value))))))

;;; Check the projected values before matching the integer operations on a refusal.
(: result-access (-> Node Node Void))
(define (result-access root make-error)
  (: verify (-> Symbol Any Void))
  (define (verify name expression) (check root protocol-path (cdr (definition root name)) expression))
  (define stop '(app (local reject-record)))
  (define missing `(,#'base:let-values () ,stop))
  (verify 'reject-record
          `(,#'base:#%plain-lambda ()
             (app ,#'base:raise (app ,make-error (literal "invalid expected response")
                                    (app ,#'base:current-continuation-marks)))))
  (verify 'check-record
          `(,#'base:#%plain-lambda (ok) (,#'base:if ok (app ,#'base:void) ,missing)))
  (verify 'result-object
          `(,#'base:#%plain-lambda (value)
             (,#'base:if (app (external ,json-path json-object?) value) value ,stop)))
  (verify 'result-value
          `(,#'base:#%plain-lambda (item key)
             (app ,#'base:hash-ref (app (local result-object) item) key (,#'base:#%plain-lambda () ,stop))))
  (verify 'result-count
          `(,#'base:#%plain-lambda (item count)
             (app (local check-record) (app ,#'base:= (app ,#'base:hash-count (app (local result-object) item)) count))))
  (verify 'result-array
          `(,#'base:#%plain-lambda (item key)
             (,#'base:let-values (((field) (app (local result-value) item key)))
               (,#'base:if (app ,#'base:list? field) field ,stop))))
  (verify 'result-index
          `(,#'base:#%plain-lambda (item key)
             (,#'base:let-values (((field) (app (local result-value) item key)))
              (,#'base:if (app ,#'base:exact-nonnegative-integer? field) field ,stop))))
  (define present
    (conjunction `(app ,#'base:string? id) `(app ,#'base:positive? (app ,#'unsafe-string-length id))))
  (verify 'result-label
          `(,#'base:#%plain-lambda (value)
             (,#'base:let-values (((id) (app (local result-value) value (literal block_id))))
               (,#'base:if ,present id ,stop))))
  (define tail `(app ,#'unsafe-cdr xs))
  (define start `(app ,#'unsafe-car xs))
  (define end `(app ,#'unsafe-car ,tail))
  (define bounds
    (foldr conjunction `(app ,#'base:exact-nonnegative-integer? ,end)
           (list `(app ,#'base:pair? xs) `(app ,#'base:pair? ,tail)
                 `(app ,#'base:null? (app ,#'unsafe-cdr ,tail))
                 `(app ,#'base:exact-nonnegative-integer? ,start))))
  (verify 'result-bounds
          `(,#'base:#%plain-lambda (item key)
             (,#'base:let-values (((xs) (app (local result-array) item key)))
               (,#'base:if ,bounds (app ,#'base:void) ,missing)
               (app ,#'base:values ,start ,end)))))

;;; The disjunctions use separate bindings for every expanded alternative.
(: refusal-codes (-> Any))
(define (refusal-codes)
  (define (reason [code : String]) `(app ,#'base:equal? code (literal ,code)))
  (: choices (-> Symbol Symbol String String String Any))
  (define (choices first second a b c)
    `(,#'base:let-values (((,first) ,(reason a)))
       (,#'base:if ,first ,first
        (,#'base:let-values (((,second) ,(reason b))) (,#'base:if ,second ,second ,(reason c))))))
  (define whole
    `(,#'base:let-values (((search-limit) ,(reason "compose.transition-limit")))
       (,#'base:if search-limit search-limit
        ,(choices 'construct-limit 'tab-limit "compose.construct-limit" "compose.tab-stop-limit" "layout.heading-does-not-fit"))))
  (define passage
    (choices 'footnote 'sidenote "layout.footnote-does-not-fit" "layout.sidenote-does-not-fit" "layout.line-does-not-fit"))
  (define object
    (choices 'label 'table "layout.label-does-not-fit" "layout.table-does-not-fit" "layout.illustration-does-not-fit"))
  (define test
    `(,#'base:if ,(reason "input.break-inside-construct")
       (,#'base:let-values () (app ,#'base:<= start end))
       (,#'base:if ,whole
        (,#'base:let-values () heading-start)
        (,#'base:if ,passage
         (,#'base:let-values () (app ,#'base:< start end))
         (,#'base:if ,object
          (,#'base:let-values () (app ,#'base:= (literal 0) start end))
          (,#'base:let-values () (literal #f)))))))
  `(,#'base:let-values (((code) (app (local result-value) value (literal code))))
     (,#'base:let-values (((start end) (app (local result-bounds) value (literal range))))
       ,test)))

;;; Follow the exact guards that the sequence constructors expand into.
(: sequence-guard (-> Symbol Symbol * Any))
(define (sequence-guard checker . names)
  `(,#'base:if (app ,#'base:variable-reference-from-unsafe? (,#'base:#%variable-reference))
     (app ,#'base:void)
     (,#'base:let-values () (app (external ,loop-source ,checker) ,@names))))

(: loop-next (-> Boolean Any))
(define (loop-next numbered?)
  (define guard (conjunction loop-ready `(app ,#'base:not (literal #f))))
  `(,#'base:begin ,(if numbered? (conjunction loop-ready guard) guard) (literal #t)))

;;; Each seed, incoming state, intermediate result and recursive argument has a distinct binding.
(: fold-items (->* (Any Symbol (Listof Symbol) (Listof Any) Any)
                   (#:index (Option Symbol) #:when Any #:list? Boolean #:any? Boolean #:unless Any #:before (Listof Any)) Any))
(define (fold-items sequence item state seeds body #:index [index #f] #:when [filter #f] #:list? [collect? #f]
                    #:any? [any? #f] #:unless [skip #f] #:before [before '()])
  (: fresh (-> Symbol Symbol))
  (define (fresh name) (gensym name))
  (define items (fresh 'items))
  (define rest (fresh 'rest))
  (define remaining (fresh 'remaining))
  (define loop (fresh 'loop))
  (define pos (fresh 'pos))
  (define start (fresh 'start))
  (define initial (map fresh state))
  (define updated (map fresh state))
  (define next (map fresh state))
  (define step
    `(,#'base:let-values (((,@updated) (,#'base:let-values () ,@before ,body)))
       (app ,#'base:values ,@updated)))
  (define result
    (if filter `(,#'base:if ,filter ,step ,(car state))
        `(app ,#'base:values ,@state)))
  (define stop (if (or filter collect? skip) (car state) result))
  (define finish (if (or filter collect? skip) (car next) `(app ,#'base:values ,@next)))
  (define values-step
    (cond [skip `(,#'base:if ,skip (,#'base:if (,#'base:begin (literal #f) (literal #f)) ,(car state) ,(car state)) ,step)]
          [filter result]
          [else step]))
  (define recur `(app ,loop ,@next ,rest ,@(if index (list `(app ,#'base:+ ,pos (literal 1))) '())))
  (define ready (if index `(,#'base:begin ,(conjunction loop-ready '(literal #t)) (literal #t)) loop-ready))
  (define continue
    (if any?
        (let ([pending `(app ,#'base:not (app (,#'base:#%plain-lambda ,(fresh 'ignored) ,(car next)) ,item))])
          (conjunction (conjunction loop-ready pending) `(app ,#'base:not (literal #f))))
        (loop-next (and index #t))))
  (define advance
    `(,#'base:if ,ready
       (,#'base:let-values ()
        (,#'base:let-values (((,@next) ,values-step))
          (,#'base:if ,continue ,recur ,finish)))
       ,stop))
  (define iteration
    `(,#'base:let-values (((,item) (app ,#'unsafe-car ,remaining)))
       (,#'base:let-values (((,rest) (app ,#'unsafe-cdr ,remaining)))
         ,(if index `(,#'base:let-values (((,index) ,pos)) ,advance) advance))))
  (define more `(app ,#'base:pair? ,remaining))
  (define condition (if index (conjunction more '(literal #t)) more))
  (define test `(,#'base:if ,condition ,iteration ,stop))
  (define function
    `(,#'base:#%plain-lambda (,@state ,remaining ,@(if index (list pos) '()))
       ,(if (null? state) test `(,#'base:let-values () ,test))))
  (define call
    `(app (,#'base:letrec-values (((,loop) ,function)) ,loop) ,@initial ,items ,@(if index (list start) '())))
  (define checked (sequence-guard 'check-list items))
  (define run
    (if index
        `(,#'base:let-values (((,items) ,sequence))
           (,#'base:let-values (((,start) (literal 0)))
            ,checked ,(sequence-guard 'check-naturals start) ,call))
        `(,#'base:let-values (((,items) ,sequence)) ,checked ,call)))
  (for/fold ([tail : Any run]) ([role (in-list (reverse initial))] [value (in-list (reverse seeds))])
    (define seed (fresh role))
    `(,#'base:let-values (((,role) (,#'base:let-values (((,seed) ,value)) ,seed))) ,tail)))

;;; The range iterator tests every row that belongs to the half-open column interval.
(: column-range (-> Any))
(define (column-range)
  (define address
    `(app (local check-record)
          ,(conjunction `(app ,#'base:= (app (local result-index) row (literal page)) number)
                        `(app ,#'base:= (app (local result-index) row (literal column)) index))))
  (define read
    `(,#'base:let-values () (,#'base:let-values ()
       (,#'base:let-values (((row) (app ,#'base:vector-ref rows i))) ,address))
       (app ,#'base:values)))
  (define none `(app ,#'base:values))
  (define checked `(,#'base:let-values ((() ,read)) ,none))
  (define go `(app iterate (app ,#'base:+ pos increment)))
  (define step
    `(,#'base:let-values (((i) pos))
       (,#'base:if ,loop-ready
         (,#'base:let-values () (,#'base:let-values ((() ,checked)) (,#'base:if ,(loop-next #f) ,go ,none)))
         ,none)))
  (define loop
    `(,#'base:#%plain-lambda (pos) (,#'base:if (app ,#'base:< pos end) ,step ,none)))
  `(,#'base:begin
     (,#'base:let-values ()
       (,#'base:let-values (((beginning) a))
        (,#'base:let-values (((end) b))
         (,#'base:let-values (((increment) (literal 1)))
           ,(sequence-guard 'check-range 'beginning 'end 'increment)
           (app (,#'base:letrec-values (((iterate) ,loop)) iterate) beginning)))))
     (app ,#'base:void)))

(: column-fold (-> Any))
(define (column-fold)
  (define bounds
    (foldr conjunction `(app ,#'base:<= b (app ,#'unsafe-vector-length rows))
           (list `(app ,#'base:<= lower index) `(app ,#'base:= cursor a) `(app ,#'base:< a b))))
  (define body
    `(,#'base:let-values (((index) (app (local result-index) column (literal index))))
       (,#'base:let-values (((a b) (app (local result-bounds) column (literal lines))))
         (app (local check-record) ,bounds)
         ,(column-range)
         (app ,#'base:values (app ,#'base:add1 index) b))))
  (define columns '(app (local result-array) page (literal columns)))
  (define action (side-effect '(app (local result-count) column (literal 2)) body))
  (define fold (fold-items columns 'column '(lower cursor) '((literal 0) initial) action))
  `(,#'base:#%plain-lambda (page number initial rows)
     (,#'base:let-values (((unused final) ,fold)) final)))

;;; Bind both optional labels to the same page that supplies the column list.
(: page-labels (-> Any))
(define (page-labels)
  (define present `(app ,#'base:hash-has-key? (app (local result-object) page) key))
  (define item `(,#'base:let-values () (app (local result-value) page key)))
  (define body `(app ,#'base:cons ,item collected))
  (define keys '(datum (running_head page_number)))
  `(app ,#'base:reverse ,(fold-items keys 'key '(collected) (list #'base:null) body #:when present)))

(: page-fold (-> Any))
(define (page-fold)
  (define label
    (result-fields (result-field 'text '(local recorded-text?)) (result-field 'size '(local recorded-size))
                   (result-field 'writing_mode (result-choice "vertical-rl" "horizontal-tb"))
                   (result-field 'x '(local recorded-int)) (result-field 'y '(local recorded-int))))
  (define count `(app (local result-count) page (app ,#'unsafe-fx+ (literal 3) (app ,#'base:length labels))))
  (define allowed (disjunction `(app ,#'base:null? labels) 'blank-label))
  (define valid `(app (local check-record) ,(conjunction allowed `(app ,#'base:andmap label labels))))
  (define ordering
    (foldr conjunction `(app ,#'base:not (app ,#'base:equal? side previous))
           (list `(app ,#'base:= (app (local result-index) page (literal number)) number)
                 `(app ,#'base:= (app ,#'base:quotient number (literal 2)) index)
                 `(app ,(result-choice "left" "right") side))))
  (define page
    `(,#'base:let-values (((side) (app (local result-value) page (literal side))))
       (app (local check-record) ,ordering)
       (app ,#'base:values (app ,#'base:add1 number) side (app (local record-columns) page number start rows))))
  (define body
    `(,#'base:let-values (((label) ,label))
       (,#'base:let-values (((labels) ,(page-labels))) ,(side-effect count (side-effect valid page)))))
  (fold-items 'pages 'page '(number previous start) '(n prior cursor) body))

;;; The outer fold enumerates spreads from zero and requires the last column to exhaust the rows.
(: spread-fold (-> Any))
(define (spread-fold)
  (define valid
    (conjunction `(app ,#'base:= (app (local result-index) spread (literal index)) index)
                 `(app ,#'base:pair? pages)))
  (define check
    `(,#'base:let-values (((pages) (app (local result-array) spread (literal pages))))
       (app (local check-record) ,valid)
       ,(page-fold)))
  (define body (side-effect '(app (local result-count) spread (literal 2)) check))
  (define initial '((literal 1) (literal null) (literal 0)))
  (define fold (fold-items 'spreads 'spread '(n prior cursor) initial body #:index 'index))
  `(,#'base:#%plain-lambda (spreads lines)
     (,#'base:letrec-values
      ((() (,#'base:begin (signature (:-internal rows (Vectorof Json))) (app ,#'base:values)))
       ((rows) (app ,#'base:list->vector lines))
       ((final-number final-side last) ,fold))
      (app (local check-record) (app ,#'base:= last (app ,#'unsafe-vector-length rows))))))

;;; Read the anchor, both continuation coordinates and all four table flags.
(: result-objects (-> Node Operands Void))
(define (result-objects root limits)
  (define (verify [name : Symbol] [form : Any])
    (check root protocol-path (cdr (definition root name)) form limits))
  (verify 'recorded-anchor
          (result-fields (result-field 'block_id '(local recorded-text?))
                         (result-field 'offset '(local recorded-ordinal))))
  (define anchor (result-field 'anchor '(local recorded-anchor)))
  (define size (result-field 'size '(local recorded-size)))
  (define choices (result-choice "after-reference" "column-foot" "next-column" "inline-start" "inline-end"))
  (verify 'recorded-picture (result-fields anchor size (result-field 'placement choices)))
  (define coordinates
    `(,#'base:#%plain-lambda (a b)
        ,(conjunction `(app ,#'base:>= a (literal 0)) `(app ,#'base:>= b (literal 0)))))
  (define pair `(app (app (local recorded-range) ,coordinates) value))
  (verify 'recorded-address
          `(,#'base:#%plain-lambda (value)
             ,(disjunction `(app ,#'base:eq? value (literal null)) pair)))
  (define rows
    `(,#'base:#%plain-lambda (a b)
       ,(conjunction `(app ,#'base:< a b) `(app ,#'base:eq? first (app ,#'base:zero? a)))))
  (define caption
    `(,#'base:#%plain-lambda (show)
       ,(conjunction `(app ,#'base:boolean? show) (disjunction 'first `(app ,#'base:not show)))))
  (define leading `(,#'base:#%plain-lambda (start) (app ,#'base:eq? leading-rule start)))
  (define trailing
    `(,#'base:#%plain-lambda (end)
       ,(conjunction `(app ,#'base:boolean? end) (disjunction `(app ,#'base:not last) 'end))))
  (define fields
    (result-fields anchor size (result-field 'rows `(app (local recorded-range) ,rows))
                   (result-field 'previous '(local recorded-address)) (result-field 'next '(local recorded-address))
                   (result-field 'header #'base:boolean?) (result-field 'caption caption)
                   (result-field 'leading_rule leading) (result-field 'trailing_rule trailing)))
  (define (absent [key : Symbol]) `(app ,#'base:eq? (literal null) (app (local result-value) value (literal ,key))))
  (verify 'recorded-table
          `(,#'base:#%plain-lambda (value)
             (,#'base:let-values (((first) ,(absent 'previous)))
               (,#'base:let-values (((last) ,(absent 'next))) (app ,fields value))))))

;;; A list iteration with no accumulator must visit the tail after every effect.
(: each-item (->* (Any Symbol Any) (#:when Any #:after (Listof Any) #:nested? Boolean) Any))
(define (each-item sequence item body #:when [filter #f] #:after [after '()] #:nested? [nested? #f])
  (define items (gensym 'items))
  (define remaining (gensym 'remaining))
  (define rest (gensym 'rest))
  (define loop (gensym 'loop))
  (define none `(app ,#'base:values))
  (define (consume [effect : Any] [tail : (Listof Any)])
    (define read `(,#'base:let-values () (,#'base:let-values () ,effect ,@tail) ,none))
    `(,#'base:let-values ((() ,read)) ,none))
  (define checked
    (cond [nested? `(,#'base:if ,loop-ready ,(consume body after) ,none)]
          [filter
           `(,#'base:if ,filter
              ,(consume `(,#'base:begin (,#'base:let-values () ,(consume body after)) (app ,#'base:void)) '())
              ,none)]
          [else (consume body after)]))
  (define step
    `(,#'base:let-values ()
       (,#'base:let-values ((() ,checked))
         (,#'base:if ,(loop-next #f) (app ,loop ,rest) ,none))))
  (define iteration
    `(,#'base:let-values (((,item) (app ,#'unsafe-car ,remaining)))
       (,#'base:let-values (((,rest) (app ,#'unsafe-cdr ,remaining)))
         (,#'base:if ,loop-ready ,step ,none))))
  (define function
    `(,#'base:#%plain-lambda (,remaining)
       (,#'base:if (app ,#'base:pair? ,remaining) ,iteration ,none)))
  `(,#'base:begin
     (,#'base:let-values ()
       (,#'base:let-values (((,items) ,sequence))
         ,(sequence-guard 'check-list items)
         (app (,#'base:letrec-values (((,loop) ,function)) ,loop) ,items)))
     (app ,#'base:void)))

;;; Every part stores the identifier, anchor, end, address, next address and axis in that order.
(: note-member (-> Symbol Natural Any))
(define (note-member part index) `(app ,#'unsafe-struct-ref ,part (literal ,index)))

(: prior-closed (-> Symbol Any))
(define (prior-closed name)
  (disjunction `(app ,#'base:not ,name) `(app ,#'base:eq? (literal null) ,(note-member name 4))))

(: note-index (-> Symbol Symbol Any))
(define (note-index target field) `(app (local result-index) ,target (literal ,field)))

;;; A separator belongs to the first margin row in the column and stays within the chosen axis.
(: note-separator (-> Any))
(define (note-separator)
  (define shape
    (result-fields (result-field 'x '(local recorded-length)) (result-field 'y '(local recorded-length))
                   (result-field 'length '(local recorded-positive)) (result-field 'thickness '(local recorded-positive))))
  (define (edge [axis : Symbol])
    `(app ,#'base:+ ,(note-index 'rule axis) ,(note-index 'rule 'thickness)))
  (define depth `(app ,#'base:+ ,(note-index 'row 'x) ,(note-index 'line 'block_extent)))
  (define vertical (conjunction `(app ,#'base:<= ,depth ,(note-index 'rule 'x))
                                `(app ,#'base:<= ,(edge 'x) (literal 2147483647))))
  (define horizontal `(app ,#'base:<= ,(edge 'y) ,(note-index 'row 'y)))
  (define valid (conjunction `(app ,shape rule) `(,#'base:if side? ,vertical ,horizontal)))
  `(,#'base:if ,(conjunction 'first-separator `(app ,#'base:not end?))
     (app (local check-record) ,valid)
     (app (local check-record) (app ,#'base:eq? rule (literal null)))))

;;; A continuation joins the prior interval and supplies both addresses exactly when it moves.
(: note-continuation (-> Any))
(define (note-continuation)
  (define (prior [index : Natural]) (note-member 'prior index))
  (define (address [where : Any]) `(,#'base:if moved? ,where (literal null)))
  (define same (conjunction 'prior `(app ,#'base:equal? key ,(prior 0))))
  (define next
    (foldr conjunction `(app ,#'base:equal? back ,(address (prior 3)))
           (list `(app ,#'base:equal? mark ,(prior 1)) `(app ,#'base:= a ,(prior 2))
                 `(app ,#'base:equal? ,(prior 4) ,(address 'at)))))
  (define start (conjunction (prior-closed 'prior)
                  (conjunction `(app ,#'base:zero? a) `(app ,#'base:eq? back (literal null)))))
  `(,#'base:if ,same (app (local check-record) ,next) (app (local check-record) ,start)))

;;; Read the operand that controls the separator along with its resolved note fields.
(: note-expression (-> Node Any))
(define (note-expression make-part)
  (define side (conjunction `(app (external ,json-path json-object?) row)
                            `(app ,#'base:hash-has-key? row (literal sidenote))))
  (define band `(app ,#'base:hash-has-key? (app (local result-object) row) (literal parallel_note)))
  (define end (disjunction 'band? `(app ,#'base:hash-has-key? (app (local result-object) row) (literal endnote))))
  (define (kind [key : Symbol]) `(,#'base:let-values () (literal ,key)))
  (define label
    `(,#'base:if band? ,(kind 'parallel_note)
       (,#'base:if end? ,(kind 'endnote) (,#'base:if side? ,(kind 'sidenote) ,(kind 'footnote)))))
  (define count `(app (local result-count) note (,#'base:if end? (literal 3) (literal 4))))
  (define (field [key : Symbol]) `(app (local result-value) note (literal ,key)))
  (define rule `(,#'base:if end? (literal null) ,(field 'rule)))
  (define here (conjunction 'prior `(app ,#'base:equal? ,(note-member 'prior 3) at)))
  (define axis (disjunction 'end? (disjunction `(app ,#'base:not prior)
                                              `(app ,#'base:eq? ,(note-member 'prior 5) side?))))
  (define links (conjunction '(app (local recorded-anchor) mark)
                 (conjunction '(app (local recorded-address) back) '(app (local recorded-address) next))))
  (define edge `(app ,#'base:+ ,(note-index 'row 'x) depth))
  (define valid (conjunction `(app ,#'base:positive? depth) `(app ,#'base:<= ,edge (literal 2147483647))))
  (define check-side
    `(,#'base:if side?
       (,#'base:let-values ()
         (,#'base:let-values (((depth) ,(note-index 'line 'block_extent))) (app (local check-record) ,valid)))
       (app ,#'base:void)))
  (define checks
    `(,#'base:let-values (((moved?) (app ,#'base:not ,here)))
       (app (local check-record) ,axis)
       (app (local check-record) ,links)
       ,check-side
       ,(note-separator)
       ,(note-continuation)
       (app ,make-part key mark b at next side?)))
  (define contents
    `(,#'base:let-values (((a b) (app (local result-bounds) line (literal range))))
       (,#'base:let-values (((mark) ,(field 'anchor)))
         (,#'base:let-values (((back) ,(field 'previous)))
           (,#'base:let-values (((next) ,(field 'next)))
             (,#'base:let-values (((rule) ,rule))
               (,#'base:let-values (((key) (app (local result-label) row))) ,checks)))))))
  `(,#'base:#%plain-lambda (row line at prior)
     (,#'base:let-values (((side?) ,side))
       (,#'base:let-values (((band?) ,band))
         (,#'base:let-values (((end?) ,end))
           (,#'base:let-values (((note) (app (local result-value) row ,label)))
             ,(side-effect count contents)))))))

;;; A parallel note can wait for a body mark on the facing page.
(: apply-note (-> Any))
(define (apply-note)
  (define required
    `(,#'base:if end?
       (,#'base:let-values () (app (local check-record) ,(conjunction 'measure? 'body-open?)))
       (app ,#'base:void)))
  (define depth '(app (local recorded-positive) (app (local result-value) line (literal block_extent))))
  (define band
    `(,#'base:if band?
       (,#'base:let-values () (app (local check-record) ,(conjunction 'measure? depth)))
       (app ,#'base:void)))
  (define continued (conjunction 'prior `(app ,#'base:equal? ,(note-member 'prior 0) id)))
  (define wait
    `(,#'base:if (app ,#'base:hash-has-key? marks (app ,#'base:cons target start))
       (app ,#'base:void)
       (,#'base:let-values ()
         (,#'base:let-values (((page) ,(note-index 'row 'page)))
           (app (local check-record) ,(conjunction 'band? `(app ,#'base:even? page)))
           (app ,#'base:hash-set! pending (app ,#'base:list (app ,#'base:add1 page) target start) (literal #t))))))
  (define fresh
    `(,#'base:if ,continued (app ,#'base:void)
       (,#'base:let-values ()
         (,#'base:let-values (((target) (app (local result-label) mark)))
           (,#'base:let-values (((start) ,(note-index 'mark 'offset)))
             (app (local check-record) (app ,#'base:not (app ,#'base:hash-has-key? ids id)))
             ,wait
             (app ,#'base:hash-set! ids id (literal footnote)))))))
  (define read
    `(,#'base:let-values (((part) (app (local record-note) row line at prior)))
       (,#'base:let-values (((mark) ,(note-member 'part 1)))
         ,fresh
         (,#'base:if band? (app ,#'base:values margin ending part)
           (,#'base:if end? (app ,#'base:values margin part parallel) (app ,#'base:values part ending parallel))))))
  `(,#'base:let-values () ,(side-effect required (side-effect band read))))

;;; Body rows record all source starts and close the endnote stream.
(: apply-body (-> Any))
(define (apply-body)
  (define used `(app ,#'base:hash-ref ids id (,#'base:#%plain-lambda () (literal body))))
  (define available `(app ,#'base:not (app ,#'base:eq? ,used (literal footnote))))
  (define valid (conjunction available (conjunction 'body-open? (prior-closed 'ending))))
  (define add
    `(,#'base:let-values (((a stop) (app (local result-bounds) item (literal range))))
       (app ,#'base:hash-set! marks (app ,#'base:cons id a) (literal #t))
       (app ,#'base:hash-remove! pending (app ,#'base:list ,(note-index 'row 'page) id a))))
  `(,#'base:let-values ()
     (app (local check-record) ,valid)
     (app ,#'base:hash-set! ids id (literal body))
     ,(each-item '(app (local result-array) line (literal clusters)) 'item add)
     (app ,#'base:values margin (literal #f) parallel)))

;;; Both optional lengths affect the field count and must be positive when present.
(: text-fields (-> Any))
(define (text-fields)
  (define (has [key : Symbol]) `(app ,#'base:hash-has-key? fields (literal ,key)))
  (define (length-field [flag : Symbol] [key : Symbol])
    (disjunction `(app ,#'base:not ,flag)
                 `(app (local recorded-positive) (app (local result-value) row (literal ,key)))))
  (define elsewhere `(app ,#'base:not (app ,#'base:equal? ,(note-member 'margin 3) at)))
  (define open (disjunction `(app ,#'base:not margin) elsewhere))
  (define note (disjunction 'band? (disjunction 'end? (disjunction (has 'footnote) (has 'sidenote)))))
  (define separate `(app ,#'base:not (app ,#'base:equal? ,(note-member 'parallel 3) at)))
  (define order (disjunction 'band? (disjunction `(app ,#'base:not parallel) separate)))
  (define count
    `(app ,#'unsafe-fx+
          (app ,#'unsafe-fx+ (,#'base:if measure? (literal 7) (literal 6))
                             (,#'base:if note? (literal 1) (literal 0)))
          (,#'base:if before? (literal 1) (literal 0))))
  (define valid
    (conjunction '(app (local recorded-line) line)
                 (conjunction (length-field 'measure? 'measure) (length-field 'before? 'interlinear_before))))
  (define fields
    `(,#'base:let-values (((note?) ,note))
       (app (local check-record) ,order)
       (app (local result-count) row ,count)
       (app (local check-record) ,valid)
       (,#'base:if note? ,(apply-note) ,(apply-body))))
  `(,#'base:let-values (((line) (app (local result-value) row (literal line))))
     (,#'base:let-values (((measure?) ,(has 'measure)))
       (,#'base:let-values (((before?) ,(has 'interlinear_before)))
         (,#'base:let-values (((end?) ,(has 'endnote)))
           (,#'base:let-values (((band?) ,(has 'parallel_note)))
             (,#'base:let-values (((prior) (,#'base:if band? parallel (,#'base:if end? ending margin))))
               (,#'base:let-values (((body-open?) ,open)) ,fields))))))))

;;; The object alternatives preserve every pending note and reference.
(: object-fold (-> Any))
(define (object-fold)
  (define (has [key : Symbol]) `(app ,#'base:hash-has-key? fields (literal ,key)))
  (define (field [key : Symbol]) `(app (local result-value) row (literal ,key)))
  (define (length? [key : Symbol]) `(app (local recorded-length) ,(field key)))
  (define (object [key : Symbol] [test : Symbol])
    `(,#'base:let-values ()
       (app (local result-count) row (literal 6))
       (app (local check-record) (app (local ,test) ,(field key)))
       (app ,#'base:values margin ending parallel)))
  (define alternatives
    `(,#'base:if ,(has 'illustration) ,(object 'illustration 'recorded-picture)
       (,#'base:if ,(has 'table) ,(object 'table 'recorded-table)
         (,#'base:let-values () ,(text-fields)))))
  (define at `(app ,#'base:list (app (local result-index) row (literal page))
                               (app (local result-index) row (literal column))))
  (define action
    `(,#'base:let-values (((fields) (app (local result-object) row)))
       (,#'base:let-values (((id) (app (local result-label) row)))
         (,#'base:let-values (((at) ,at))
           (app (local check-record) ,(conjunction (length? 'x) (length? 'y)))
           ,alternatives))))
  (define fold (fold-items 'rows 'row '(margin ending parallel) '((literal #f) (literal #f) (literal #f)) action))
  (define absent `(app ,#'base:eq? (literal null) (app ,#'unsafe-struct-ref final-part (literal 4))))
  (define closed `(app (local check-record) ,(disjunction `(app ,#'base:not final-part) absent)))
  (define channels `(app ,#'base:list final-margin final-endnote final-parallel))
  `(,#'base:#%plain-lambda (rows)
     (,#'base:letrec-values
       ((() (,#'base:begin (signature (:-internal marks (Mutable-HashTable (Pairof String Natural) Boolean)))
                           (app ,#'base:values)))
        ((marks) (app ,#'base:make-hash))
        (() (,#'base:begin (signature (:-internal ids (Mutable-HashTable String Symbol))) (app ,#'base:values)))
        ((ids) (app ,#'base:make-hash))
        (() (,#'base:begin (signature (:-internal pending (Mutable-HashTable (List Natural String Natural) Boolean)))
                           (app ,#'base:values)))
        ((pending) (app ,#'base:make-hash))
        ((final-margin final-endnote final-parallel) ,fold))
       (app (local check-record) (app ,#'unsafe-fx= (app ,#'base:hash-count pending) (literal 0)))
       ,(each-item channels 'final-part closed))))

(define model-path "engines/racket/model.rkt")

(define arithmetic-path "engines/racket/arith.rkt")

(: page-unless (-> Any String Any * Any))
(define (page-unless test message . args)
  `(,#'base:if ,test (app ,#'base:void)
     (,#'base:let-values () (app (local fail-input) (literal ,message) ,@args))))

(: page-when (-> Any Any Any))
(define (page-when test action)
  `(,#'base:if ,test (,#'base:let-values () ,action) (app ,#'base:void)))

;;; Typed Racket emits an assertion after the signed range check.
(: page-assertion (-> Node Boolean Any))
(define (page-assertion predicate known?)
  (define test '(app pred val))
  `(,#'base:let-values (((val) number))
     (,#'base:let-values (((pred) ,predicate))
       (,#'base:if ,(if known? `(,#'base:begin ,test (literal #t)) test)
         val (app ,#'base:error (app ,#'base:format (literal "Assertion ~e failed on ~e") pred val))))))

;;; Keep a missing member distinct from every JSON value, including null.
(: page-members (-> Node Void))
(define (page-members model)
  (define-values (_type missing missing?) (request-record model 'missing #f '() model-path))
  (define (verify [name : Symbol] [form : Any])
    (check model model-path (cdr (definition model name)) form))
  (verify 'absent `(app ,missing))
  (verify 'field
          `(,#'base:#%plain-lambda (object name)
             (app ,#'base:hash-ref object name (,#'base:#%plain-lambda () (local absent)))))
  (verify 'present? `(,#'base:#%plain-lambda (value) (app ,#'base:not (app ,missing? value))))
  (verify 'require-field
          `(,#'base:#%plain-lambda (body name)
             (,#'base:let-values (((found) (app (local field) body name)))
               ,(page-when `(app ,missing? found)
                           '(app (local fail-input) (literal "the request does not state ~a") name))
               found)))
  (define member (page-unless `(app ,#'base:memq name known)
                              "~a states `~a`, which protocol v1 does not carry" 'what 'name))
  (verify 'closed!
          `(,#'base:#%plain-lambda (what object known)
             ,(each-item `(app ,#'base:hash-keys object) 'name member)))
  (define (typed [name : Symbol] [predicate : Any] [message : String])
    (verify name `(,#'base:#%plain-lambda (what value)
                   ,(page-unless `(app ,predicate value) message 'what) value)))
  (typed 'want-object `(external ,json-path json-object?) "~a is not a JSON object")
  (typed 'want-array #'base:list? "~a is not a JSON array")
  (typed 'want-string #'base:string? "~a is not a string")
  (typed 'want-integer #'base:integer? "~a is not an integer")
  (verify 'writing-modes '(datum (("horizontal-tb" . horizontal-tb) ("vertical-rl" . vertical-rl))))
  (verify 'want-enum
          `(,#'base:#%plain-lambda (what value permitted)
             (,#'base:let-values (((text) (app (local want-string) what value)))
               (,#'base:let-values (((found) (app ,#'base:assoc text permitted)))
                 ,(page-unless 'found "~a is `~a`, which is not one of the values protocol v1 states" 'what 'text)
                 (app ,#'unsafe-cdr found)))))
  (verify 'identifier
          `(,#'base:#%plain-lambda (body name)
             (,#'base:let-values
               (((value) (app (local want-string) (app ,#'base:symbol->string name)
                              (app (local require-field) body name))))
               ,(page-when `(app ,#'base:string=? value (literal "")) '(app (local fail-input) (literal "empty identifier")))
               value)))
  (verify 'measured-field
          `(,#'base:#%plain-lambda (line reason read)
             (,#'base:if line
               ,(handled #'base:exn:fail? '(app (local fail-input) (literal "line ~a: ~a") line reason) '(app read))
               (app read)))))

;;; Verify the signed unit predicate and the stricter count, length and paragraph bounds.
(: page-values (-> Node Void))
(define (page-values model)
  (define arithmetic (expanded arithmetic-path))
  (define (verify [name : Symbol] [form : Any])
    (check model model-path (cdr (definition model name)) form))
  (check arithmetic arithmetic-path (cdr (definition arithmetic 'i32-min)) '(literal -2147483648))
  (check arithmetic arithmetic-path (cdr (definition arithmetic 'i32-max)) '(literal 2147483647))
  (check arithmetic arithmetic-path (cdr (definition arithmetic 'clamp-i32))
         `(,#'base:#%plain-lambda (value)
            (,#'base:if (app ,#'base:< value (local i32-min)) (,#'base:let-values () (local i32-min))
              (,#'base:if (app ,#'base:> value (local i32-max))
                (,#'base:let-values () (local i32-max)) (,#'base:let-values () value)))))
  (check arithmetic arithmetic-path (cdr (definition arithmetic 'i32?))
         `(,#'base:#%plain-lambda (value)
            (app ,#'base:<= (local i32-min) value (local i32-max))))
  (define (bounded [name : Symbol] [reader : Symbol] [guard : Any] [result : Any])
    (verify name
            `(,#'base:#%plain-lambda (what value)
              (,#'base:let-values (((number) (app (local ,reader) what value))) ,guard ,result))))
  (bounded 'want-i32 'want-integer
           (page-unless `(app (external ,arithmetic-path i32?) number)
                        "~a is ~a, outside the i32 range the schema states" 'what 'number)
           'number)
  (bounded 'want-offset 'want-integer
           (page-when `(app ,#'base:negative? number)
                      '(app (local fail-input) (literal "~a is ~a, and an offset is not negative") what number))
           (page-assertion #'base:exact-nonnegative-integer? #t))
  (bounded 'want-non-negative 'want-i32
           (page-when `(app ,#'base:negative? number)
                      '(app (local fail-input) (literal "~a is ~a, and the schema states a non-negative number") what number))
           (page-assertion #'base:exact-nonnegative-integer? #t))
  (bounded 'want-positive 'want-i32
           (page-unless `(app ,#'base:positive? number)
                        "~a is ~a, and the schema states a positive number" 'what 'number)
           (page-assertion #'base:exact-positive-integer? #t))
  (bounded 'want-count 'want-integer
           (page-unless `(app ,#'base:<= (literal 1) number (literal 65535))
                        "~a is ~a, outside [1, 65535]" 'what 'number)
           (page-assertion #'base:exact-positive-integer? #f))
  (define cells `(app ,#'base:* cell count))
  (define gaps `(app ,#'base:* (app ,#'base:sub1 count) gap))
  (verify 'grid-span
          `(,#'base:#%plain-lambda (cell count gap)
             (,#'base:let-values (((result) (app ,#'base:+ ,cells ,gaps)))
               ,(page-unless `(app (external ,arithmetic-path i32?) result) "page dimension exceeds i32")
               result)))
  (define-values (_size extent _extent?) (request-record model 'extent #f '(inline block) model-path))
  (verify 'input-size (input-dimensions extent))
  (define (dimension [key : Symbol] [description : String])
    `(app (local want-positive) (app ,#'base:format (literal ,description) what) ,key))
  (define size
    `(,#'base:let-values (((inline) (app (local field) object (literal inline))))
       (,#'base:let-values (((block) (app (local field) object (literal block))))
         ,(page-unless '(app (local present?) inline) "~a does not state inline" 'what)
         ,(page-unless '(app (local present?) block) "~a does not state block" 'what)
         (app ,extent ,(dimension 'inline "~a inline") ,(dimension 'block "~a block")))))
  (verify 'parse-size
          `(,#'base:#%plain-lambda (what value)
             (,#'base:let-values (((object) (app (local want-object) what value)))
               ,(side-effect '(app (local closed!) what object (datum (inline block))) size)))))

;;; Follow the measured note band from the optional page member to the physical page extent.
(: parallel-area-reader (-> Node Void))
(define (parallel-area-reader model)
  (define-values (_area construct _area?)
    (request-record model 'parallel-area #f '(edge em measure line-gap note-gap clearance spread?) model-path))
  (check model model-path (cdr (definition model 'parallel-width))
         `(,#'base:#%plain-lambda (area)
            (,#'base:if area
              (app ,#'base:+ (app ,#'unsafe-struct-ref area (literal 2)) (app ,#'unsafe-struct-ref area (literal 5)))
              (literal 0))))
  (define (required [id : Symbol] [field : Symbol] [read : Symbol] [body : Any])
    `(,#'base:let-values (((,id) (app (local ,read) (literal ,(symbol->string field))
                                      (app (local require-field) area (literal ,field))))) ,body))
  (define edges `(,#'base:if vertical? (datum ("head" "foot")) (datum ("right" "fore-edge"))))
  (define check-edge (page-unless `(app ,#'base:member edge ,edges) "parallel edge"))
  (define spread `(app ,#'base:equal? adjustment (literal "spread")))
  (define setting (disjunction `(app ,#'base:equal? adjustment (literal "page")) (conjunction 'vertical? spread)))
  (define size (conjunction `(app ,#'base:< cell em)
                            `(app (external ,arithmetic-path i32?) (app ,#'base:+ across measure clearance))))
  (define geometry
    `(,#'base:letrec-values
      ((() (,#'base:begin (signature (:-internal gap (Symbol Natural -> Natural))) (app ,#'base:values)))
       ((gap) (,#'base:#%plain-lambda (key default)
                (,#'base:if (app ,#'base:hash-has-key? area key)
                  (app (local want-non-negative) (app ,#'base:symbol->string key) (app (local require-field) area key))
                  default)))
       ((leading) (app gap (literal line_gap) (app ,#'base:quotient (app ,#'base:add1 cell) (literal 2))))
       ((between) (app gap (literal note_gap) leading))
       ((clearance) (app gap (literal clearance) (app ,#'base:* (literal 2) em)))
       ((adjustment) (,#'base:if (app ,#'base:hash-has-key? area (literal adjustment))
                       (app (local require-field) area (literal adjustment)) (literal "page")))
       (() (,#'base:begin ,(page-unless setting "parallel adjustment") (app ,#'base:values)))
       ((measure) (app ,#'base:* cell count)))
      ,(page-unless size "parallel size")
      (app ,construct edge cell measure leading between clearance ,spread)))
  (define dimensions (required 'cell 'em 'want-positive
                               (required 'count 'characters_per_line 'want-positive geometry)))
  (define closed
    '(app (local closed!) (literal "parallel_area") area
          (datum (edge em characters_per_line line_gap note_gap clearance adjustment))))
  (define read
    `(,#'base:let-values (((area) (app (local want-object) (literal "parallel_area")
                                       (app (local require-field) page (literal parallel_area)))))
       ,(side-effect closed (required 'edge 'edge 'want-string (side-effect check-edge dimensions)))))
  (check model model-path (cdr (definition model 'parse-parallel-area))
         `(,#'base:#%plain-lambda (page vertical? em across)
            ,(conjunction `(app ,#'base:hash-has-key? page (literal parallel_area)) read))))

;;; Read each scalar through its closed page object before the overflow and paragraph checks.
(: page-reader (-> Node Any))
(define (page-reader make-grid)
  (define (measured [message : Any] [expression : Any])
    `(app (local measured-field) line ,message (,#'base:#%plain-lambda () ,expression)))
  (define page
    `(,#'base:let-values (((page) (app (local want-object) (literal "page")
                                       (app (local require-field) request (literal page)))))
       (app (local closed!) (literal "page") page
            (datum (em characters_per_line lines_per_column columns line_gap column_gap
                    parallel_area orphan_minimum_lines widow_minimum_lines labels)))
       page))
  (define (field [id : Symbol] [type : Symbol] [reader : Symbol])
    (define key (gensym 'key))
    (define label `(app ,#'base:symbol->string ,key))
    (define reason `(app ,#'base:format (literal "invalid page ~a") ,key))
    (define present `(app (local ,reader) ,label (app (local require-field) body ,key)))
    (define minimum
      `(,#'base:let-values (((value) (app (local field) body ,key)))
         (,#'base:if (app (local present?) value) (app (local want-count) ,label value) (literal 1))))
    (define call (measured reason (if (eq? id 'minimum) minimum present)))
    `((() (,#'base:begin (signature (:-internal ,id (Symbol -> ,type))) (app ,#'base:values)))
      ((,id) (,#'base:#%plain-lambda (,key) ,call))))
  (define dimensions
    `(,#'base:let-values (((measure) (app (local grid-span) em characters (literal 0))))
       (app ,#'base:list measure
            (app (local grid-span) measure columns column-gap)
            (app (local grid-span) em lines line-gap))))
  (define measure `(app ,#'unsafe-car dimensions))
  (define rest `(app ,#'unsafe-cdr dimensions))
  `(,#'base:#%plain-lambda (request mode line)
     (,#'base:let-values (((body) ,(measured '(literal "invalid page") page)))
       (,#'base:letrec-values
        (,@(field 'count 'Positive-Integer 'want-positive)
         ,@(field 'gap 'Natural 'want-non-negative)
         ((em) (app count (literal em)))
         ((characters) (app count (literal characters_per_line)))
         ((lines) (app count (literal lines_per_column)))
         ((columns) (app count (literal columns)))
         ((line-gap) (app gap (literal line_gap)))
         ((column-gap) (app gap (literal column_gap)))
         ,@(field 'minimum 'Positive-Integer 'want-count)
         ((dimensions) ,(measured '(literal "page dimension exceeds i32") dimensions))
         ((vertical?) (app ,#'base:eq? mode (literal vertical-rl)))
         ((orphans) (app minimum (literal orphan_minimum_lines)))
         ((widows) (app minimum (literal widow_minimum_lines)))
         ((band) ,(measured '(literal "invalid parallel note area")
                            `(app (local parse-parallel-area) body vertical? em (app ,#'unsafe-car ,rest))))
         ((inline) (app ,#'base:+ (app ,#'unsafe-car ,rest) (app (local parallel-width) band)))
         ((block) (app ,#'unsafe-car (app ,#'unsafe-cdr ,rest))))
        (app ,make-grid (page-coordinate page-width block inline) (page-coordinate page-height inline block)
             ,measure mode em lines columns
             (app ,#'base:+ em line-gap)
             (app ,#'base:+ ,measure column-gap)
             orphans widows band
             ,(measured '(literal "invalid page labels") '(app (local page-labels) body)))))))

;;; Each exception key starts an empty set and visits all physical page numbers in order.
(: label-exceptions (-> Any))
(define (label-exceptions)
  (define insert
    `(,#'base:let-values (((physical) (app (local want-positive) (literal "physical page") item)))
       ,(page-when `(app ,#'base:hash-has-key? seen physical)
                   '(app (local fail-input) (literal "repeated page number")))
       (app ,#'base:hash-set! seen physical (literal #t))))
  (define numbers '(app (local want-array) (literal "page numbers") (app (local require-field) copy key)))
  (define selection
    `(,#'base:letrec-values
      ((() (,#'base:begin (signature (:-internal seen (Mutable-HashTable Positive-Integer Boolean)))
            (app ,#'base:values)))
       ((seen) (app ,#'base:make-hash)))
      ,(each-item numbers 'item insert)))
  (each-item '(datum (omit_heads_on omit_numbers_on bottom_center_numbers_on)) 'key selection
             #:when `(app ,#'base:hash-has-key? copy key)))

;;; Only present settings are read, and an even running head requires an odd one.
(: requested-labels (-> Any))
(define (requested-labels)
  (define (has [key : Symbol]) `(app ,#'base:hash-has-key? copy (literal ,key)))
  (define (read [key : Symbol]) `(app (local require-field) copy (literal ,key)))
  (define (validate [key : Symbol] [condition : Any] [message : String])
    (page-when (conjunction (has key) `(app ,#'base:not ,condition))
               `(app (local fail-input) (literal ,message))))
  (define (choice [key : Symbol] [values : (Listof String)] [message : String])
    (validate key `(app ,#'base:member ,(read key) (datum ,values)) message))
  (define numbers-only
    (conjunction `(app ,#'base:not ,(has 'even_head)) (has 'page_number)))
  (define required (disjunction (has 'odd_head) numbers-only))
  (define title
    `(,#'base:let-values (((title) (app (local want-object) (literal "head") (app (local require-field) copy name))))
       (app (local closed!) (literal "head") title (datum (text size)))
       (app (local identifier) title (literal text))
       (app (local parse-size) (literal "head") (app (local require-field) title (literal size)))))
  (define edge
    (page-unless
     `(app ,#'base:member (app (local require-field) copy position)
           (datum ("top-outer" "top-center" "bottom-outer" "bottom-center" "fore-edge")))
     "invalid label edge"))
  (define fields
    '(odd_head even_head page_number head_position number_position gap inset pair_spacing number_clearance
               omit_heads_on omit_numbers_on bottom_center_numbers_on))
  (define copy '(app (local want-object) (literal "labels") (app (local require-field) page (literal labels))))
  `(,#'base:#%plain-lambda (page)
     (,#'base:if (app ,#'base:hash-has-key? page (literal labels))
       (,#'base:let-values (((copy) ,copy))
         (app (local closed!) (literal "labels") copy (datum ,fields))
         ,(label-exceptions)
         ,(each-item '(datum (head_position number_position)) 'position edge
                     #:when `(app ,#'base:hash-has-key? copy position))
         ,(page-when (has 'gap) `(app (local want-non-negative) (literal "gap") ,(read 'gap)))
         ,(validate 'inset `(app ,#'base:boolean? ,(read 'inset)) "invalid label inset")
         ,(choice 'pair_spacing '("double" "one-and-half") "invalid label spacing")
         ,(choice 'number_clearance '("adjacent" "overlap") "invalid number clearance")
         ,(page-unless required "missing running head")
         ,(each-item '(datum (odd_head even_head)) 'name title
                     #:when `(app ,#'base:hash-has-key? copy name))
         ,(page-when (has 'page_number) `(app (local parse-size) (literal "page number") ,(read 'page_number)))
         copy)
       (literal #f))))

;;; The presence test must guard the lookup because an explicit null is a value.
(: block-property (-> Symbol Symbol Symbol Any))
(define (block-property object key parse)
  `(app (local ,parse) (literal ,(symbol->string key)) (app (local require-field) ,object (literal ,key))))

(: optional-property (-> Symbol Symbol Any))
(define (optional-property key parse)
  (conjunction `(app ,#'base:hash-has-key? body (literal ,key)) (block-property 'body key parse)))

(: block-field (-> String Any Any))
(define (block-field reason expression)
  `(app (local measured-field) line (literal ,reason) (,#'base:#%plain-lambda () ,expression)))

(: block-default (-> Symbol Any Any))
(define (block-default key initial)
  `(app ,#'base:hash-ref body (literal ,key) (,#'base:#%plain-lambda () (literal ,initial))))

;;; An endnote identifies its target before any search for an earlier body cluster.
(: endnote-input (-> Node Any))
(define (endnote-input make-note)
  (define keys '(id kind text anchor continuation_indent line_gap first_line_characters))
  (define mark (block-property 'body 'anchor 'want-object))
  (define cells (optional-property 'first_line_characters 'want-positive))
  (define amount `(app (local want-positive) (literal "continuation_indent") ,(block-default 'continuation_indent 2)))
  (define indent (page-when `(app ,#'base:> indent (literal 2)) '(app (local fail-input) (literal "invalid endnote indent"))))
  (define note
    `(,#'base:let-values (((cells) ,cells))
       (,#'base:let-values (((indent) ,amount))
         ,indent
         (app ,make-note (app (local identifier) mark (literal block_id))
              ,(block-property 'mark 'offset 'want-offset) cells indent ,(optional-property 'line_gap 'want-non-negative)))))
  (define target
    `(,#'base:let-values (((mark) ,mark))
       ,(side-effect '(app (local closed!) (literal "anchor") mark (datum (block_id offset))) note)))
  (define check (side-effect `(app (local closed!) (literal "endnote") body (datum ,keys)) target))
  (conjunction `(app ,#'base:equal? ,(block-default 'kind #f) (literal "endnote"))
               (block-field "invalid endnote" check)))

;;; Only cut-in headings admit the optional spacing record and the compact form.
(: inline-input (-> Node Any))
(define (inline-input make-title)
  (define cut? `(app ,#'base:equal? (app (local require-field) body (literal kind)) (literal "cut-in-heading")))
  (define keys `(,#'base:if cut? (datum (id kind text gap spacing compact_foot)) (datum (id kind text gap))))
  (define parts (block-property 'body 'spacing 'want-object))
  (define spacing
    (conjunction `(app ,#'base:hash-has-key? body (literal spacing))
                 `(,#'base:let-values (((parts) ,parts))
                    (app (local closed!) (literal "spacing") parts (datum (indent line_gap)))
                    (app ,#'base:cons ,(block-property 'parts 'indent 'want-non-negative)
                         ,(block-property 'parts 'line_gap 'want-non-negative)))))
  (define result
    `(,#'base:let-values (((spacing) ,spacing))
       (app ,make-title cut? ,(optional-property 'gap 'want-non-negative) spacing compact)))
  (define compact
    `(,#'base:let-values (((compact) ,(block-default 'compact_foot #f)))
       ,(side-effect (page-unless `(app ,#'base:boolean? compact) "invalid compact_foot") result)))
  `(,#'base:let-values (((cut?) ,cut?))
     ,(side-effect `(app (local closed!) (literal "heading") body ,keys) compact)))

;;; Check the five allowed boundaries, the even-page choice and the minimum width of a span.
(: heading-input (-> Node Any))
(define (heading-input make-heading)
  (define keys '(id kind text line_span column_span first_column even_page_end break_before))
  (define (is [choice : String]) `(app ,#'base:equal? move (literal ,choice)))
  (define even (page-unless (disjunction (is "move") (is "keep")) "invalid heading option"))
  (define start `(app (local want-string) (literal "break_before") ,(block-default 'break_before "auto")))
  (define legal (page-unless `(app ,#'base:member boundary (datum ("auto" "column" "page" "recto" "verso")))
                             "invalid heading start"))
  (define too-small (conjunction 'columns `(app ,#'base:< columns (literal 2))))
  (define missing (conjunction 'first `(app ,#'base:not columns)))
  (define invalid (page-when (disjunction too-small missing) '(app (local fail-input) (literal "invalid column span"))))
  (define span
    `(,#'base:let-values (((columns) ,(optional-property 'column_span 'want-positive)))
       (,#'base:let-values (((first) ,(optional-property 'first_column 'want-non-negative)))
         ,invalid
         (app ,make-heading ,(block-property 'body 'line_span 'want-positive) ,(is "move") boundary columns first))))
  (define boundary `(,#'base:let-values (((boundary) ,start)) ,(side-effect legal span)))
  (define data `(,#'base:let-values (((move) ,(block-default 'even_page_end "keep"))) ,(side-effect even boundary)))
  (side-effect `(app (local closed!) (literal "heading") body (datum ,keys)) data))

(: block-kind (-> Node Node Any))
(define (block-kind make-title make-heading)
  (define key '(app (local require-field) body (literal kind)))
  (define plain `(app ,#'base:equal? ,key (literal "paragraph")))
  (define shared `(app ,#'base:member ,key (datum ("run-in-heading" "cut-in-heading"))))
  (define heading `(app ,#'base:equal? ,key (literal "heading")))
  (define read
    `(,#'base:if note (,#'base:let-values () (literal #f))
       (,#'base:if ,plain
         (,#'base:let-values () (app (local closed!) (literal "paragraph") body (datum (id kind text))) (literal #f))
         (,#'base:if ,shared (,#'base:let-values () ,(inline-input make-title))
           (,#'base:if ,heading (,#'base:let-values () ,(heading-input make-heading))
             (,#'base:let-values () (app (local fail-input) (literal "unknown block kind"))))))))
  (block-field "invalid block" read))

;;; The inner paragraph inherits both dimensions and cannot supply either one itself.
(: block-content (-> Any))
(define (block-content)
  (define (present [key : Symbol]) `(app ,#'base:hash-has-key? inner (literal ,key)))
  (define reject-override
    (page-when (disjunction (present 'line_extent) (present 'writing_mode))
               '(app (local fail-input) (literal "conflicting document settings"))))
  (block-field "invalid block text"
               `(,#'base:let-values (((inner) ,(block-property 'body 'text 'want-object))) ,reject-override inner)))

;;; Follow the vector expansion from the request array through every parsed cluster.
(: cluster-vector-fill (-> Any))
(define (cluster-vector-fill)
  (define available `(app ,#'unsafe-fxmax (literal 4) (app ,#'unsafe-fx* (literal 2) capacity)))
  (define grow
    `(,#'base:let-values ()
      (,#'base:let-values (((more) ,available))
       (,#'base:let-values (((larger) (app ,#'base:make-vector more value)))
        (app ,#'base:vector-copy! larger (literal 0) data)
        (,#'base:set! capacity more) (,#'base:set! data larger)))))
  (define insert `(,#'base:let-values () (app ,#'unsafe-vector-set! data used value)))
  (define parse '(app (local parse-cluster) index one limit))
  (define put
    `(,#'base:let-values (((value) (,#'base:let-values () ,parse)))
      (,#'base:if (app ,#'unsafe-fx= used capacity) ,grow ,insert)
      (,#'base:set! used (app ,#'unsafe-fx+ used (literal 1)))))
  (define none `(app ,#'base:values))
  (define action `(,#'base:let-values () (,#'base:let-values () ,put) ,none))
  (define step `(,#'base:let-values ((() ,action)) ,none))
  (define recur `(app fill rest (app ,#'base:+ position (literal 1))))
  (define ready `(,#'base:begin ,(conjunction loop-ready '(literal #t)) (literal #t)))
  (define advance
    `(,#'base:let-values ()
      (,#'base:let-values ((() ,step)) (,#'base:if ,(loop-next #t) ,recur ,none))))
  (define iteration
    `(,#'base:let-values (((one) (app ,#'unsafe-car remaining)))
      (,#'base:let-values (((rest) (app ,#'unsafe-cdr remaining)))
       (,#'base:let-values (((index) position)) (,#'base:if ,ready ,advance ,none)))))
  (define pending (conjunction `(app ,#'base:pair? remaining) '(literal #t)))
  (define walk `(,#'base:#%plain-lambda (remaining position) (,#'base:if ,pending ,iteration ,none)))
  (define array '(app (local want-array) (literal "clusters") (app (local require-field) body (literal clusters))))
  `(,#'base:begin
    (,#'base:let-values ()
     (,#'base:let-values (((items) ,array))
      (,#'base:let-values (((start) (literal 0)))
       ,(sequence-guard 'check-list 'items) ,(sequence-guard 'check-naturals 'start)
       (app (,#'base:letrec-values (((fill) ,walk)) fill) items start))))
    (app ,#'base:void)))

;;; A partial final vector keeps exactly the entries that the loop wrote.
(: cluster-vector (-> Any))
(define (cluster-vector)
  (define (select [size : Node] [read : Node])
    `(,#'base:if (app ,#'unsafe-fx< first (app ,size original))
      (app ,read original first) (app ,#'base:vector-ref original first)))
  (define initial
    `(,#'base:let-values (((first) (literal 0)) ((original) data))
      (,#'base:if (app ,#'base:impersonator? original)
        ,(select #'unsafe-vector-length #'unsafe-vector-ref)
        ,(select #'unsafe-vector*-length #'unsafe-vector*-ref))))
  (define (typed [name : Symbol])
    `(() (,#'base:begin (signature (:-internal ,name (Vectorof cluster))) (app ,#'base:values))))
  (define trim
    `(,#'base:let-values ()
      (,#'base:letrec-values (,(typed 'new-vs) ((result) (app ,#'base:make-vector used ,initial)))
       (app ,#'base:vector-copy! result (literal 1) data (literal 1) used) result)))
  `(,#'base:let-values ()
    (,#'base:let-values (((capacity) (literal 0)))
     (,#'base:letrec-values (,(typed 'vs) ((data) (app ,#'base:vector)) ((used) (literal 0)))
      ,(cluster-vector-fill)
      (,#'base:if (app ,#'base:= used (app ,#'unsafe-vector-length data)) (,#'base:let-values () data) ,trim)))))

;;; The incoming offset is the previous end, starting at byte zero.
(: cluster-vector-end (-> Any))
(define (cluster-vector-end)
  (define adjacent `(app ,#'base:= offset ,(note-member 'item 0)))
  (define positive `(app ,#'base:< offset last))
  (define checks (conjunction adjacent (conjunction positive '(app (local utf8-boundary?) source last))))
  (define test (page-unless checks "invalid measured range"))
  (define read `(,#'base:let-values (((last) ,(note-member 'item 1))) ,test last))
  (define step
    `(,#'base:let-values (((updated) (,#'base:let-values () ,read))) (app ,#'base:values updated)))
  (define recur `(app walk next (app ,#'unsafe-fx+ (literal 1) pos)))
  (define advance
    `(,#'base:let-values ()
      (,#'base:let-values (((next) ,step)) (,#'base:if ,(loop-next #f) ,recur next))))
  (define iteration
    `(,#'base:let-values (((item) (app ,#'unsafe-vector-ref vec pos)))
      (,#'base:if ,loop-ready ,advance offset)))
  (define visit
    `(,#'base:#%plain-lambda (offset pos)
       (,#'base:let-values () (,#'base:if (app ,#'unsafe-fx< pos len) ,iteration offset))))
  (define input
    `(,#'base:let-values (((raw) entries)) ,(sequence-guard 'check-vector 'raw)
      (app ,#'base:values raw (app ,#'unsafe-vector-length raw))))
  `(,#'base:let-values (((initial) (,#'base:let-values (((seed) (literal 0))) seed)))
    (,#'base:let-values (((vec len) ,input)) (app ,#'base:void)
     (app (,#'base:letrec-values (((walk) ,visit)) walk) initial (literal 0)))))

;;; Match resolves the pair destructuring before either offset is converted.
(: offset-reader (-> Any))
(define (offset-reader)
  (define invalid '(app (local fail-input) (literal "~a is not a pair of offsets") what))
  (define failure
    `(,#'base:#%plain-lambda ()
      (app ,#'match:error input (app ,#'syntax-srclocs match-location) (literal match))))
  (define wrong `(,#'base:let-values () (app reject-pair)))
  (define reject-pair
    `(,#'base:#%plain-lambda ()
       (,#'base:let-values () (,#'base:let-values () (,#'base:let-values () ,invalid)))))
  (define order
    (page-when `(app ,#'base:> start end)
               '(app (local fail-input) (literal "~a runs backwards") what)))
  (define within
    (page-when `(app ,#'base:> end limit)
               '(app (local fail-input) (literal "~a ends at ~a, past the ~a byte(s) of source") what end limit)))
  (define pair
    `(,#'base:let-values (((last-value) second-byte))
      (,#'base:let-values (((first-value) first-byte))
       (,#'base:let-values ()
        (,#'base:let-values (((start) (app (local want-offset) what first-value)))
         (,#'base:let-values (((end) (app (local want-offset) what last-value)))
          ,order ,within (app ,#'base:values start end)))))))
  (define (take-one [input : Symbol] [item : Symbol] [remaining : Symbol] [next : Any])
    `(,#'base:if (app ,#'base:pair? ,input)
       (,#'base:let-values ()
        (,#'base:let-values (((,item) (app ,#'unsafe-car ,input)))
         (,#'base:let-values (((,remaining) (app ,#'unsafe-cdr ,input))) ,next)))
       ,wrong))
  (define done
    `(,#'base:if (app ,#'base:null? tail)
       (,#'base:let-values () (,#'base:let-values () (,#'base:let-values () ,pair))) ,wrong))
  (define second (take-one 'rest 'second-byte 'tail done))
  (define first (take-one 'input 'first-byte 'rest second))
  `(,#'base:#%plain-lambda (what value limit)
    (,#'base:let-values (((input) (app (local want-array) what value)))
     (,#'base:let-values (((unmatched) ,failure))
      (,#'base:let-values (((next) (,#'base:#%plain-lambda ()
                                    (,#'base:let-values (((reject-pair) ,reject-pair)) ,first))))
       (,#'base:begin input (,#'base:let-values () (app next))))))))

;;; Keep each optional measurement tied to its own lexical binding.
(: cluster-measurements (-> Node Any))
(define (cluster-measurements constructor)
  (define (label [text : String]) `(app ,#'base:format (literal ,text) index))
  (define (optional [key : Symbol] [name : Symbol] [decode : Any])
    `(,#'base:let-values (((,name) (app (local field) object (literal ,key))))
      (,#'base:if (app (local present?) ,name) ,decode (literal #f))))
  (define size (optional 'size 's `(app (local parse-size) ,(label "cluster ~a size") s)))
  (define frame (optional 'frame 'f `(app (local want-enum) ,(label "cluster ~a frame") f (local frames))))
  (define role (optional 'role 'r `(app (local want-enum) ,(label "cluster ~a role") r (local roles))))
  (define closed `(app (local closed!) ,(label "cluster ~a") object (datum (range advance size frame role))))
  (define bytes `(app (local parse-range) ,(label "cluster ~a range")
                      (app (local require-cluster) object (literal range) index) limit))
  (define advance `(app (local want-non-negative) ,(label "cluster ~a advance")
                        (app (local require-cluster) object (literal advance) index)))
  (define body
    `(,#'base:let-values (((start end) ,bytes))
      (,#'base:let-values (((advance) ,advance))
       (,#'base:let-values (((size) ,size))
        (,#'base:let-values (((frame) ,frame))
         (,#'base:let-values (((role) ,role)) (app ,constructor start end advance size frame role)))))))
  `(,#'base:#%plain-lambda (index value limit)
    (,#'base:let-values (((object) (app (local want-object) ,(label "cluster ~a") value)))
     ,(side-effect closed body))))

(: cluster-fields (-> Node Node Void))
(define (cluster-fields model constructor)
  (define-values (_missing _make missing?) (request-record model 'missing #f '() model-path))
  (define (verify [name : Symbol] [pattern : Any])
    (check model model-path (cdr (definition model name)) pattern))
  (verify 'frames '(datum (("full-em" . full-em) ("proportional" . proportional) ("half-em" . half-em))))
  (verify 'roles '(datum (("text" . text) ("decimal-point" . decimal-point)
                          ("digit-group-separator" . digit-group-separator) ("sentence-medial" . sentence-medial)
                          ("sentence-terminator" . sentence-terminator) ("grouped-numeral" . grouped-numeral)
                          ("unit-symbol" . unit-symbol) ("quantity-symbol" . quantity-symbol)
                          ("formula" . formula) ("warichu-bracket" . warichu-bracket))))
  (verify 'require-cluster
          `(,#'base:#%plain-lambda (object name index)
            (,#'base:let-values (((found) (app (local field) object name)))
             ,(page-when `(app ,missing? found)
                         '(app (local fail-input) (literal "cluster ~a does not state ~a") index name))
             found)))
  (verify 'parse-range (offset-reader))
  (verify 'parse-cluster (cluster-measurements constructor)))

;;; Check the frame override and Appendix A membership against the exact byte slice.
(: cluster-key-body (-> Any))
(define (cluster-key-body)
  (define first (note-member 'held 0))
  (define last (note-member 'held 1))
  (define frame (disjunction (note-member 'held 4) 'default-frame))
  (define fixed `(app ,#'base:not (app ,#'base:eq? ,frame (literal proportional))))
  (define slice `(app (local source-slice) source ,first ,last))
  (define codes `(app ,#'base:map ,#'base:char->integer (app ,#'base:string->list ,slice)))
  (define count `(app ,#'base:length key))
  (define keys '(external "engines/racket/tables.rkt" appendix-a-keys))
  (define listed (conjunction `(app ,#'unsafe-fx= ,count (literal 2)) `(app ,#'base:hash-has-key? ,keys key)))
  (define multi (conjunction `(app ,#'unsafe-fx> ,count (literal 1)) `(app ,#'base:not ,listed)))
  (define failure
    '(app (local fail-input)
      (literal "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key")))
  (define valid (conjunction `(app (local utf8-boundary?) source ,first) `(app (local utf8-boundary?) source ,last)))
  `(,#'base:let-values ()
    ,(page-unless `(app ,#'base:= ,first cursor) "~a cluster ~a starts at ~a instead of ~a" 'what 'index first 'cursor)
    ,(page-unless `(app ,#'base:< ,first ,last) "~a cluster ~a has an empty range" 'what 'index)
    ,(page-unless valid "~a cluster ~a splits a UTF-8 scalar" 'what 'index)
    (,#'base:let-values (((key) ,codes)) ,(page-when (conjunction fixed multi) failure))
    ,last))

(: cluster-key-walk (-> Any))
(define (cluster-key-walk)
  (define step
    `(,#'base:let-values (((updated) ,(cluster-key-body))) (app ,#'base:values updated)))
  (define recur `(app walk next (app ,#'unsafe-fx+ (literal 1) pos) (app ,#'base:+ ordinal (literal 1))))
  (define advance
    `(,#'base:let-values ()
      (,#'base:let-values (((next) ,step)) (,#'base:if ,(loop-next #t) ,recur next))))
  (define ready `(,#'base:begin ,(conjunction loop-ready '(literal #t)) (literal #t)))
  (define iteration
    `(,#'base:let-values (((held) (app ,#'unsafe-vector-ref vec pos)))
      (,#'base:let-values (((index) ordinal)) (,#'base:if ,ready ,advance cursor))))
  (define more (conjunction `(app ,#'unsafe-fx< pos len) '(literal #t)))
  (define visit
    `(,#'base:#%plain-lambda (cursor pos ordinal)
       (,#'base:let-values () (,#'base:if ,more ,iteration cursor))))
  (define input
    `(,#'base:let-values (((raw) clusters)) ,(sequence-guard 'check-vector 'raw)
      (app ,#'base:values raw (app ,#'unsafe-vector-length raw))))
  `(,#'base:let-values (((initial) (,#'base:let-values (((seed) (literal 0))) seed)))
    (,#'base:let-values (((vec len) ,input))
     (,#'base:let-values (((start) (literal 0)))
      (app ,#'base:void) ,(sequence-guard 'check-naturals 'start)
      (app (,#'base:letrec-values (((walk) ,visit)) walk) initial (literal 0) start)))))

(: cluster-admission (-> Node Void))
(define (cluster-admission model)
  (check model model-path (cdr (definition model 'source-slice))
         `(,#'base:#%plain-lambda (source start end)
           (app ,#'base:bytes->string/utf-8 (app ,#'base:subbytes source start end) (literal ,#\uFFFD))))
  (check model model-path (cdr (definition model 'cluster-text))
    `(,#'base:#%plain-lambda (para one)
       (app (local source-slice) ,(note-member 'para 0) ,(note-member 'one 0) ,(note-member 'one 1))))
  (define bytes `(app ,#'unsafe-bytes-length source))
  (define count `(app ,#'unsafe-vector-length clusters))
  (define empty (conjunction `(app ,#'unsafe-fx= ,bytes (literal 0)) `(app ,#'base:positive? ,count)))
  (define missing (conjunction `(app ,#'base:positive? ,bytes) `(app ,#'unsafe-fx= ,count (literal 0))))
  (define a (page-when empty '(app (local fail-input) (literal "~a has clusters over an empty source") what)))
  (define b (page-when missing '(app (local fail-input) (literal "~a leaves its source uncovered") what)))
  (define end (page-unless `(app ,#'base:= total ,bytes) "~a clusters cover ~a of ~a bytes" 'what 'total bytes))
  (define walk `(,#'base:let-values (((total) ,(cluster-key-walk))) ,end))
  (check model model-path (cdr (definition model 'validate-clusters))
         `(,#'base:#%plain-lambda (what source default-frame clusters)
           ,(side-effect a (side-effect b walk)))))

(: cluster-reader (-> Node Void))
(define (cluster-reader model)
  (define-values (_cluster constructor _test)
    (request-record model 'cluster #f '(start end advance size frame role) model-path))
  (cluster-fields model constructor)
  (cluster-admission model)
  (define prefix `(app ,#'base:bytes->string/utf-8 (app ,#'base:subbytes source (literal 0) offset)))
  (check model model-path (cdr (definition model 'utf8-boundary?))
         `(,#'base:#%plain-lambda (source offset)
           ,(handled #'base:exn:fail? '(literal #f) prefix '(literal #t))))
  (define full (page-unless `(app ,#'base:= end limit) "incomplete source coverage"))
  (check model model-path (cdr (definition model 'measured-clusters))
         `(,#'base:#%plain-lambda (body source)
           (,#'base:let-values (((limit) (app ,#'unsafe-bytes-length source)))
            (,#'base:letrec-values (((entries) ,(cluster-vector)) ((end) ,(cluster-vector-end)))
             ,full entries)))))

;;; Decoding an annotation shares the cluster walk with a paragraph and admits no paragraph options.
(: annotation-input (-> Node Any))
(define (annotation-input make)
  (define (member [key : Symbol]) `(app (local field-or-fail) object (literal ,key) what))
  (define (label [message : String]) `(app ,#'base:format (literal ,message) what))
  (define source `(app ,#'base:string->bytes/utf-8 (app (local want-string) ,(label "~a source") ,(member 'source))))
  (define size `(app (local parse-size) ,(label "~a size") ,(member 'size)))
  (define frame `(app (local want-enum) ,(label "~a frame") ,(member 'frame) (local frames)))
  (define text
    `(,#'base:let-values (((source) ,source))
      (,#'base:let-values (((size) ,size))
       (,#'base:let-values (((frame) ,frame))
        (,#'base:let-values (((clusters) (app (local measured-clusters) object source)))
         (app ,make source size frame clusters))))))
  `(,#'base:#%plain-lambda (what value)
    (,#'base:let-values (((object) (app (local want-object) what value)))
     ,(side-effect '(app (local closed!) what object (datum (source size frame clusters))) text))))

;;; Map every item in order, including the checked initial state and the final reversal.
(: measured-list (->* (Any Symbol Any) ((Option Symbol)) Any))
(define (measured-list source item body [index #f])
  (define state (gensym 'reversed))
  (define step `(app ,#'base:cons (,#'base:let-values () ,body) ,state))
  (define entries (fold-items source item (list state) (list #'base:null) step #:index index #:list? #t))
  `(app ,#'base:reverse ,entries))

(: construct-field (-> Symbol String Any))
(define (construct-field key label)
  `(app (local field-or-fail) object (literal ,key) (literal ,label)))

;;; Check absolute base intervals against the source and relative reading intervals against the annotation.
(: ruby-input (-> Node Any))
(define (ruby-input make)
  (define (label [message : String]) `(app ,#'base:format (literal ,message) index))
  (define (range [key : Symbol] [message : String] [limit : Any])
    `(app (local parse-range) ,(label message) ,(construct-field key "a ruby run") ,limit))
  (define (edge [text : Symbol] [at : Symbol]) `(app (local utf8-boundary?) ,text ,at))
  (define tests
    (list `(app ,#'base:<= first base-start) `(app ,#'base:< base-start base-end)
          `(app ,#'base:< annotation-start annotation-end)
          (edge 'source 'base-start) (edge 'source 'base-end) (edge 'annotation 'annotation-start)))
  (define valid (foldr conjunction (edge 'annotation 'annotation-end) tests))
  (define base (range 'base "ruby run ~a base" 'base-limit))
  (define mark (range 'annotation "ruby run ~a annotation" `(app ,#'unsafe-bytes-length annotation)))
  (define spans
    `(,#'base:let-values (((base-start base-end) ,base))
      (,#'base:let-values (((annotation-start annotation-end) ,mark))
       ,(page-unless valid "invalid ruby run range")
       (app ,make base-start base-end annotation-start annotation-end))))
  (define fields `(app (local closed!) ,(label "ruby run ~a") object (datum (base annotation))))
  (define read
    `(,#'base:let-values (((object) (app (local want-object) ,(label "ruby run ~a") run)))
      ,(side-effect fields spans)))
  `(,#'base:#%plain-lambda (value source first base-limit annotation)
    ,(measured-list '(app (local want-array) (literal "ruby runs") value) 'run read 'index)))

;;; The script side can only be supplied on a document script.
(: annotated-construct (-> Node Node Any))
(define (annotated-construct make payload)
  (define script? (conjunction 'document? `(app ,#'base:eq? kind (literal script))))
  (define keys `(,#'base:if ,script? (datum (kind range annotation position)) (datum (kind range annotation))))
  (define fields `(app (local closed!) (literal "a construct") object ,keys))
  (define side `(app ,#'base:hash-ref object (literal position) (,#'base:#%plain-lambda () (literal "superscript"))))
  (define below `(app ,#'base:equal? side (literal "subscript")))
  (define valid (disjunction `(app ,#'base:equal? side (literal "superscript")) below))
  (define mark `(app (local validate-shaped-value) (literal "the construct annotation")
                    ,(construct-field 'annotation "the construct")))
  (side-effect fields
    `(,#'base:let-values (((side) ,side))
      ,(page-unless valid "invalid script position")
      (app ,make kind start end (app ,payload ,mark ,below)))))

(: ruby-construct (-> Node Node Any))
(define (ruby-construct make payload)
  (define fields '(app (local closed!) (literal "a construct") object (datum (kind range ruby_kind annotation runs))))
  (define (field [key : Symbol]) (construct-field key "a ruby construct"))
  (define kind `(app (local want-enum) (literal "ruby_kind") ,(field 'ruby_kind) (local ruby-kinds)))
  (define mark `(app (local validate-shaped-value) (literal "the ruby annotation") ,(field 'annotation)))
  (define runs `(app (local parse-ruby-runs) ,(field 'runs) source start end (app ,#'unsafe-struct-ref annotation (literal 0))))
  (side-effect fields
    `(,#'base:let-values (((ruby-kind) ,kind))
      (,#'base:let-values (((annotation) ,mark))
       (app ,make kind start end (app ,payload ruby-kind annotation ,runs))))))

(: construct-input (-> (-> Symbol (Listof Symbol) Node) Any))
(define (construct-input record)
  (define make (record 'construct '(kind start end payload)))
  (define (plain [keys : (Listof Symbol)] [payload : Any])
    (list `(app (local closed!) (literal "a construct") object (datum (kind range ,@keys)))
          `(app ,make kind start end ,payload)))
  (define simple (plain '() `(app ,(record 'no-payload '()))))
  (define dots
    (plain '(mark) `(app ,(record 'mark-payload '(mark))
                         (app (local want-scalar) (literal "mark") ,(construct-field 'mark "an emphasis-dots construct")))))
  (define cells
    (plain '(cells) `(app ,(record 'count-payload '(cells))
                          (app (local want-count) (literal "cells") ,(construct-field 'cells "a jidori construct")))))
  (define lines
    (plain '(columns line_gap)
           `(app ,(record 'furiwake-payload '(columns line-gap))
              (app (local want-count) (literal "columns") ,(construct-field 'columns "a furiwake construct"))
              (app (local want-non-negative) (literal "line_gap") ,(construct-field 'line_gap "a furiwake construct")))))
  (define annotated (annotated-construct make (record 'annotation-payload '(annotation subscript?))))
  (define ruby (ruby-construct make (record 'ruby-payload '(kind annotation runs))))
  (define (test [key : Symbol]) `(app ,#'base:equal? tag (literal ,key)))
  (define (either [key : Symbol] [rest : Any]) `(,#'base:if ,(test key) (literal #t) ,rest))
  (define (arm [condition : Any] [actions : (Listof Any)] [rest : Any])
    `(,#'base:if ,condition (,#'base:let-values () ,@actions) ,rest))
  (define fallback `(,#'base:let-values () (app (local fail-input) (literal "a construct names the kind `~a`") kind)))
  (define last-case (arm `(,#'base:begin ,(test 'ruby) (literal #t)) (list ruby) fallback))
  (define dispatch
    (arm (either 'tate-chu-yoko (either 'warichu (test 'formula))) simple
        (arm (test 'emphasis-dots) dots
         (arm (test 'jidori) cells
          (arm (test 'furiwake) lines
           (arm (either 'reference-mark (test 'script)) (list annotated) last-case))))))
  (define kind `(app (local want-enum) (literal "a construct kind") ,(construct-field 'kind "a construct") (local construct-kinds)))
  (define span `(app (local parse-range) (literal "a construct range") ,(construct-field 'range "a construct") limit))
  `(,#'base:#%plain-lambda (value source document?)
    (,#'base:let-values (((limit) (app ,#'unsafe-bytes-length source)))
     (,#'base:let-values (((object) (app (local want-object) (literal "a construct") value)))
      (,#'base:let-values (((kind) ,kind))
       (,#'base:let-values (((start end) ,span))
        (,#'base:let-values (((tag) kind)) ,dispatch)))))))

;;; Read the adjacent scalars from the complete sequence, including multi-byte characters.
(: pair-neighbors (-> Any))
(define (pair-neighbors)
  (define width `(app ,#'unsafe-bytes-length (app ,#'base:string->bytes/utf-8 (app ,#'base:string character))))
  (define (select [at : Symbol] [previous : Symbol])
    `(,#'base:if (app ,#'base:= ,at offset) (app ,#'base:char->integer character) ,previous))
  (define recur
    `(app walk (app ,#'unsafe-cdr characters) next ,(select 'next 'left) ,(select 'cursor 'right)))
  (define advance
    `(,#'base:let-values (((character) (app ,#'unsafe-car characters)))
      (,#'base:let-values (((width) ,width))
       (,#'base:let-values (((next) (app ,#'base:+ cursor width))) ,recur))))
  (define visit
    `(,#'base:#%plain-lambda (characters cursor left right)
       (,#'base:if (app ,#'base:null? characters)
        (,#'base:let-values () (app ,#'base:values left right)) (,#'base:let-values () ,advance))))
  (define chars `(app ,#'base:string->list (app ,#'base:bytes->string/utf-8 source)))
  (define read
    `(app (,#'base:letrec-values (((walk) ,visit)) walk) ,chars (literal 0) (literal #f) (literal #f)))
  (define keys '(external "engines/racket/tables.rkt" appendix-a-keys))
  (define listed `(app ,#'base:hash-has-key? ,keys (app ,#'base:list before after)))
  `(,#'base:#%plain-lambda (source offset)
    (,#'base:let-values (((before after) ,read)) ,(conjunction 'before (conjunction 'after listed)))))

;;; The edge set and the mono test use the same vector iterator with different accumulators.
(: cluster-fold (->* (Any Any Symbol Any) (Boolean #:when Any) Any))
(define (cluster-fold vector initial state body [early? #f] #:when [filter #f])
  (define step
    `(,#'base:let-values (((value) (,#'base:let-values () ,body))) (app ,#'base:values value)))
  (define selected (if filter `(,#'base:if ,filter ,step ,state) step))
  (define recur `(app visit updated (app ,#'unsafe-fx+ (literal 1) pos)))
  (define pending `(app ,#'base:not (app (,#'base:#%plain-lambda ignored updated) held)))
  (define continue
    (if early? (conjunction (conjunction loop-ready pending) `(app ,#'base:not (literal #f))) (loop-next #f)))
  (define update
    `(,#'base:let-values ()
      (,#'base:let-values (((updated) ,selected)) (,#'base:if ,continue ,recur updated))))
  (define iteration
    `(,#'base:let-values (((held) (app ,#'unsafe-vector-ref vec pos)))
      (,#'base:if ,loop-ready ,update ,state)))
  (define function
    `(,#'base:#%plain-lambda (,state pos)
       (,#'base:let-values () (,#'base:if (app ,#'unsafe-fx< pos len) ,iteration ,state))))
  (define input
    `(,#'base:let-values (((raw) ,vector)) ,(sequence-guard 'check-vector 'raw)
      (app ,#'base:values raw (app ,#'unsafe-vector-length raw))))
  `(,#'base:let-values (((initial) (,#'base:let-values (((seed) ,initial)) seed)))
    (,#'base:let-values (((vec len) ,input)) (app ,#'base:void)
     (app (,#'base:letrec-values (((visit) ,function)) visit) initial (literal 0)))))

(: measured-boundaries (-> Any))
(define (measured-boundaries)
  (define populated
    `(app ,#'base:hash-set (app ,#'base:hasheqv (literal 0) (literal #t)) (app ,#'unsafe-bytes-length source) (literal #t)))
  (define insert `(app ,#'base:hash-set entries ,(note-member 'held 0) (literal #t)))
  (define starts (cluster-fold 'clusters populated 'entries insert))
  (define omit
    `(,#'base:if (app (local splits-appendix-pair?) source offset)
      (app ,#'base:hash-remove kept offset) kept))
  (define step
    `(,#'base:let-values (((answer) (,#'base:let-values () ,omit))) (app ,#'base:values answer)))
  (define recur `(app walk filtered (app ,#'base:hash-iterate-next table index)))
  (define advance
    `(,#'base:let-values ()
      (,#'base:let-values (((filtered) ,step)) (,#'base:if ,(loop-next #f) ,recur filtered))))
  (define iteration
    `(,#'base:let-values (((offset) (app ,#'base:hash-iterate-key table index)))
      (,#'base:if ,loop-ready ,advance kept)))
  (define visit
    `(,#'base:#%plain-lambda (kept index) (,#'base:let-values () (,#'base:if index ,iteration kept))))
  (define filter
    `(,#'base:let-values (((all) (,#'base:let-values (((original) found)) original)))
      (,#'base:let-values (((table) found)) ,(sequence-guard 'check-in-hash-keys 'table)
       (app (,#'base:letrec-values (((walk) ,visit)) walk) all (app ,#'base:hash-iterate-first table)))))
  `(,#'base:#%plain-lambda (source clusters)
    (,#'base:letrec-values
     ((() (,#'base:begin (signature (:-internal found (Immutable-HashTable Integer Boolean))) (app ,#'base:values)))
      ((found) ,starts)) ,filter)))

(: association-edges (-> Symbol Any Any Any))
(define (association-edges edges first last)
  (define (has [pos : Any]) `(app ,#'base:hash-ref ,edges ,pos (literal #f)))
  (conjunction (has first) (has last)))

;;; Follow both cursor arguments through the tail of the fold and the final coverage test.
(: association-runs (-> Any))
(define (association-runs)
  (define limit (note-member 'one 2))
  (define extent `(app ,#'unsafe-bytes-length source))
  (define (interval [first : Symbol] [last : Symbol] [cursor : Symbol] [end : Any] [edges : Any])
    (define fits `(app ,#'base:<= ,last ,end))
    (conjunction `(app ,#'base:= ,first ,cursor)
      (conjunction `(app ,#'base:< ,first ,last) (if edges (conjunction fits edges) fits))))
  (define base (interval 'a 'b 'position limit #f))
  (define reading (interval 'c 'd 'offset extent (association-edges 'edges 'c 'd)))
  (define advance
    `(,#'base:let-values (((a) ,(note-member 'run 0)))
      (,#'base:let-values (((b) ,(note-member 'run 1)))
       (,#'base:let-values (((c) ,(note-member 'run 2)))
        (,#'base:let-values (((d) ,(note-member 'run 3)))
         ,(page-unless base "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order")
         ,(page-unless reading "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation")
         (app ,#'base:values b d))))))
  (define steps (fold-items 'runs 'run '(position offset) (list (note-member 'one 1) '(literal 0)) advance))
  (define finished (conjunction `(app ,#'base:= last ,limit) `(app ,#'base:= end ,extent)))
  (define checked
    `(,#'base:let-values (((edges) (app (local cluster-boundaries) source ,(note-member 'annotation 3))))
      (,#'base:let-values (((last end) ,steps))
       ,(page-unless finished "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely"))))
  (define missing
    (page-when `(app ,#'base:null? runs)
      '(app (local fail-input) (literal "input.ruby-without-runs: ruby must contain at least one base-to-annotation run"))))
  (define multi `(app ,#'base:not (app ,#'unsafe-fx= (app ,#'base:length runs) (literal 1))))
  (define group
    (page-when (conjunction `(app ,#'base:eq? kind (literal group)) multi)
      '(app (local fail-input) (literal "input.group-ruby-run-count: group ruby has exactly one run"))))
  `(,#'base:#%plain-lambda (one payload)
    (,#'base:let-values (((kind) ,(note-member 'payload 0)))
     (,#'base:let-values (((annotation) ,(note-member 'payload 1)))
      (,#'base:let-values (((source) ,(note-member 'annotation 0)))
       (,#'base:let-values (((runs) ,(note-member 'payload 2)))
        ,(side-effect missing (side-effect group checked))))))))

(: annotation-validation (-> Node Node Any))
(define (annotation-validation ruby? marked?)
  (define select
    `(,#'base:if (app ,ruby? payload) (,#'base:let-values () ,(note-member 'payload 1))
      (,#'base:if (app ,marked? payload) (,#'base:let-values () ,(note-member 'payload 0))
       (,#'base:let-values () (literal #f)))))
  (define read
    `(app (local validate-clusters) (literal "the annotation")
       ,(note-member 'annotation 0) ,(note-member 'annotation 2) ,(note-member 'annotation 3)))
  `(,#'base:#%plain-lambda (item)
    (,#'base:let-values (((payload) ,(note-member 'item 3)))
     (,#'base:let-values (((annotation) ,select))
      ,(page-when 'annotation read)
      ,(page-when `(app ,ruby? payload) '(app (local validate-ruby-runs) item payload))))))

(: paragraph-validation (-> Any))
(define (paragraph-validation)
  (define indent (note-member 'para 8))
  (define invalid (disjunction `(app ,#'base:< ,indent (literal 0)) `(app ,#'base:>= ,indent ,(note-member 'para 4))))
  (define failure
    '(app (local fail-input) (literal "input.invalid-indent: first_line_indent must be non-negative and smaller than line_extent")))
  `(,#'base:#%plain-lambda (para)
    ,(page-when invalid failure)
    (app (local validate-clusters) (literal "the paragraph")
      ,(note-member 'para 0) ,(note-member 'para 2) ,(note-member 'para 3))
    (app ,#'base:for-each (local validate-annotation) ,(note-member 'para 6))
    (app (local validate-construct-shapes) para)
    (app (local validate-nesting) para)
    (app (local validate-break-boundaries) para)
    (app (local validate-distinct-breaks) para)
    (app (local validate-furiwake-splits) para) para))

;;; A mono run must name one whole cluster after both endpoints have survived pair filtering.
(: association-bases (-> Node Any))
(define (association-bases ruby?)
  (define match-span
    (conjunction `(app ,#'base:= ,(note-member 'held 0) start) `(app ,#'base:= ,(note-member 'held 1) end)))
  (define whole (cluster-fold (note-member 'para 3) '(literal #f) 'found `(,#'base:let-values () ,match-span) #t))
  (define mono `(app ,#'base:eq? ,(note-member 'payload 0) (literal mono)))
  (define missing (conjunction mono `(app ,#'base:not ,whole)))
  (define fail
    '(app (local fail-input) (literal "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster")))
  (define body
    `(,#'base:let-values (((start) ,(note-member 'run 0)))
      (,#'base:let-values (((end) ,(note-member 'run 1)))
       ,(page-unless (association-edges 'edges 'start 'end)
                     "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries")
       ,(page-when missing fail))))
  `(,#'base:#%plain-lambda (para one edges)
    (,#'base:let-values (((payload) ,(note-member 'one 3)))
     ,(page-unless `(app ,ruby? payload) "internal.invalid-ruby-payload")
     ,(each-item (note-member 'payload 2) 'run body))))

(: construct-bases (-> Any))
(define (construct-bases)
  (define boundaries `(app (local cluster-boundaries) ,(note-member 'para 0) ,(note-member 'para 3)))
  (define first (note-member 'one 1))
  (define last (note-member 'one 2))
  (define nonempty (page-unless `(app ,#'base:< ,first ,last) "input.empty-construct: a construct range is empty"))
  (define aligned (page-unless (association-edges 'boundaries first last)
                               "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"))
  (define ruby
    `(,#'base:let-values (((kind) ,(note-member 'one 0)))
      (,#'base:if (app ,#'base:equal? kind (literal ruby))
       (,#'base:let-values () (app (local validate-ruby-bases) para one boundaries))
       (,#'base:let-values () (app ,#'base:void)))))
  `(,#'base:#%plain-lambda (para)
    (,#'base:let-values (((boundaries) ,boundaries))
     ,(each-item (note-member 'para 6) 'one nonempty #:after (list aligned ruby)))))

;;; Enumerate every ordered pair, including identical and disjoint spans.
(: nesting-validation (-> Any))
(define (nesting-validation)
  (define crossing
    `(app ,#'base:< ,(note-member 'one 1) ,(note-member 'other 1)
                    ,(note-member 'one 2) ,(note-member 'other 2)))
  (define guard
    (page-when crossing
      '(app (local fail-input) (literal "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross"))))
  `(,#'base:#%plain-lambda (para)
     (,#'base:let-values (((items) ,(note-member 'para 6)))
       ,(each-item 'items 'one (each-item 'items 'other guard #:when loop-ready) #:nested? #t))))

(: break-boundaries (-> Any))
(define (break-boundaries)
  (define boundaries `(app (local cluster-boundaries) ,(note-member 'para 0) ,(note-member 'para 3)))
  (define aligned
    (page-unless `(app ,#'base:hash-ref edges ,(note-member 'one 0) (literal #f))
                 "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"))
  `(,#'base:#%plain-lambda (para)
    (,#'base:let-values (((edges) ,boundaries)) ,(each-item (note-member 'para 5) 'one aligned))))

(: distinct-breaks (-> Any))
(define (distinct-breaks)
  (define offset (note-member 'one 0))
  (define duplicate
    (page-when `(app ,#'base:hash-ref seen ,offset (literal #f))
      '(app (local fail-input) (literal "input.duplicate-break: each byte offset may carry only one break kind"))))
  (define insert `(app ,#'base:hash-set seen ,offset (literal #t)))
  (define scan
    (fold-items (note-member 'para 5) 'one '(seen) (list `(app ,#'base:hasheqv)) insert
                #:unless `(app ,#'base:zero? ,offset) #:before (list duplicate)))
  `(,#'base:#%plain-lambda (para) ,scan (app ,#'base:void)))

;;; Both sums consume the original measurements, even when an interior edge is unavailable.
(: furiwake-validation (-> Node Any))
(define (furiwake-validation payload?)
  (define first (note-member 'one 1))
  (define last (note-member 'one 2))
  (define inside `(app ,#'base:< ,first ,(note-member 'each 0) ,last))
  (define contained
    (conjunction `(app ,#'base:>= ,(note-member 'held 0) ,first)
                 `(app ,#'base:<= ,(note-member 'held 1) ,last)))
  (define (add [state : Symbol] [term : Any])
    (define delta (gensym 'increment))
    `(,#'base:let-values (((,delta) (,#'base:let-values () ,term))) (app ,#'base:+ ,state ,delta)))
  (define splits
    (fold-items (note-member 'para 5) 'each '(stated) '((literal 0))
                (add 'stated `(,#'base:if ,inside (literal 1) (literal 0))) #:list? #t))
  (define clusters
    (cluster-fold (note-member 'para 3) '(literal 0) 'count (add 'count '(literal 1)) #:when contained))
  (define typed
    (page-unless `(app ,payload? payload) "internal.invalid-furiwake-payload"))
  (define enough
    (page-when `(app ,#'base:> columns clusters)
      '(app (local fail-input) (literal "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster"))))
  (define exact
    (page-unless `(app ,#'base:= splits (app ,#'base:sub1 columns))
                 "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"))
  (define verify
    `(,#'base:let-values (((payload) ,(note-member 'one 3)))
      (,#'base:let-values ((() (,#'base:begin ,typed (app ,#'base:values))))
       (,#'base:let-values (((columns) ,(note-member 'payload 0)))
        (,#'base:letrec-values
         ((() (,#'base:begin (signature (:-internal splits Natural)) (app ,#'base:values)))
          ((splits) ,splits)
          (() (,#'base:begin (signature (:-internal clusters Natural)) (app ,#'base:values)))
          ((clusters) ,clusters))
         ,enough ,exact (app ,#'base:void))))))
  `(,#'base:#%plain-lambda (para)
     ,(each-item (note-member 'para 6) 'one verify
                 #:when `(app ,#'base:eq? ,(note-member 'one 0) (literal furiwake)))))

(: construct-readers (-> Node Void))
(define (construct-readers model)
  (define (record [name : Symbol] [fields : (Listof Symbol)])
    (define-values (_type constructor _test) (request-record model name #f fields model-path))
    constructor)
  (define (verify [name : Symbol] [pattern : Any])
    (check model model-path (cdr (definition model name)) pattern))
  (define-values (_descriptor _missing missing?) (request-record model 'missing #f '() model-path))
  (verify 'splits-appendix-pair? (pair-neighbors))
  (verify 'cluster-boundaries (measured-boundaries))
  (define-values (_ruby _build ruby?) (request-record model 'ruby-payload #f '(kind annotation runs) model-path))
  (define-values (_mark _make marked?) (request-record model 'annotation-payload #f '(annotation subscript?) model-path))
  (verify 'validate-annotation (annotation-validation ruby? marked?))
  (verify 'validate-ruby-runs (association-runs))
  (verify 'validate-ruby-bases (association-bases ruby?))
  (verify 'validate-construct-shapes (construct-bases))
  (verify 'validate-nesting (nesting-validation))
  (verify 'validate-break-boundaries (break-boundaries))
  (verify 'validate-distinct-breaks (distinct-breaks))
  (define-values (_lines _new furiwake?) (request-record model 'furiwake-payload #f '(columns line-gap) model-path))
  (verify 'validate-furiwake-splits (furiwake-validation furiwake?))
  (verify 'validate-paragraph (paragraph-validation))
  (verify 'field-or-fail
          `(,#'base:#%plain-lambda (object name what)
            (,#'base:let-values (((found) (app (local field) object name)))
             ,(page-when `(app ,missing? found) '(app (local fail-input) (literal "~a does not state ~a") what name))
             found)))
  (verify 'want-scalar
          `(,#'base:#%plain-lambda (what value)
            (,#'base:let-values (((text) (app (local want-string) what value)))
             ,(page-unless `(app ,#'unsafe-fx= (app ,#'unsafe-string-length text) (literal 1)) "~a is not one character" 'what)
             (app ,#'base:string-ref text (literal 0)))))
  (verify 'want-count
          `(,#'base:#%plain-lambda (what value)
            (,#'base:let-values (((number) (app (local want-integer) what value)))
             ,(page-unless `(app ,#'base:<= (literal 1) number (literal 65535))
                           "~a is ~a, outside [1, 65535]" 'what 'number)
             ,(page-assertion #'base:exact-positive-integer? #f))))
  (verify 'construct-kinds
          '(datum (("ruby" . ruby) ("tate-chu-yoko" . tate-chu-yoko) ("warichu" . warichu)
                   ("formula" . formula) ("emphasis-dots" . emphasis-dots) ("furiwake" . furiwake)
                   ("jidori" . jidori) ("reference-mark" . reference-mark) ("script" . script))))
  (verify 'ruby-kinds '(datum (("mono" . mono) ("group" . group) ("jukugo" . jukugo))))
  (verify 'validate-shaped-value (annotation-input (record 'shaped-value '(source size frame clusters))))
  (verify 'parse-ruby-runs (ruby-input (record 'ruby-run-input '(base-start base-end annotation-start annotation-end))))
  (verify 'parse-construct (construct-input record)))

;;; A present array is decoded in order and an absent array contributes no values.
(: paragraph-array (-> Symbol String String Symbol Any Any))
(define (paragraph-array key label reason item body)
  (define guess (gensym 'field))
  (define sequence
    `(,#'base:if (app (local present?) ,guess) (app (local want-array) (literal ,label) ,guess) (datum ())))
  (block-field reason
    `(,#'base:let-values (((,guess) (app (local field) body (literal ,key))))
      ,(measured-list sequence item body))))

(: construct-array (-> Any))
(define (construct-array)
  (define first `(app ,#'unsafe-struct-ref item (literal 1)))
  (define last `(app ,#'unsafe-struct-ref item (literal 2)))
  (define edges (conjunction `(app (local utf8-boundary?) source ,first) `(app (local utf8-boundary?) source ,last)))
  (define valid (conjunction `(app ,#'base:< ,first ,last) edges))
  (define reject-empty (page-when (conjunction 'line `(app ,#'base:not ,valid))
                                  '(app (local fail-input) (literal "expected a nonempty UTF-8 range"))))
  (paragraph-array 'constructs "constructs" "invalid constructs" 'one
    `(,#'base:let-values (((item) (app (local parse-construct) one source document?))) ,reject-empty item)))

;;; A tab consumes one stop only when its entire measurement lies outside every stacked lane.
(: visible-tab (-> Any))
(define (visible-tab)
  (define kind (note-member 'each 0))
  (define parallel
    (conjunction `(app ,#'base:memq ,kind (datum (warichu furiwake))) '(literal #t)))
  (define upright
    (conjunction `(app ,#'base:eq? ,kind (literal tate-chu-yoko))
                 `(app ,#'base:eq? ,(note-member 'para 11) (literal vertical-rl))))
  (define inside
    (conjunction `(app ,#'base:>= start ,(note-member 'each 1))
                 `(app ,#'base:<= end ,(note-member 'each 2))))
  (define holds
    `(,#'base:let-values ()
       (,#'base:let-values (((stacked) ,(disjunction parallel upright))) ,(conjunction 'stacked inside))))
  (define stacked
    (fold-items (note-member 'para 6) 'each '(found) '((literal #f)) holds #:list? #t #:any? #t))
  `(,#'base:#%plain-lambda (para start end)
     ,(conjunction '(app (local tab-range?) para start end) `(app ,#'base:not ,stacked))))

(: sorted-stops (-> Any))
(define (sorted-stops)
  (define lists (path->string (collection-file-path "list.rkt" "racket" "private")))
  (define proc `(external ,lists ,(string->unreadable-symbol "sort7.1")))
  (define known `(app ,#'base:variable-reference-constant? (,#'base:#%variable-reference ,proc)))
  (define earlier
    `(,#'base:#%plain-lambda (left right) (app ,#'base:< ,(note-member 'left 0) ,(note-member 'right 0))))
  `(,#'base:#%plain-lambda (para)
     (,#'base:let-values (((stops) ,(note-member 'para 7)))
       (,#'base:let-values (((before) ,earlier))
         (,#'base:if ,known (app (external ,lists ,(string->unreadable-symbol "sort.1")) (literal #f) (literal #f) stops before)
                            (app ,proc stops before))))))

(: measured-entry (->* () (Any Boolean) Any))
(define (measured-entry [position 'index] [signed? #f])
  (define i (gensym 'i))
  (define vector (gensym 'vector))
  (define (select [size : Node] [read : Node])
    (define upper `(app ,#'unsafe-fx< ,i (app ,size ,vector)))
    (define safe (if signed? (conjunction `(app ,#'unsafe-fx>= ,i (literal 0)) upper) upper))
    `(,#'base:if ,safe (app ,read ,vector ,i) (app ,#'base:vector-ref ,vector ,i)))
  `(,#'base:let-values (((,i) ,position) ((,vector) clusters))
       (,#'base:if (app ,#'base:impersonator? ,vector)
         ,(select #'unsafe-vector-length #'unsafe-vector-ref)
         ,(select #'unsafe-vector*-length #'unsafe-vector*-ref))))

(: tab-count (-> Any))
(define (tab-count)
  (define failure
    `(app (external ,model-path fail-input)
       (literal "input.insufficient-tab-stops: each tab character needs a declared stop on its mandatory-delimited line")))
  (define enough
    `(,#'base:if (app ,#'base:<= signs stops) (app ,#'base:void) (,#'base:let-values () ,failure)))
  (define entry (measured-entry))
  (define cut (conjunction `(app ,#'base:memv ,(note-member 'cluster 0) mandatory) '(literal #t)))
  (define more
    `(app ,#'base:+ (,#'base:if cut (literal 0) signs)
                    (,#'base:if (app (local line-tab-cluster?) para cluster) (literal 1) (literal 0))))
  (define step
    `(,#'base:let-values (((cluster) ,entry))
       (,#'base:let-values (((cut) ,cut))
         ,(page-when 'cut enough)
         (app count (app ,#'unsafe-fx+ index (literal 1)) ,more))))
  (define loop
    `(,#'base:#%plain-lambda (index signs)
       (,#'base:if (app ,#'base:>= index (app ,#'unsafe-vector-length clusters))
         (,#'base:let-values () ,enough) (,#'base:let-values () ,step))))
  `(app (,#'base:letrec-values (((count) ,loop)) count) (literal 0) (literal 0)))

(: tab-validation (-> Any))
(define (tab-validation)
  (define (effect [value : Any] [tail : Any])
    `(,#'base:let-values ((() (,#'base:begin ,value (app ,#'base:values)))) ,tail))
  (define interior
    `(,#'base:if (app ,#'base:< ,(note-member 'stop 0) measure) (app ,#'base:void)
       (,#'base:let-values ()
         (app (external ,model-path fail-input) (literal "input.tab-stop-outside-line: tab stops must be inside the line extent")))))
  (define duplicate
    `(app (external ,model-path fail-input) (literal "input.duplicate-tab-stop: tab stop positions must be unique")))
  (define visit
    `(,#'base:let-values (((position) (app ,#'unsafe-struct-ref (app ,#'unsafe-car rest) (literal 0))))
       ,(page-when `(app ,#'base:equal? previous position) duplicate)
       (app validate (app ,#'unsafe-cdr rest) position)))
  (define walk
    `(,#'base:#%plain-lambda (rest previous)
       (,#'base:if (app ,#'base:null? rest) (app ,#'base:void) (,#'base:let-values () ,visit))))
  (define distinct `(app (,#'base:letrec-values (((validate) ,walk)) validate) ordered (literal #f)))
  (define keep `(app ,#'base:eq? ,(note-member 'point 1) (literal mandatory)))
  (define prepend `(app ,#'base:cons (,#'base:let-values () ,(note-member 'point 0)) cuts))
  (define cuts
    (fold-items (note-member 'para 5) 'point '(cuts) (list #'base:null) prepend #:when keep))
  (define typed `(() (,#'base:begin (signature (:-internal mandatory (Listof Natural))) (app ,#'base:values))))
  (define supply
    `(,#'base:let-values (((stops) (app ,#'base:length ,(note-member 'para 7))))
       (,#'base:letrec-values (,typed ((mandatory) (app ,#'base:reverse ,cuts))) ,(tab-count))))
  `(,#'base:#%plain-lambda (para)
     (,#'base:let-values (((clusters) ,(note-member 'para 3)))
       (,#'base:let-values (((measure) ,(note-member 'para 4)))
         (,#'base:let-values (((ordered) (app (local stops-in-order) para)))
           ,(effect (each-item 'ordered 'stop interior) (effect distinct supply)))))))

;;; Each enclosed ruby base and each full construct is visited in source order.
(: refusal-walk (-> Symbol Any Any Any))
(define (refusal-walk items source holds)
  (define more `(app walk (app ,#'unsafe-cdr ,items)))
  (define body
    (conjunction `(app ,#'base:not (app ,#'base:null? ,items)) (disjunction holds more)))
  `(app (,#'base:letrec-values (((walk) (,#'base:#%plain-lambda (,items) ,body))) walk) ,source))

(: ruby-refusal (-> Any))
(define (ruby-refusal)
  (define invalid
    `(app (external ,model-path fail-input) (literal "internal.construct-payload: ruby has a non-ruby payload")))
  (define valid
    `(,#'base:if (app (external ,model-path ruby-payload?) payload)
       (app ,#'base:void) (,#'base:let-values () ,invalid)))
  (define (edge [index : Natural])
    `(app ,#'unsafe-struct-ref (app ,#'unsafe-car runs) (literal ,index)))
  (define inside `(app (local strictly-inside?) ,(edge 0) ,(edge 1) offset))
  `(,#'base:#%plain-lambda (one offset)
     (,#'base:let-values (((payload) ,(note-member 'one 3)))
       ,valid ,(refusal-walk 'runs (note-member 'payload 2) inside))))

(: formula-neighbor (-> Any))
(define (formula-neighbor)
  (define (edge [index : Natural]) `(app ,#'base:= ,(note-member 'one index) offset))
  (define text `(app (external ,model-path cluster-text) para one))
  (define test `(app (external "engines/racket/classes.rkt" math-token-class) ,text))
  (define beside (conjunction (disjunction (edge 1) (edge 0)) (conjunction test '(literal #t))))
  (define tail `(app walk (app ,#'unsafe-fx+ index (literal 1))))
  (define step `(,#'base:let-values (((one) ,(measured-entry))) ,(disjunction beside tail)))
  (define body (conjunction `(app ,#'base:< index (app ,#'unsafe-vector-length clusters)) step))
  `(,#'base:#%plain-lambda (para offset)
     (,#'base:let-values (((clusters) ,(note-member 'para 3)))
       (app (,#'base:letrec-values (((walk) (,#'base:#%plain-lambda (index) ,body))) walk) (literal 0)))))

(: refusal-row (-> Any))
(define (refusal-row)
  (define (matches [kind : Symbol]) `(app ,#'base:equal? tag (literal ,kind)))
  (define (one-of [head : Symbol] [tail : Any])
    `(,#'base:if ,(matches head) (literal #t) ,tail))
  (define fixed (foldr one-of (ann (matches 'jidori) Any) '(tate-chu-yoko script reference-mark)))
  (define open (one-of 'emphasis-dots (one-of 'warichu (matches 'furiwake))))
  (define unknown
    `(app (external ,model-path fail-input) (literal "internal.construct-kind: unknown construct")))
  (define rest
    `(,#'base:if (,#'base:begin ,open (literal #t))
       (,#'base:let-values () (literal #f)) (,#'base:let-values () ,unknown)))
  (define formula (selection 'formula `(app ,#'base:not (app (local beside-math-token?) para offset)) rest))
  (define ruby (selection 'ruby '(app (local inside-a-run?) one offset) formula))
  `(,#'base:#%plain-lambda (para one offset)
     (,#'base:let-values (((tag) ,(note-member 'one 0)))
       (,#'base:if ,fixed (,#'base:let-values () (literal #t)) ,ruby))))

;;; The key reads every scalar in source order before consulting either index.
(: raw-scalar-key (-> Any))
(define (raw-scalar-key)
  (define character `(app ,#'base:string-ref text-vector pos))
  (define scalar `(,#'base:let-values () (app ,#'base:char->integer character)))
  (define push `(,#'base:let-values () (app ,#'base:cons ,scalar state)))
  (define again `(app walk next (app ,#'unsafe-fx+ (literal 1) pos)))
  (define step
    `(,#'base:let-values (((updated) ,push)) (app ,#'base:values updated)))
  (define advance
    `(,#'base:let-values ()
       (,#'base:let-values (((next) ,step))
         (,#'base:if ,(loop-next #f) ,again next))))
  (define body
    `(,#'base:let-values (((character) ,character)) (,#'base:if ,loop-ready ,advance state)))
  (define visit
    `(,#'base:#%plain-lambda (state pos)
       (,#'base:let-values () (,#'base:if (app ,#'unsafe-fx< pos length) ,body state))))
  (define loop `(app (,#'base:letrec-values (((walk) ,visit)) walk) initial (literal 0)))
  (define source
    `(,#'base:let-values (((string) text))
       ,(sequence-guard 'check-string 'string)
       (app ,#'base:values string (app ,#'unsafe-string-length string))))
  `(app ,#'base:reverse
     (,#'base:let-values (((initial) (,#'base:let-values (((empty) ,#'base:null)) empty)))
       (,#'base:let-values (((text-vector length) ,source)) (app ,#'base:void) ,loop))))

(: width-key (-> Any))
(define (width-key)
  (define signature `(() (,#'base:begin (signature (:-internal raw Key)) (app ,#'base:values))))
  (define folded `(app ,#'base:hash-ref (local folding-map) scalar (,#'base:#%plain-lambda () scalar)))
  `(,#'base:#%plain-lambda (text)
     (,#'base:letrec-values (,signature ((raw) ,(raw-scalar-key)))
       (,#'base:if (app ,#'base:hash-has-key? (local listings-by-key) raw)
         raw ,(measured-list 'raw 'scalar folded)))))

;;; Adding an ideograph listing cannot manufacture a math symbol or operator.
(: math-listings (-> Any))
(define (math-listings)
  (define stated
    `(app ,#'base:hash-ref (local listings-by-key) key (,#'base:#%plain-lambda () (literal ()))))
  (define single `(app ,#'unsafe-fx= (app ,#'base:length key) (literal 1)))
  (define ideograph `(app (local unified-ideograph?) (app ,#'base:car key)))
  (define absent `(app ,#'base:not (app ,#'base:assv (literal 19) stated)))
  (define extra `(app ,#'base:list (app ,#'base:cons (literal 19) (literal ""))))
  `(,#'base:#%plain-lambda (key)
     (,#'base:let-values (((stated) ,stated))
       (,#'base:if ,(conjunction single (conjunction ideograph absent))
         (,#'base:let-values () (app ,#'base:append stated ,extra))
         (,#'base:let-values () stated)))))

(: math-reader (-> Void))
(define (math-reader)
  (define path "engines/racket/classes.rkt")
  (define root (expanded path))
  (define (verify [name : Symbol] [pattern : Any])
    (check root path (cdr (definition root name)) pattern))
  (define tables "engines/racket/tables.rkt")
  (define row `(app ,#'base:cons ,(note-member 'row 0) ,(note-member 'row 2)))
  (define insert
    `(app ,#'base:hash-update! table ,(note-member 'row 1)
       (,#'base:#%plain-lambda (rows) (app ,#'base:cons ,row rows))
       (,#'base:#%plain-lambda () (literal ()))))
  (define source `(app ,#'base:reverse (external ,tables appendix-a)))
  (define update `(app ,#'base:hash-set! table ,(note-member 'one 0) ,(note-member 'one 1)))
  (define (index [body : Any]) `(,#'base:let-values (((table) (app ,#'base:make-hash))) ,body table))
  (verify 'listings-by-key (index (each-item source 'row insert)))
  (verify 'folding-map (index (each-item `(external ,tables folding) 'one update)))
  (verify 'folded-key (width-key))
  (verify 'listings-of (math-listings))
  (define code `(app ,#'unsafe-car one))
  (define chosen (conjunction `(app ,#'base:memv ,code (datum (17 18))) code))
  (define body `(,#'base:let-values () ,chosen))
  (define lookup
    (fold-items '(app (local listings-of) key) 'one '(result) '((literal #f)) body #:list? #t #:any? #t))
  (verify 'math-class-of `(,#'base:#%plain-lambda (key) ,lookup))
  (define single `(app ,#'unsafe-fx= (app ,#'unsafe-string-length text) (literal 1)))
  (define role '(app (local math-class-of) (app (local folded-key) text)))
  (verify 'math-token-class `(,#'base:#%plain-lambda (text) ,(conjunction single role))))

(: refusal-reader (-> Void))
(define (refusal-reader)
  (define path "engines/racket/refusal.rkt")
  (define root (expanded path))
  (define (verify [name : Symbol] [pattern : Any])
    (check root path (cdr (definition root name)) pattern))
  (define-values (_type make _test)
    (request-record root 'refusal #'base:struct:exn:fail '(code offset end) path))
  (verify 'break-inside-construct '(literal "input.break-inside-construct"))
  (verify 'strictly-inside? `(,#'base:#%plain-lambda (start end offset) (app ,#'base:< start offset end)))
  (verify 'inside-a-run? (ruby-refusal))
  (verify 'beside-math-token? (formula-neighbor))
  (verify 'row-refuses? (refusal-row))
  (define head `(app ,#'unsafe-car rest))
  (define (at [index : Natural]) `(app ,#'unsafe-struct-ref ,head (literal ,index)))
  (define inside `(app (local strictly-inside?) ,(at 1) ,(at 2) offset))
  (define holds (conjunction inside `(app (local row-refuses?) para ,head offset)))
  (verify 'refused-at?
    `(,#'base:#%plain-lambda (para offset) ,(refusal-walk 'rest (note-member 'para 6) holds)))
  (define point (note-member 'one 0))
  (define step `(,#'base:if least (app ,#'base:min least ,point) ,point))
  (define minimum
    (fold-items (note-member 'para 5) 'one '(least) '((literal #f)) step
                #:when `(app (local refused-at?) para ,point) #:list? #t))
  (verify 'least-refused-offset `(,#'base:#%plain-lambda (para) ,minimum))
  (define code '(local break-inside-construct))
  (define refusal `(app ,make ,code (app ,#'base:current-continuation-marks) ,code found found))
  (verify 'refuse-construct-breaks
    `(,#'base:#%plain-lambda (para)
       (,#'base:let-values (((found) (app (local least-refused-offset) para)))
         ,(page-when 'found `(app ,#'base:raise ,refusal)))))
  (define (too-many [field : Natural])
    `(app ,#'unsafe-fx> (app ,#'base:length ,(note-member 'para field)) (literal 4096)))
  (define reason
    `(,#'base:if ,(too-many 6) (,#'base:let-values () (literal "compose.construct-limit"))
       (,#'base:if ,(too-many 7) (,#'base:let-values () (literal "compose.tab-stop-limit"))
         (,#'base:let-values () (literal #f)))))
  (define limit
    `(app ,make reason (app ,#'base:current-continuation-marks) reason
       (literal 0) (app ,#'unsafe-bytes-length ,(note-member 'para 0))))
  (define exhausted
    `(,#'base:let-values (((reason) (literal "compose.transition-limit"))) (app ,#'base:raise ,limit)))
  (verify 'refuse-search-work
    `(,#'base:#%plain-lambda (para amount)
       ,(page-when `(app ,#'base:> amount (literal 8000000)) exhausted)))
  (verify 'refuse-composition-limits
    `(,#'base:#%plain-lambda (para)
       (,#'base:let-values (((reason) ,reason))
         ,(page-when 'reason `(app ,#'base:raise ,limit))))))

(: tab-reader (-> Void))
(define (tab-reader)
  (define path "engines/racket/tabs.rkt")
  (define root (expanded path))
  (define (verify [name : Symbol] [pattern : Any])
    (check root path (cdr (definition root name)) pattern))
  (verify 'tab-character '(literal #\tab))
  (define length-one `(app ,#'unsafe-fx= (app ,#'unsafe-string-length text) (literal 1)))
  (define sign `(app ,#'base:char=? (app ,#'base:string-ref text (literal 0)) (local tab-character)))
  (define slice `(app (external ,model-path source-slice) ,(note-member 'para 0) start end))
  (verify 'tab-range?
    `(,#'base:#%plain-lambda (para start end)
       (,#'base:let-values (((text) ,slice)) ,(conjunction length-one sign))))
  (verify 'line-tab-range? (visible-tab))
  (verify 'line-tab-cluster?
    `(,#'base:#%plain-lambda (para one) (app (local line-tab-range?) para ,(note-member 'one 0) ,(note-member 'one 1))))
  (verify 'stops-in-order (sorted-stops))
  (verify 'validate-tabs (tab-validation)))

;;; The early page check visits raw bytes only when the paragraph has no stops.
(: page-sign (-> Any))
(define (page-sign)
  (define test `(,#'base:let-values () (,#'base:let-values () (app ,#'unsafe-fx= byte (literal 9)))))
  (define update `(,#'base:let-values (((found) ,test)) (app ,#'base:values found)))
  (define pending `(app ,#'base:not (app (,#'base:#%plain-lambda ignored next) byte)))
  (define more (conjunction (conjunction loop-ready pending) `(app ,#'base:not (literal #f))))
  (define step
    `(,#'base:let-values (((byte) (app ,#'unsafe-bytes-ref data pos)))
       (,#'base:if ,loop-ready
         (,#'base:let-values ()
           (,#'base:let-values (((next) ,update))
             (,#'base:if ,more (app walk next (app ,#'unsafe-fx+ (literal 1) pos)) next)))
         previous)))
  (define loop
    `(,#'base:#%plain-lambda (previous pos)
       (,#'base:let-values () (,#'base:if (app ,#'unsafe-fx< pos limit) ,step previous))))
  (define input
    `(,#'base:let-values (((raw) ,(note-member 'para 0)))
       ,(sequence-guard 'check-bytes 'raw) (app ,#'base:values raw (app ,#'unsafe-bytes-length raw))))
  `(,#'base:let-values (((seed) (,#'base:let-values (((initial) (literal #f))) initial)))
     (,#'base:let-values (((data limit) ,input))
       (app ,#'base:void)
       (app (,#'base:letrec-values (((walk) ,loop)) walk) seed (literal 0)))))

(: paragraph-context (-> Any Any))
(define (paragraph-context body)
  (define (table [name : Symbol] [type : Symbol])
    `(() (,#'base:begin (signature (:-internal ,name ,type)) (app ,#'base:values))))
  `(,#'base:letrec-values
     (,(table 'trims 'TrimCollector) ((trims) (app ,#'base:make-hash))
      ,(table 'contradictions 'ContradictionCollector) ((contradictions) (app ,#'base:make-hash)))
     (,#'base:with-continuation-mark ,#'parameterization-key
       (app ,#'extend-parameterization (app ,#'base:continuation-mark-set-first (literal #f) ,#'parameterization-key)
         (local current-trims) trims (local current-contradictions) contradictions)
       (,#'base:let-values () ,body))))

(: paragraph-checks (-> Any Any))
(define (paragraph-checks continuation)
  (define (perform [call : Any] [tail : Any])
    `(,#'base:let-values ((() (,#'base:begin (app ,call para) (app ,#'base:values)))) ,tail))
  (define style `(app (external "engines/racket/style.rkt" resolve-style) ,(note-member 'para 12)))
  (define items '(app (local normalize-frames) para (app (local with-ruby) para style (app (local items-of) para style))))
  `(,#'base:let-values (((style) ,style))
     (,#'base:let-values (((items) ,items))
       ,(perform '(external "engines/racket/tabs.rkt" validate-tabs)
          (perform '(external "engines/racket/refusal.rkt" refuse-construct-breaks)
            (perform '(external "engines/racket/refusal.rkt" refuse-composition-limits) continuation))))))

(: default-alignment (-> Symbol Any))
(define (default-alignment name)
  `(,#'base:let-values (((explicit) ,(note-member name 9)))
     (,#'base:if explicit explicit (literal justify))))

(: paragraph-lines (-> Any))
(define (paragraph-lines)
  (define short (conjunction 'wanted `(app ,#'base:not (app (local widow-satisfied?) kept wanted held))))
  (define search
    `(,#'base:let-values (((kinds) (app (local break-kinds) para items)))
       (,#'base:let-values (((alignment) ,(default-alignment 'para)))
         (,#'base:let-values (((permitted) (app (local permitted-breaks) para style items kinds)))
           (,#'base:let-values (((wanted) ,(note-member 'para 10)))
             (,#'base:let-values (((held) (app (local clusters-held) para items)))
               (,#'base:let-values (((kept) (app (local arrange) para style items permitted kinds alignment wanted held)))
                 (app (local lay-out) para style items kept alignment ,short))))))))
  `(,#'base:let-values (((count) (app ,#'unsafe-vector-length items)))
     (,#'base:if (app ,#'unsafe-fx= count (literal 0))
       (,#'base:let-values () (app ,#'base:values (datum ()) (datum ())))
       (,#'base:let-values () ,search))))

;;; Preserve every field except default justification at an inline heading.
(: page-paragraph (-> Node Any))
(define (page-paragraph constructor)
  (define make
    (match (and (identifier? constructor) (identifier-binding constructor))
      [(list* _ (? symbol? key) _) `(external ,model-path ,key)]
      [_ (reject 'paragraph-constructor)]))
  (define fields
    (for/list : (Listof Any) ([index (in-range 13)])
      (if (= index 9) 'start (note-member 'original (assert index exact-nonnegative-integer?)))))
  (define copy
    `(,#'base:let-values (((original) body))
       (app ,#'base:void)
       (,#'base:if (,#'base:begin (app (external ,model-path paragraph?) original) (literal #t))
         (,#'base:let-values (((start) (literal start))) (app ,make ,@fields))
         (app ,#'base:raise-argument-error (literal struct-copy) (literal "paragraph?") original))))
  (define title `(app (external ,model-path inline-title?) ,(note-member 'block 2)))
  (define justify `(app ,#'base:eq? ,(default-alignment 'body) (literal justify)))
  `(,#'base:if ,(conjunction title justify) ,copy body))

(: ordered-attachments (-> Symbol Symbol Symbol Any Any))
(define (ordered-attachments source selected target tail)
  (define (fresh [role : Symbol]) (gensym role))
  (define one (fresh 'object))
  (define left (fresh 'left))
  (define right (fresh 'right))
  (define before (fresh 'before))
  (define data (fresh 'data))
  (define select
    `(,#'base:#%plain-lambda (,one) (app ,#'base:string=? ,(note-member 'block 0) ,(note-member one 1))))
  (define earlier
    `(,#'base:#%plain-lambda (,left ,right) (app ,#'base:< ,(note-member left 2) ,(note-member right 2))))
  (define lists (path->string (collection-file-path "list.rkt" "racket" "private")))
  (define proc `(external ,lists ,(string->unreadable-symbol "sort7.1")))
  (define known `(app ,#'base:variable-reference-constant? (,#'base:#%variable-reference ,proc)))
  (define sorted
    `(,#'base:let-values (((,data) ,selected))
       (,#'base:let-values (((,before) ,earlier))
         (,#'base:if ,known
           (app (external ,lists ,(string->unreadable-symbol "sort.1")) (literal #f) (literal #f) ,data ,before)
           (app ,proc ,data ,before)))))
  `(,#'base:let-values (((,selected) (app ,#'base:filter ,select ,source)))
     (,#'base:let-values (((,target) ,sorted)) ,tail)))

;;; Table 2 is indexed by the two reclassified occurrences, including formula endpoints.
(: break-permission (-> Void))
(define (break-permission)
  (define path "engines/racket/kinsoku.rkt")
  (define root (expanded path))
  (define (verify [name : Symbol] [pattern : Any])
    (check root path (cdr (definition root name)) pattern))
  (define tables "engines/racket/tables.rkt")
  (verify 'table2 `(app (external ,tables matrix-of) (literal 2)))
  (define (matches [label : Symbol] [value : Integer])
    `(app ,#'base:= ,label (literal ,value)))
  (define (left [value : Integer]) (matches 'before-class value))
  (define (right [value : Integer]) (matches 'after-class value))
  (define common
    (foldr disjunction (right 7) (list (left 1) (left 28) (right 2) (right 29) (right 6))))
  (verify 'common-prohibition? `(,#'base:#%plain-lambda (before-class after-class) ,common))
  (define (both [a : Integer] [b : Integer]) (conjunction (left a) (right b)))
  (define (branch [test : Any] [answer : Any] [tail : Any])
    `(,#'base:if ,test (,#'base:let-values () ,answer) ,tail))
  (define blank
    (branch `(app ,#'base:eq? cell (literal blank)) '(literal #t) `(,#'base:let-values () (literal #f))))
  (define grouped
    (branch (both 24 27)
      `(app (external ,style-path answer-is?) style (literal "kinsoku.grouped_numeral_before_western") (literal "breakable"))
      blank))
  (define number (branch (both 27 13) `(app ,#'base:not (app (local quantity-or-numeral?) para before)) grouped))
  (define pair
    (branch (both 8 8) `(app ,#'base:not (app (local indivisible-couple?) before-key after-key)) number))
  (define base (branch `(app ,#'base:not cell) '(literal #t) pair))
  (define (raw [item : Symbol]) (note-member item 7))
  (define allowed `(app ,#'base:not (app (local common-prohibition?) ,(raw 'before) ,(raw 'after))))
  (define result (conjunction allowed (disjunction 'base '(app (local relaxed?) para style before after))))
  (define (class [item : Symbol]) `(app (local reclassified) para style ,item ,(raw item)))
  (define cell `(app (external ,tables cell-at) (local table2) before-class after-class))
  (verify 'breakable?
    `(,#'base:#%plain-lambda (para style before after)
       (,#'base:let-values (((before-class) ,(class 'before)))
         (,#'base:let-values (((after-class) ,(class 'after)))
           (,#'base:let-values (((before-key) (app (local single-key) para before)))
             (,#'base:let-values (((after-key) (app (local single-key) para after)))
               (,#'base:let-values (((cell) ,cell))
                 (,#'base:let-values (((base) ,base)) ,result)))))))))

;;; The permission map includes only interior cuts and keeps the caller's break kind.
(: permitted-cuts (-> Any))
(define (permitted-cuts)
  (define after `(app ,#'base:vector-ref items index))
  (define before `(app ,#'base:vector-ref items (app ,#'base:sub1 index)))
  (define tab
    (conjunction `(app (local line-sign?) para ,after)
                 `(app ,#'base:not (app (local tab-cut-blocked?) para items index))))
  (define legal `(app (external "engines/racket/kinsoku.rkt" breakable?) para style ,before ,after))
  (define chosen (conjunction 'kind (disjunction `(app ,#'base:eq? kind (literal mandatory)) legal)))
  (define test
    `(,#'base:let-values (((kind) (app ,#'base:hash-ref kinds index (literal #f)))) ,(disjunction tab chosen)))
  (define value
    `(app ,#'base:values index (app ,#'base:hash-ref kinds index (,#'base:#%plain-lambda () (literal allowed)))))
  (define insert
    `(,#'base:let-values ()
       (,#'base:let-values (((key val) (,#'base:let-values () ,value))) (app ,#'base:hash-set result key val))))
  (define add `(,#'base:let-values (((added) ,insert)) (app ,#'base:values added)))
  (define advance `(app visit changed (app ,#'unsafe-fx+ pos increment)))
  (define step
    `(,#'base:let-values ()
       (,#'base:let-values (((changed) (,#'base:if ,test ,add result)))
         (,#'base:if ,(loop-next #f) ,advance changed))))
  (define body `(,#'base:let-values (((index) pos)) (,#'base:if ,loop-ready ,step result)))
  (define loop
    `(,#'base:#%plain-lambda (result pos)
       (,#'base:let-values () (,#'base:if (app ,#'base:< pos end) ,body result))))
  (define initial `(,#'base:let-values (((empty) (app ,#'base:make-immutable-hash ,#'base:null))) empty))
  `(,#'base:#%plain-lambda (para style items kinds)
     (,#'base:let-values (((count) (app ,#'unsafe-vector-length items)))
       (,#'base:let-values (((seed) ,initial))
         (,#'base:let-values (((start) (literal 1)))
           (,#'base:let-values (((end) count))
             (,#'base:let-values (((increment) (literal 1)))
               ,(sequence-guard 'check-range 'start 'end 'increment)
               (app (,#'base:letrec-values (((visit) ,loop)) visit) seed start))))))))

;;; A formula covers the display only when it reaches both ends of a nonempty cluster vector.
(: display-ranges (-> Void))
(define (display-ranges)
  (define path "engines/racket/structure.rkt")
  (define root (expanded path))
  (define keep `(app ,#'base:eq? ,(note-member 'one 0) (literal formula)))
  (define step `(app ,#'base:cons (,#'base:let-values () one) reversed))
  (define selected
    (fold-items (note-member 'para 6) 'one '(reversed) (list #'base:null) step #:when keep))
  (check root path (cdr (definition root 'formula-constructs))
    `(,#'base:#%plain-lambda (para) (app ,#'base:reverse ,selected)))
  (define count `(app ,#'unsafe-vector-length clusters))
  (define first (measured-entry '(literal 0)))
  (define last (measured-entry `(app ,#'unsafe-fx- ,count (literal 1)) #t))
  (define left `(app ,#'base:<= ,(note-member 'one 1) (app ,#'unsafe-struct-ref ,first (literal 0))))
  (define right `(app ,#'base:>= ,(note-member 'one 2) (app ,#'unsafe-struct-ref ,last (literal 1))))
  (check root path (cdr (definition root 'display-formula?))
    `(,#'base:#%plain-lambda (one para)
       (,#'base:let-values (((clusters) ,(note-member 'para 3)))
         ,(conjunction `(app ,#'base:positive? ,count) (conjunction left right))))))

;;; The two classes and the fallback must select the rates in the line cost decision.
(: display-rates (-> Void))
(define (display-rates)
  (define path "engines/racket/cost.rkt")
  (define root (expanded path))
  (define (verify [name : Symbol] [pattern : Any])
    (check root path (cdr (definition root name)) pattern))
  (verify 'formula-operator-charge '(literal 5184000000))
  (verify 'formula-other-charge '(literal 10368000000))
  (define (match-class [number : Natural]) `(app ,#'base:equal? key (literal ,number)))
  (verify 'formula-charge
    `(,#'base:#%plain-lambda (class)
       (,#'base:let-values (((key) class))
         (,#'base:if ,(match-class 17) (,#'base:let-values () (literal 0))
           (,#'base:if ,(match-class 18)
             (,#'base:let-values () (local formula-operator-charge))
             (,#'base:let-values () (local formula-other-charge))))))))

;;; The caller reads the first cluster whose start equals the byte offset.
(: following-cluster (-> Any))
(define (following-cluster)
  (define missing
    `(app (external ,model-path fail-input) (literal "internal.boundary: no cluster starts at ~a") offset))
  (define end `(app ,#'base:= index (app ,#'unsafe-vector-length clusters)))
  (define one `(app ,#'base:vector-ref clusters index))
  (define found `(app ,#'base:= (app ,#'unsafe-struct-ref ,one (literal 0)) offset))
  (define next `(app walk (app ,#'base:add1 index)))
  (define body
    `(,#'base:if ,end (,#'base:let-values () ,missing)
       (,#'base:if ,found (,#'base:let-values () ,one) (,#'base:let-values () ,next))))
  `(,#'base:#%plain-lambda (para offset)
     (,#'base:let-values (((clusters) ,(note-member 'para 3)))
       (app (,#'base:letrec-values (((walk) (,#'base:#%plain-lambda (index) ,body))) walk) (literal 0)))))

;;; Any qualifying range selects one charge, regardless of how many times the range occurs.
(: formula-break (-> Any))
(define (formula-break)
  (define path "engines/racket/structure.rkt")
  (define formulas `(app (external ,path formula-constructs) para))
  (define full `(app (external ,path display-formula?) each para))
  (define inside `(app ,#'base:< ,(note-member 'each 1) offset ,(note-member 'each 2)))
  (define holds `(,#'base:let-values () ,(conjunction full inside)))
  (define active (fold-items formulas 'each '(found) '((literal #f)) holds #:list? #t #:any? #t))
  (define text `(app (external ,model-path cluster-text) para (app (local cluster-at) para offset)))
  (define role `(app (external "engines/racket/classes.rkt" math-token-class) ,text))
  (define fee `(app (external "engines/racket/cost.rkt" formula-charge) ,role))
  `(,#'base:#%plain-lambda (para offset)
     (,#'base:if ,active (,#'base:let-values () ,fee) (,#'base:let-values () (literal 0)))))

;;; Read the fitted overrun and each raw inspection through the first strict excess.
(: inspection-loop (-> Any))
(define (inspection-loop)
  (define edge
    '(app (local line-cost) para style items start index (literal #f) alignment (literal 0) (literal #f) held))
  (define total
    `(app (external "engines/racket/arith.rkt" bounded+) prior (app ,#'unsafe-struct-ref ,edge (literal 0))))
  (define next
    `(,#'base:if (app ,#'base:zero? best) (literal 0) (app ,#'base:min best ,total)))
  (define threshold '(app (external "engines/racket/cost.rkt" line-overrun) low available))
  (define reached
    `(,#'base:let-values (((start) (app ,#'unsafe-car slot)))
       (,#'base:let-values (((low) (app ,#'base:- before (app ,#'unsafe-car (app ,#'unsafe-cdr slot)))))
         (,#'base:let-values (((prior) (app ,#'unsafe-cdr (app ,#'unsafe-cdr slot))))
           (,#'base:let-values (((next) ,next))
             (,#'base:if (app ,#'base:< next ,threshold)
               (app ,#'base:cons paid next)
               (app inspect remaining next paid)))))))
  (define step
    `(,#'base:let-values (((slot) (app ,#'unsafe-car slots)))
       (,#'base:let-values (((remaining) (app ,#'unsafe-cdr slots)))
         (,#'base:let-values (((paid) (app ,#'base:add1 seen)))
           (,#'base:if slot ,reached (app inspect remaining best paid))))))
  (define loop
    `(,#'base:#%plain-lambda (slots best seen)
       (,#'base:if (app ,#'base:null? slots) (app ,#'base:cons seen best) ,step)))
  `(,#'base:#%plain-lambda (para style items index before starts alignment held)
     (,#'base:let-values (((available) ,(note-member 'para 4)))
       (app (,#'base:letrec-values (((inspect) ,loop)) inspect)
         starts (external "engines/racket/arith.rkt" cost-ceiling) (literal 0)))))

;;; Track the minimum width before the final item, including mandatory and forbidden boundaries.
(: regular-work (-> Any))
(define (regular-work)
  (define final? `(app ,#'base:eq? kind (literal mandatory)))
  (define kind
    `(,#'base:if (app ,#'base:= end count) (literal mandatory) (app ,#'base:hash-ref permitted end (literal #f))))
  (define own
    `(,#'base:if (app (local sets-nothing-at-line-head?) items index)
       (literal 0)
       (app ,#'unsafe-struct-ref (app ,#'base:vector-ref items index) (literal 3))))
  (define inspect '(app (local inspect-regular) para style items index before slots alignment held))
  (define start `(app ,#'base:cons end (app ,#'base:cons through (app ,#'unsafe-cdr result))))
  (define retained `(,#'base:if ,final? (app ,#'base:list start) (app ,#'base:cons start slots)))
  (define reached
    `(,#'base:let-values (((result) ,inspect))
       (,#'base:let-values (((start) ,start))
         (,#'base:let-values (((retained) ,retained))
           (app visit end through retained (app ,#'base:+ used (app ,#'unsafe-car result)))))))
  (define blocked
    `(,#'base:if (app ,#'base:hash-has-key? kinds end)
       (app ,#'base:cons (literal #f) slots) slots))
  (define step
    `(,#'base:let-values (((end) (app ,#'base:add1 index)))
       (,#'base:let-values (((kind) ,kind))
         (,#'base:let-values (((own) ,own))
           (,#'base:let-values (((through) (app ,#'base:+ before own)))
             (,#'base:if kind ,reached (app visit end through ,blocked used)))))))
  (define done (disjunction `(app ,#'base:= index count) `(app ,#'base:> used (literal 8000000))))
  (define loop `(,#'base:#%plain-lambda (index before slots used) (,#'base:if ,done used ,step)))
  (define initial `(app ,#'base:list (app ,#'base:cons (literal 0) (app ,#'base:cons (literal 0) (literal 0)))))
  `(,#'base:#%plain-lambda (para style items permitted kinds alignment held)
     (,#'base:let-values (((count) (app ,#'unsafe-vector-length items)))
       (app (,#'base:letrec-values (((visit) ,loop)) visit) (literal 0) (literal 0) ,initial (literal 0)))))

;;; Count raw starts separately from reachable spans and from spans containing a tab.
(: paragraph-work (-> Any))
(define (paragraph-work)
  (define kind
    `(,#'base:if (app ,#'base:= end count) (literal mandatory)
       (app ,#'base:hash-ref permitted end (literal #f))))
  (define raw? (disjunction 'kind `(app ,#'base:hash-has-key? kinds end)))
  (define (extend [sum : Symbol] [starts : Symbol])
    `(app ,#'base:+ ,sum (app ,#'base:* width ,starts)))
  (define amount `(app ,#'base:+ used starts distance (app ,#'base:* active constructs) tabs tab-distance))
  (define fields : (Listof (Pairof Symbol Any))
    (list (cons 'end `(app ,#'base:add1 index))
          (cons 'kind kind)
          (cons 'starts `(,#'base:if ,raw? (app ,#'base:add1 raw) raw))
          (cons 'width '(app held index index))
          (cons 'distance (extend 'spans 'active))
          (cons 'tab? `(app (local line-sign?) para (app ,#'base:vector-ref items index)))
          (cons 'tabs `(,#'base:if tab? active tagged))
          (cons 'tab-distance `(,#'base:if tab? distance ,(extend 'marked 'tabs)))
          (cons 'total `(,#'base:if kind ,amount used))
          (cons 'seen? (disjunction 'special? 'tab?))))
  (define next `(,#'base:if kind (app ,#'base:add1 active) active))
  (define step
    `(,#'base:if (app ,#'base:eq? kind (literal mandatory))
       (app visit end (literal 0) (literal 1) (literal 0) (literal 0) (literal 0) total seen?)
       (app visit end starts ,next distance tabs tab-distance total seen?)))
  (define body
    (for/fold ([tail : Any step]) ([field (in-list (reverse fields))])
      `(,#'base:let-values (((,(car field)) ,(cdr field))) ,tail)))
  (define loop
    `(,#'base:#%plain-lambda (index raw active spans tagged marked used special?)
       (,#'base:if (app ,#'base:= index count) (,#'base:if special? used
         (app (local regular-search-work) para style items permitted kinds alignment held)) ,body)))
  `(,#'base:#%plain-lambda (para style items permitted kinds alignment held)
     (,#'base:let-values (((count) (app ,#'unsafe-vector-length items)))
       (,#'base:let-values (((constructs) (app ,#'base:length ,(note-member 'para 6))))
         (app (,#'base:letrec-values (((visit) ,loop)) visit)
            (literal 0) (literal 0) (literal 1) (literal 0) (literal 0) (literal 0) (literal 0)
            (app ,#'base:positive? constructs))))))

;;; The retry reads the same paragraph and adds the full cost of another search.
(: search-attempts (-> Any))
(define (search-attempts)
  (define amount '(app (local paragraph-search-work) para style items permitted kinds alignment held))
  (define run
    `(,#'base:#%plain-lambda (minimum amount)
        (app (external "engines/racket/refusal.rkt" refuse-search-work) para amount)
        (app (local choose-breaks) para style items permitted kinds alignment minimum held)))
  (define (enough [rows : Symbol]) `(app (local widow-satisfied?) ,rows wanted held))
  (define same `(app ,#'unsafe-fx= (app ,#'base:length found) (app ,#'base:length natural)))
  (define retry
    `(,#'base:let-values (((found) (app attempt wanted (app ,#'base:+ work work))))
       ,(conjunction (enough 'found) (conjunction same 'found))))
  (define buy (conjunction 'wanted (conjunction `(app ,#'base:not ,(enough 'natural)) retry)))
  `(,#'base:#%plain-lambda (para style items permitted kinds alignment wanted held)
     (,#'base:let-values (((work) ,amount))
       (,#'base:let-values (((attempt) ,run))
         (,#'base:let-values (((natural) (app attempt (literal #f) work)))
           (,#'base:let-values (((bought) ,buy)) ,(disjunction 'bought 'natural)))))))

(: last-line-check (-> Any))
(define (last-line-check)
  (define count `(app held (app ,#'unsafe-car final) (app ,#'unsafe-cdr final)))
  (define test
    `(,#'base:let-values (((final) (app ,#'last breaks)))
       (app ,#'base:>= ,count wanted)))
  `(,#'base:#%plain-lambda (breaks wanted held) ,(conjunction `(app ,#'base:pair? breaks) test)))

(: paragraph-callers (-> Node Void))
(define (paragraph-callers make-paragraph)
  (define path "engines/racket/compose.rkt")
  (define root (expanded path))
  (define (verify [name : Symbol] [pattern : Any])
    (check root path (cdr (definition root name)) pattern))
  (define present
    `(,#'base:let-values (((stops) (app ,#'base:pair? ,(note-member 'para 7))))
       (,#'base:if stops stops ,(page-sign))))
  (verify 'check-page-tabs
    `(,#'base:#%plain-lambda (para)
       ,(page-when present '(app (external "engines/racket/tabs.rkt" validate-tabs) para))))
  (verify 'compose
    `(,#'base:#%plain-lambda (para) ,(paragraph-context '(app (local compose-paragraph) para))))
  (verify 'line-sign?
    `(,#'base:#%plain-lambda (para one) (app (external "engines/racket/tabs.rkt" line-tab-sign?) para one)))
  (break-permission)
  (verify 'tab-cut-blocked?
    `(,#'base:#%plain-lambda (para items index)
       (app (external "engines/racket/refusal.rkt" refused-at?) para
         (app ,#'unsafe-struct-ref (app ,#'base:vector-ref items index) (literal 1)))))
  (verify 'permitted-breaks (permitted-cuts))
  (verify 'sets-nothing-at-line-head?
    `(,#'base:#%plain-lambda (items first)
       ,(disjunction `(app (local word-space?) (app ,#'base:vector-ref items first))
                     '(app (local carried-one-em?) items first))))
  (display-ranges)
  (display-rates)
  (verify 'cluster-at (following-cluster))
  (verify 'formula-break-charge (formula-break))
  (verify 'inspect-regular (inspection-loop))
  (verify 'regular-search-work (regular-work))
  (verify 'paragraph-search-work (paragraph-work))
  (verify 'arrange (search-attempts))
  (verify 'widow-satisfied? (last-line-check))
  (verify 'compose-paragraph
    `(,#'base:#%plain-lambda (para) ,(paragraph-checks (paragraph-lines))))
  (define-values (_type build _test)
    (request-record root 'page-source #f
      '(para style items pictures tables heading note kinds permitted held trims contradictions) path))
  (define result
    `(app ,build para style items ordered records ,(note-member 'block 2) ,(note-member 'block 3)
       kinds (app (local permitted-breaks) para style items kinds)
       (app (local clusters-held) para items) trims contradictions))
  (define tables (ordered-attachments 'tables 'tabular 'records result))
  (define kinds `(,#'base:let-values (((kinds) (app (local break-kinds) para items))) ,tables))
  (define pictures (ordered-attachments 'pictures 'own 'ordered kinds))
  (verify 'prepare-page-source
    `(,#'base:#%plain-lambda (block pictures tables)
       (,#'base:let-values (((body) ,(note-member 'block 1)))
         (,#'base:let-values (((para) ,(page-paragraph make-paragraph)))
           ,(paragraph-context (paragraph-checks pictures)))))))

;;; Recover both field decoders before checking the array walks.
(: break-and-stop-readers (-> Node Void))
(define (break-and-stop-readers model)
  (define (verify [name : Symbol] [pattern : Any])
    (check model model-path (cdr (definition model name)) pattern))
  (define-values (_break point _break?) (request-record model 'brk #f '(offset kind) model-path))
  (define-values (_tab stop _tab?) (request-record model 'tab-stop #f '(position alignment character) model-path))
  (define-values (_type _missing missing?) (request-record model 'missing #f '() model-path))
  (verify 'break-kinds '(datum (("allowed" . allowed) ("mandatory" . mandatory) ("discretionary" . discretionary))))
  (verify 'tab-alignments '(datum (("start" . start) ("center" . center) ("end" . end) ("character" . character))))
  (verify 'alignments '(datum (("start" . start) ("center" . center) ("end" . end) ("justify" . justify))))
  (define offset `(app (local want-offset) (literal "a break offset") ,(construct-field 'offset "a break")))
  (define kind `(app (local want-enum) (literal "a break kind") ,(construct-field 'kind "a break") (local break-kinds)))
  (define beyond
    (page-when `(app ,#'base:> offset limit)
               '(app (local fail-input) (literal "a break is stated at ~a, past the ~a byte(s) of source") offset limit)))
  (define read-break
    `(,#'base:let-values (((offset) ,offset)) ,beyond (app ,point offset ,kind)))
  (verify 'parse-break
    `(,#'base:#%plain-lambda (value limit)
      (,#'base:let-values (((object) (app (local want-object) (literal "a break") value)))
       ,(side-effect '(app (local closed!) (literal "a break") object (datum (offset kind))) read-break))))
  (define position `(app (local want-positive) (literal "a tab stop position") ,(construct-field 'position "a tab stop")))
  (define alignment `(app (local want-enum) (literal "a tab stop alignment")
                         ,(construct-field 'alignment "a tab stop") (local tab-alignments)))
  (define absent `(app ,missing? character))
  (define required (page-when absent '(app (local fail-input) (literal "a tab stop aligns on a character and states none"))))
  (define forbidden (page-unless absent "a tab stop states a character and does not align on one"))
  (define read-tab
    `(,#'base:let-values (((position) ,position))
      (,#'base:let-values (((alignment) ,alignment))
       (,#'base:let-values (((character) (app (local field) object (literal character))))
        (,#'base:if (app ,#'base:eq? alignment (literal character))
         (,#'base:let-values () ,required
          (app ,stop position alignment (app (local want-scalar) (literal "a tab stop character") character)))
         (,#'base:let-values () ,forbidden (app ,stop position alignment (literal #f))))))))
  (define closed '(app (local closed!) (literal "a tab stop") object (datum (position alignment character))))
  (verify 'parse-stop
    `(,#'base:#%plain-lambda (value)
      (,#'base:let-values (((object) (app (local want-object) (literal "a tab stop") value)))
       ,(side-effect closed read-tab)))))

;;; A legal protocol break is strictly internal and begins at a UTF-8 scalar boundary.
(: break-array (-> Any))
(define (break-array)
  (define inside (conjunction `(app ,#'base:< (literal 0) offset limit) '(app (local utf8-boundary?) source offset)))
  (define reject-end (page-when (conjunction 'line `(app ,#'base:not ,inside))
                                '(app (local fail-input) (literal "expected a break inside the source"))))
  (paragraph-array 'breaks "breaks" "invalid breaks" 'break-value
    `(,#'base:let-values (((point) (app (local parse-break) break-value limit)))
      (,#'base:let-values (((offset) (app ,#'unsafe-struct-ref point (literal 0)))) ,reject-end point))))

(: indent-option (-> Any))
(define (indent-option)
  (define valid `(app ,#'base:<= (literal 0) indent-value (app ,#'base:sub1 measure)))
  (define guard (page-when (conjunction 'line `(app ,#'base:not ,valid))
                           '(app (local fail-input) (literal "indent outside the measure"))))
  (define read
    `(,#'base:if (app (local present?) stated-indent)
       (app (local want-i32) (literal "first_line_indent") stated-indent) (literal 0)))
  (block-field "invalid first_line_indent"
    `(,#'base:let-values (((stated-indent) (app (local field) body (literal first_line_indent))))
      (,#'base:let-values (((indent-value) ,read)) ,guard indent-value))))

(define style-path "engines/racket/style.rkt")

(: style-failure (-> String Any * Any))
(define (style-failure message . arguments)
  `(app (external ,model-path fail-input) (literal ,message) ,@arguments))

(: style-test (-> Any String Any * Any))
(define (style-test condition message . arguments)
  `(,#'base:if ,condition (app ,#'base:void)
     (,#'base:let-values () ,(apply style-failure message arguments))))

;;; Read each exclusion from its question and compare both answers in the completed map.
(: style-exclusions (-> Any))
(define (style-exclusions)
  (define question `(app ,#'unsafe-struct-ref question-row (literal 0)))
  (define second `(app ,#'base:string=? (app ,#'base:hash-ref answers other-question) forbidden))
  (define both (conjunction `(app ,#'base:string=? chosen when-answer) second))
  (define conflict
    (style-failure "`~a: ~a` excludes `~a: ~a`, and this style holds both"
                   question 'when-answer 'other-question 'forbidden))
  (define check-edge
    `(,#'base:let-values (((when-answer) (app ,#'unsafe-struct-ref rule (literal 0))))
      (,#'base:let-values (((other-question) (app ,#'unsafe-struct-ref rule (literal 1))))
       (,#'base:let-values (((forbidden) (app ,#'unsafe-struct-ref rule (literal 2))))
         ,(page-when both conflict)))))
  (define edges `(app ,#'unsafe-struct-ref question-row (literal 3)))
  (define check-row
    `(,#'base:let-values (((chosen) (app ,#'base:hash-ref answers ,question)))
       ,(each-item edges 'rule check-edge)))
  `(,#'base:#%plain-lambda (answers)
     ,(each-item '(local style-questions) 'question-row check-row)))

;;; Look up each profile value before folding the supplied overrides into the immutable map.
(: style-defaults (-> Any))
(define (style-defaults)
  (define question `(app ,#'unsafe-struct-ref row (literal 0)))
  (define missing (style-test 'found "Style question `~a` has no answer for `~a`" question 'profile))
  (define read
    `(,#'base:let-values (((found) (app ,#'base:assoc profile (app ,#'unsafe-struct-ref row (literal 2)))))
       ,missing (app ,#'base:values ,question (app ,#'unsafe-cdr found))))
  (define insert
    `(,#'base:let-values (((key initial) (,#'base:let-values () ,read)))
       (app ,#'base:hash-set table key initial)))
  (fold-items '(local style-questions) 'row '(table)
              (list `(app ,#'base:make-immutable-hash ,#'base:null)) insert #:list? #t))

(: style-answers (-> Any))
(define (style-answers)
  (define key `(app ,#'unsafe-car pair))
  (define text (style-test `(app ,#'base:string? value)
                           "the style answers `~a` with something that is not a string" key))
  (define allowed `(app ,#'base:member value (app ,#'unsafe-struct-ref question (literal 1))))
  (define permitted (style-test allowed "the style answers `~a` with `~a`, which the specification does not permit"
                                key 'value))
  (define update
    `(,#'base:let-values (((question) (app (local question-named) ,key)))
       (,#'base:let-values (((value) (app ,#'unsafe-cdr pair)))
         ,text ,permitted (app ,#'base:hash-set prior ,key value))))
  (fold-items 'settings 'pair '(prior) '(defaults) update #:list? #t))

;;; Profile selection is separate from the hash traversal that supplies each override.
(: style-settings (-> Any))
(define (style-settings)
  (define include
    `(app ,#'base:cons (,#'base:let-values () (app ,#'base:cons (app ,#'base:symbol->string label) option)) acc))
  (define insert
    `(,#'base:if (app ,#'base:eq? label (literal profile))
      (,#'base:if (,#'base:begin (literal #f) (literal #f)) acc acc)
      (,#'base:let-values (((collected) (,#'base:let-values () ,include))) (app ,#'base:values collected))))
  (define advance
    `(,#'base:let-values (((updated) ,insert))
      (,#'base:if ,(loop-next #f) (app loop updated (app ,#'base:hash-iterate-next fields pos)) updated)))
  (define iteration
    `(,#'base:let-values (((label option) (app ,#'base:hash-iterate-key+value fields pos)))
      (,#'base:if ,loop-ready (,#'base:let-values () ,advance) acc)))
  (define visit
    `(,#'base:#%plain-lambda (acc pos)
      (,#'base:let-values () (,#'base:if pos ,iteration acc))))
  (define run
    `(app (,#'base:letrec-values (((loop) ,visit)) loop) empty (app ,#'base:hash-iterate-first fields)))
  `(app ,#'base:reverse
    (,#'base:let-values (((empty) (,#'base:let-values (((seed) ,#'base:null)) seed)))
      (,#'base:let-values (((fields) stated)) ,(sequence-guard 'check-in-hash 'fields) ,run))))

(: style-profile (-> Any))
(define (style-profile)
  (define (known [name : Symbol])
    (style-test `(app ,#'base:assoc ,name (local profile-columns)) "`~a` is not one of the Style profiles" name))
  (define check-text (style-test `(app ,#'base:string? profile-name) "the style names a profile that is not a string"))
  (define read
    `(,#'base:if (app ,#'base:hash-has-key? stated (literal profile))
      (,#'base:let-values (((profile-name) (app ,#'base:hash-ref stated (literal profile)))) ,check-text profile-name)
      (local default-profile)))
  (define object
    `(,#'base:letrec-values
       ((() (,#'base:begin (signature (:-internal named String)) (app ,#'base:values)))
        ((named) ,read))
       ,(known 'named) (app ,#'base:values named ,(style-settings))))
  (define malformed (style-failure "style is neither a profile name nor an object"))
  `(,#'base:if (app ,#'base:eq? stated (literal jlreq-default))
    (,#'base:let-values () (app ,#'base:values (local default-profile) (datum ())))
    (,#'base:if (app ,#'base:string? stated)
      (,#'base:let-values () ,(known 'stated) (app ,#'base:values stated (datum ())))
      (,#'base:if (,#'base:begin (app (external ,json-path json-object?) stated) (literal #t))
        (,#'base:let-values () ,object)
        (,#'base:let-values () ,malformed)))))

(: resolved-style (-> Any))
(define (resolved-style)
  (define (declare [name : Symbol])
    `(() (,#'base:begin (signature (:-internal ,name Style)) (app ,#'base:values))))
  `(,#'base:#%plain-lambda (stated)
    (,#'base:letrec-values
     (((profile settings) ,(style-profile))
      ,(declare 'defaults) ((defaults) ,(style-defaults))
      ,(declare 'answers) ((answers) ,(style-answers)))
     (app (local check-exclusions) answers) answers)))

(define strings-path (path->string (collection-file-path "string.rkt" "racket")))
(define keywords-path (path->string (collection-file-path "kw.rkt" "racket" "private")))
(define tsv-path "engines/racket/tsv.rkt")

;;; Private keyword entry points use unreadable symbols in the expanded module.
(: string-entry (-> String Any))
(define (string-entry name)
  `(external ,strings-path ,(string->unreadable-symbol name)))

;;; Verify the direct and keyword-dispatch calls generated for the same string splitter.
(: style-split (-> Any Any Boolean Any))
(define (style-split input delimiter trim?)
  (define split (string-entry "string-split25.1"))
  (define known `(app ,#'base:variable-reference-constant? (,#'base:#%variable-reference ,split)))
  (define keys '(datum (#:trim?)))
  (define lookup
    `(app ,#'base:checked-procedure-check-and-extract (external ,keywords-path struct:keyword-procedure)
          splitter (external ,keywords-path keyword-procedure-extract) ,keys (literal 4)))
  (define fallback `(app ,lookup ,keys (app ,#'base:list trim?) source separator))
  (define direct `(app ,(string-entry "string-split.1") (literal #f) trim? source separator))
  `(,#'base:let-values (((splitter) ,split))
     (,#'base:let-values (((source) ,input))
      (,#'base:let-values (((separator) ,delimiter))
       (,#'base:let-values (((trim?) (literal ,trim?)))
         (,#'base:if ,known ,direct ,fallback))))))

(: style-trim (-> Any Any))
(define (style-trim input)
  (define subject (gensym 'subject))
  (define trim (string-entry "string-trim18.1"))
  (define known `(app ,#'base:variable-reference-constant? (,#'base:#%variable-reference ,trim)))
  (define direct
    `(app ,(string-entry "string-trim.1") (literal #t) (literal #f) (literal #t) ,subject ,#'unsafe-undefined))
  `(,#'base:let-values (((,subject) ,input))
     (,#'base:if ,known ,direct (app ,trim ,subject))))

;;; Require exactly four parts and retain both operands and the question between them.
(: style-rule (-> Node Any))
(define (style-rule exclusion)
  (define invalid (style-failure "the Style questions state the exclusion `~a`" 'rule))
  (define failure
    `(,#'base:#%plain-lambda ()
      (app ,#'match:error input (app ,#'syntax-srclocs match-location) (literal match))))
  (define wrong `(,#'base:let-values () (app reject-rule)))
  (define reject-rule
    `(,#'base:#%plain-lambda ()
       (,#'base:let-values () (,#'base:let-values () (,#'base:let-values () ,invalid)))))
  (define edge
    `(,#'base:let-values (((forbidden) right))
      (,#'base:let-values (((other) key))
       (,#'base:let-values (((when-answer) left))
        (,#'base:let-values () (app ,exclusion when-answer other forbidden))))))
  (define done
    `(,#'base:if (app ,#'base:null? tail)
       (,#'base:let-values () (,#'base:let-values () (,#'base:let-values () ,edge))) ,wrong))
  (define (take-part [list : Symbol] [item : (Option Symbol)] [rest : Symbol] [next : Any])
    (define skip `(,#'base:let-values (((,rest) (app ,#'unsafe-cdr ,list))) ,next))
    (define read (if item `(,#'base:let-values (((,item) (app ,#'unsafe-car ,list))) ,skip) skip))
    `(,#'base:if (app ,#'base:pair? ,list) (,#'base:let-values () ,read) ,wrong))
  (define fourth (take-part 'rule-number #f 'tail done))
  (define third (take-part 'choices 'right 'rule-number fourth))
  (define second (take-part 'question 'key 'choices third))
  (define first (take-part 'input 'left 'question second))
  `(,#'base:let-values (((input) ,(style-split 'rule '(literal "|") #f)))
     (,#'base:let-values (((unmatched) ,failure))
      (,#'base:let-values (((next) (,#'base:#%plain-lambda ()
                                    (,#'base:let-values (((reject-rule) ,reject-rule)) ,first))))
       (,#'base:begin input (,#'base:let-values () (app next)))))))

;;; Follow the table columns through the nested comprehensions and the immutable name index.
(: style-rows (-> Node Node Any))
(define (style-rows question exclusion)
  (define (column [key : String]) `(app (external ,tsv-path tsv-column) file (literal ,key)))
  (define (field [key : Symbol]) `(app (external ,tsv-path tsv-field) row ,key))
  (define (words [key : Symbol] [sep : String]) `(app (local words) ,(field key) (literal ,sep)))
  (define answer `(app (external ,tsv-path tsv-field-of) file row (app ,#'unsafe-cdr profile)))
  (define pair `(app ,#'base:cons (app ,#'unsafe-car profile) ,(style-trim answer)))
  (define choices (measured-list '(local profile-columns) 'profile pair))
  (define rules (measured-list (words 'excludes-column ";") 'rule (style-rule exclusion)))
  (define item `(app ,question ,(style-trim (field 'name-column)) ,(words 'permits-column " ") ,choices ,rules))
  `(,#'base:let-values (((file) (external "engines/racket/tables.rkt" questions)))
     (,#'base:let-values (((name-column) ,(column "question")))
      (,#'base:let-values (((permits-column) ,(column "permits")))
       (,#'base:let-values (((excludes-column) ,(column "excludes")))
         ,(measured-list (note-member 'file 1) 'row item))))))

(: style-index (-> Any))
(define (style-index)
  (define entry `(app ,#'base:values ,(note-member 'row 0) row))
  (define insert
    `(,#'base:let-values (((key value) (,#'base:let-values () ,entry)))
       (app ,#'base:hash-set table key value)))
  (fold-items '(local style-questions) 'row '(table)
              (list `(app ,#'base:make-immutable-hash ,#'base:null)) insert #:list? #t))

(: style-reader (-> Void))
(define (style-reader)
  (define style (expanded style-path))
  (define (verify [name : Symbol] [body : Any])
    (check style style-path (cdr (definition style name)) body))
  (verify 'profile-columns
          '(datum (("jlreq-2020" . "jlreq") ("jis-reading-2020" . "jis_reading")
                   ("book-2020" . "book") ("magazine-2020" . "magazine") ("newspaper-2020" . "newspaper"))))
  (verify 'default-profile '(literal "jlreq-2020"))
  (define fetch `(app ,#'base:hash-ref (local question-index) name (literal #f)))
  (define missing (style-failure "`~a` is not one of the Style questions" 'name))
  (verify 'question-named `(,#'base:#%plain-lambda (name) ,(disjunction fetch missing)))
  (define-values (_question question _question?)
    (request-record style 'question #f '(name permits profiles excludes) style-path))
  (define-values (_exclusion exclusion _exclusion?)
    (request-record style 'exclusion #f '(when-answer other forbidden) style-path))
  (define keep `(,#'base:#%plain-lambda (piece) (app ,#'base:not (app ,#'base:string=? piece (literal "")))))
  (verify 'words `(,#'base:#%plain-lambda (text delimiter)
                    (app ,#'base:filter ,keep ,(style-split 'text 'delimiter #t))))
  (verify 'style-questions (style-rows question exclusion))
  (verify 'question-index (style-index))
  (verify 'answer `(,#'base:#%plain-lambda (style name)
                     (app ,#'base:hash-ref style name (,#'base:#%plain-lambda () ,missing))))
  (verify 'answer-is? `(,#'base:#%plain-lambda (style name value)
                         (app ,#'base:string=? (app (local answer) style name) value)))
  (verify 'check-exclusions (style-exclusions))
  (verify 'resolve-style (resolved-style)))

(: style-option (-> Any))
(define (style-option)
  (define shape (disjunction `(app ,#'base:string? stated-style) `(app (external ,json-path json-object?) stated-style)))
  (block-field "invalid style"
    `(,#'base:let-values (((stated-style) (app (local field) body (literal style))))
      (,#'base:if (app ,#'base:not (app (local present?) stated-style))
        (,#'base:let-values () (literal jlreq-default))
        (,#'base:if ,shape
          (,#'base:let-values () (app check-style stated-style) stated-style)
          (,#'base:let-values () (app (local fail-input) (literal "style is neither a profile name nor an object"))))))))

;;; A typed declaration has no other effects between the left-to-right reads.
(: paragraph-options (-> Node Any))
(define (paragraph-options constructor)
  (define (declaration [name : Symbol] [type : Any])
    `(() (,#'base:begin (signature (:-internal ,name ,type)) (app ,#'base:values))))
  (define stops (paragraph-array 'tab_stops "tab_stops" "invalid tab_stops" 'stop-value '(app (local parse-stop) stop-value)))
  (define (selected [name : Symbol] [key : Symbol] [reason : String] [read : Any])
    (block-field reason
      `(,#'base:let-values (((,name) (app (local field) body (literal ,key))))
        ,(conjunction `(app (local present?) ,name) read))))
  (define align (selected 'stated-alignment 'alignment "invalid alignment"
                         '(app (local want-enum) (literal "alignment") stated-alignment (local alignments))))
  (define widow (selected 'stated-widow 'widow_minimum_clusters "invalid widow_minimum_clusters"
                         '(app (local want-count) (literal "widow_minimum_clusters") stated-widow)))
  (define direction
    `(app (local measured-field) line
          (,#'base:if (app ,#'base:string? stated-mode) (literal "invalid writing_mode") (literal "writing_mode must be a string"))
          (,#'base:#%plain-lambda ()
           (,#'base:if (app (local present?) stated-mode)
             (app (local want-enum) (literal "writing_mode") stated-mode (local writing-modes))
             (literal horizontal-tb)))))
  `(,#'base:letrec-values
    (,(declaration 'breaks '(Listof brk)) ((breaks) ,(break-array))
     ,(declaration 'constructs '(Listof construct)) ((constructs) ,(construct-array))
     ,(declaration 'stops '(Listof tab-stop)) ((stops) ,stops)
     ((indent) ,(indent-option))
     ,(declaration 'alignment '(Option Alignment)) ((alignment) ,align)
     ,(declaration 'widow '(Option Positive-Integer)) ((widow) ,widow)
     ((stated-mode) (app (local field) body (literal writing_mode)))
     ,(declaration 'writing-mode 'WritingMode) ((mode) ,direction)
     ,(declaration 'style 'StyleInput) ((style) ,(style-option)))
    (app ,constructor source size frame clusters measure breaks constructs stops indent alignment widow mode style)))

;;; Both size dimensions have their own diagnostic before the common extent constructor.
(: input-dimensions (-> Node Any))
(define (input-dimensions extent)
  (define dimensions
    (block-field "invalid request size"
      `(,#'base:let-values (((size) (app (local want-object) (literal "size") (app (local require-field) body (literal size)))))
        (app (local closed!) (literal "size") size (datum (inline block)))
        size)))
  (define read
    `(,#'base:#%plain-lambda (name reason)
      (app (local measured-field) line reason
           (,#'base:#%plain-lambda () (app (local want-positive) reason (app (local require-field) dimensions name))))))
  `(,#'base:#%plain-lambda (body line)
    (,#'base:let-values (((dimensions) ,dimensions))
     (,#'base:letrec-values
      ((() (,#'base:begin (signature (:-internal read (Symbol String -> Positive-Integer))) (app ,#'base:values)))
       ((read) ,read))
      (app ,extent (app read (literal inline) (literal "invalid size inline"))
           (app read (literal block) (literal "invalid size block")))))))

;;; Trace required values through the bindings of the optional settings to the final paragraph.
(: paragraph-input (-> Node Any))
(define (paragraph-input constructor)
  (define keys '(source size frame clusters line_extent breaks constructs tab_stops first_line_indent
                        alignment widow_minimum_clusters writing_mode style))
  (define closed (block-field "unexpected request field" `(app (local closed!) (literal "the request") body (datum ,keys))))
  (define source
    (block-field "request source must be a string"
      `(app ,#'base:string->bytes/utf-8
        (app (local want-string) (literal "source") (app (local require-field) body (literal source))))))
  (define frame
    (block-field "invalid request frame"
      '(app (local want-enum) (literal "frame") (app (local require-field) body (literal frame)) (local frames))))
  (define clusters (block-field "invalid request clusters" '(app (local measured-clusters) body source)))
  (define width
    (block-field "invalid line_extent"
      '(app (local want-positive) (literal "line_extent") (app (local require-field) body (literal line_extent)))))
  (define options (paragraph-options constructor))
  (define body
    `(,#'base:let-values (((source) ,source))
      (,#'base:let-values (((limit) (app ,#'unsafe-bytes-length source)))
       (,#'base:let-values (((size) (app (local input-size) body line)))
        (,#'base:let-values (((frame) ,frame))
         (,#'base:let-values (((clusters) ,clusters))
          (,#'base:let-values (((measure) ,width)) ,options)))))))
  `(,#'base:#%plain-lambda (body line check-style document?) ,(side-effect closed body)))

(: standalone-request (-> Any))
(define (standalone-request)
  (define implementation
    `(,#'base:#%plain-lambda (input number style)
      (,#'base:let-values (((body) input))
       (,#'base:let-values (((line) (,#'base:if (literal #f) (literal #f) number)))
        (,#'base:let-values (((check-style) (,#'base:if (literal #f) ,#'base:void style)))
         (,#'base:let-values ()
          (app (local validate-paragraph) (app (local paragraph-fields) body line check-style (literal #f)))))))))
  `(,#'base:let-values (((read) ,implementation))
    (,#'base:case-lambda
     ((a) (app read a (literal #f) ,#'base:void))
     ((b n f) (app read b n f))
     ((c l) (app read c l ,#'base:void)))))

(: document-block-reader (-> Node Void))
(define (document-block-reader model)
  (define (record [name : Symbol] [fields : (Listof Symbol)])
    (define-values (_type constructor _test) (request-record model name #f fields model-path))
    constructor)
  (define make-title (record 'inline-title '(cut? gap spacing compact?)))
  (define make-heading (record 'block-heading '(span move-even? boundary columns first)))
  (define make-note (record 'endnote '(target offset cells indent gap-override)))
  (define make-block (record 'measured-block '(id text heading note)))
  (define body (block-field "invalid block" '(app (local want-object) (literal "block") value)))
  (define key (block-field "invalid block id" '(app (local identifier) body (literal id))))
  (define request `(app ,#'base:hash-set (app ,#'base:hash-set text (literal line_extent) measure) (literal writing_mode) mode))
  (define empty `(app ,#'unsafe-fx= (app ,#'unsafe-bytes-length (app ,#'unsafe-struct-ref content (literal 0))) (literal 0)))
  (define gap (page-when (conjunction 'note empty) '(app (local bad-field) line (literal "invalid endnote"))))
  (define paragraph (record 'paragraph '(source size frame clusters line-extent breaks constructs tab-stops
                                       first-line-indent alignment widow-minimum writing-mode style)))
  (check model model-path (cdr (definition model 'paragraph-fields)) (paragraph-input paragraph))
  (paragraph-callers paragraph)
  (check model model-path (cdr (definition model 'parse-request)) (standalone-request))
  (check model model-path (cdr (definition model 'bad-field))
         `(,#'base:#%plain-lambda (line reason)
           (,#'base:if line (app (local fail-input) (literal "line ~a: ~a") line reason)
                           (app (local fail-input) (literal "~a") reason))))
  (check model model-path (cdr (definition model 'parse-block))
         `(,#'base:#%plain-lambda (value mode measure line check-style)
           (,#'base:let-values (((body) ,body))
            (,#'base:let-values (((note) ,(endnote-input make-note)))
             (,#'base:letrec-values
              ((() (,#'base:begin (signature (:-internal heading (Option (U block-heading inline-title)))) (app ,#'base:values)))
               ((heading) ,(block-kind make-title make-heading))
               ((id) ,key)
               ((text) ,(block-content))
               (() (,#'base:begin (signature (:-internal request JsonObject)) (app ,#'base:values)))
               ((request) ,request)
               ((content) (app (local paragraph-fields) request line check-style (literal #t))))
              ,gap (app ,make-block id content heading note)))))))

;;; Read each emitted field by its resolved accessor and preserve the order of every array.
(: paragraph-output (-> Node Void))
(define (paragraph-output root)
  (define (verify [name : Symbol] [args : (Listof Symbol)] [body : Any])
    (check root protocol-path (cdr (definition root name)) `(,#'base:#%plain-lambda ,args ,body)))
  (define (many [sequence : Any] [write : Symbol])
    (define item (gensym 'item))
    (measured-list sequence item `(app (local ,write) ,item)))
  (define (at [index : Natural]) (note-member 'one index))
  (define (measure [index : Natural]) `(app (external ,arithmetic-path clamp-i32) ,(at index)))
  (define (interval [index : Natural]) `(app ,#'base:list ,(at index) ,(at (add1 index))))
  (verify 'layout->json '(lines diagnostics)
    `(app ,#'base:hasheq (literal lines) ,(many 'lines 'line->json)
          (literal diagnostics) ,(many 'diagnostics 'diagnostic->json)))
  (verify 'line->json '(one)
    `(app ,#'base:hasheq (literal range) ,(interval 0)
          (literal inline_origin) ,(measure 2) (literal block_origin) ,(measure 3)
          (literal inline_extent) ,(measure 4) (literal block_extent) ,(measure 5)
          (literal clusters) ,(many (at 6) 'placement->json)
          (literal attachments) ,(many (at 7) 'attachment->json)
          (literal trims) ,(many (at 8) 'trim->json)))
  (verify 'trim->json '(one)
    `(app ,#'base:hasheq (literal cluster) ,(at 0) (literal amount) ,(measure 1)
          (literal side) (,#'base:if ,(at 2) (literal "before") (literal "after"))
          (literal rule) ,(at 3)))
  (define box
    `(app ,#'base:hasheq (literal inline) (app ,#'unsafe-struct-ref ,(at 6) (literal 0))
          (literal block) (app ,#'unsafe-struct-ref ,(at 6) (literal 1))))
  (define fields
    `((literal range) ,(interval 1) (literal inline) ,(measure 3) (literal block) ,(measure 4)
      (literal advance) ,(measure 5) (literal size) ,box))
  (verify 'placement->json '(one)
    `(app ,#'base:hasheq (literal origin) (app ,#'base:hasheq (literal cluster) ,(at 0))
          ,@fields (literal frame) (app (local frame->json) ,(at 7))
          (literal writing_mode) (app (local writing-mode->json) ,(at 8))
          (literal transform) (app (local transform->json) ,(at 9))))
  (verify 'attachment->json '(one)
    `(app ,#'base:hasheq (literal construct) ,(at 0) ,@fields
          (literal writing_mode) (app (local writing-mode->json) ,(at 7))
          (literal transform) (app (local transform->json) ,(at 8))
          (literal symbol) (,#'base:let-values (((found) ,(at 9)))
                             (,#'base:if found (app ,#'base:string found) (literal null)))))
  (define (warning [name : String] [address : String])
    `(,#'base:let-values ()
       (app ,#'base:hasheq (literal code) (literal ,name) (literal severity) (literal "warning")
            (literal range) ,(interval 0) (literal jlreq) (literal ,address))))
  (verify 'diagnostic->json '(one)
    `(,#'base:if (app (external "engines/racket/compose.rkt" frame-advance-diagnostic?) one)
       ,(warning "layout.frame-contradicts-advance" "3.1.2")
       (,#'base:if (app (external "engines/racket/compose.rkt" overfull-diagnostic?) one)
         ,(warning "layout.overfull" "3.8.1") ,(warning "layout.widow" "3.5.4"))))
  (define (labels [a : Symbol] [b : Symbol] [fallback : String])
    (define (arm [key : Symbol] [other : Any])
      `(,#'base:if (app ,#'base:equal? tmp (literal ,key))
        (,#'base:let-values () (literal ,(symbol->string key))) ,other))
    `(,#'base:let-values (((tmp) value)) ,(arm a (arm b `(,#'base:let-values () (literal ,fallback))))))
  (verify 'frame->json '(value) (labels 'full-em 'proportional "half-em"))
  (verify 'transform->json '(value) (labels 'rotate-clockwise 'tate-chu-yoko "identity"))
  (verify 'writing-mode->json '(value)
    `(,#'base:if (app ,#'base:eq? value (literal vertical-rl)) (literal "vertical-rl") (literal "horizontal-tb"))))

;;; A caught refusal retains the original exception and both endpoints of its range.
(: reply-fields (-> Node Void))
(define (reply-fields root)
  (define (verify [name : Symbol] [pattern : Any])
    (check root protocol-path (cdr (definition root name)) pattern))
  (define result
    `(,#'base:let-values (((lines diagnostics) (app (external "engines/racket/compose.rkt" compose) para)))
       (app ,#'base:cons lines diagnostics)))
  (define answer (handled-by '(external "engines/racket/refusal.rkt" refusal?) 'raised 'raised result))
  (verify 'compose-paragraph `(,#'base:#%plain-lambda (para) ,answer))
  (define offset (note-member 'one 3))
  (define payload
    `(app ,#'base:hasheq (literal code) ,(note-member 'one 2) (literal range) (app ,#'base:list ,offset ,(note-member 'one 4))))
  (verify 'refusal->json
    `(,#'base:#%plain-lambda (one) (app ,#'base:hasheq (literal refusal) ,payload)))
  (verify 'response-envelope
    `(,#'base:#%plain-lambda (id response)
       (app ,#'base:hasheq (literal protocol) (local protocol) (literal spec) (local specification)
         (literal id) id (literal response) response))))

;;; Both folds prepend items for the current block and reverse the complete sequence at the end.
(: continuous-layout (-> Node Void))
(define (continuous-layout root)
  (define (placed [field : Symbol] [encoder : Symbol] [seed : Symbol] [pick : Any])
    (define one (gensym 'item))
    (define prior (gensym 'prior))
    (define item `(app ,#'base:hasheq (literal block_id) id (literal ,field) (app (local ,encoder) ,one)))
    (fold-items `(app ,pick result) one (list prior) (list seed) `(app ,#'base:cons ,item ,prior) #:list? #t))
  (define failed
    `(,#'base:let-values (((at) (app ,#'unsafe-struct-ref result (literal 3))))
      (app ,#'base:hasheq (literal refusal)
        (app ,#'base:hasheq (literal block_id) id (literal code) (app ,#'unsafe-struct-ref result (literal 2))
             (literal range) (app ,#'base:list at ,(note-member 'result 4))))))
  (define next
    `(app loop (app ,#'unsafe-cdr remaining)
          ,(placed 'line 'line->json 'rows #'unsafe-car)
          ,(placed 'diagnostic 'diagnostic->json 'notes #'unsafe-cdr)))
  (define present
    `(,#'base:let-values (((block) (app ,#'unsafe-car remaining)))
       (,#'base:let-values (((id) (app ,#'unsafe-struct-ref block (literal 0))))
        (,#'base:let-values (((result) (app (local compose-paragraph) (app ,#'unsafe-struct-ref block (literal 1)))))
         (,#'base:if (app (external "engines/racket/refusal.rkt" refusal?) result)
          (,#'base:let-values () ,failed) (,#'base:let-values () ,next))))))
  (define complete
    `(app ,#'base:hasheq (literal grid) geometry (literal diagnostics) (app ,#'base:reverse notes)
          (literal lines) (app ,#'base:reverse rows) (literal spreads) (literal ())))
  (define iteration
    `(,#'base:#%plain-lambda (remaining rows notes)
      (,#'base:if (app ,#'base:null? remaining)
        (,#'base:let-values () ,complete) (,#'base:let-values () ,present))))
  (check root protocol-path (cdr (definition root 'continuous-answer))
         `(,#'base:#%plain-lambda (blocks geometry)
           (app (,#'base:letrec-values (((loop) ,iteration)) loop) blocks (literal ()) (literal ())))))

;;; A page grid supplies dimensions even when no body block reaches pagination.
(: document-layout (-> Node Void))
(define (document-layout root)
  (define (field [record : Symbol] [index : Natural])
    `(app ,#'unsafe-struct-ref ,record (literal ,index)))
  (define blocks (field 'document 1))
  (define size
    `(app ,#'base:hasheq (literal width) ,(field 'grid 0) (literal height) ,(field 'grid 1)
          (literal line_extent) ,(field 'grid 2)))
  (define paged `(,#'base:if grid (app ,#'base:pair? ,blocks) (literal #f)))
  (define label
    `(,#'base:if grid (,#'base:if copy (app ,#'base:hash-has-key? result (literal spreads)) (literal #f))
                 (literal #f)))
  (check root protocol-path (cdr (definition root 'document-answer))
         `(,#'base:#%plain-lambda (document)
           (,#'base:let-values (((grid) ,(field 'document 0)))
            (,#'base:letrec-values
             ((() (,#'base:begin (signature (:-internal geometry Json)) (app ,#'base:values)))
              ((geometry) (,#'base:if grid ,size (literal null)))
              ((pictures) ,(field 'document 3))
              ((result) (,#'base:if ,paged
                           (app (local paginated-answer) document grid geometry pictures)
                           (app (local continuous-answer) ,blocks geometry)))
              ((copy) (,#'base:if grid ,(field 'grid 12) (literal #f))))
             (,#'base:if ,label (app (local label-pages) grid copy result) result))))))

;;; Resolve the common document error object before either loop advances.
(: page-error (-> Any Any Any Any Any))
(define (page-error key code start end)
  `(app ,#'base:hasheq (literal refusal)
     (app ,#'base:hasheq (literal block_id) ,key (literal code) ,code
          (literal range) (app ,#'base:list ,start ,end))))

(define page-refused? '(external "engines/racket/refusal.rkt" refusal?))
(define page-composition "engines/racket/compose.rkt")

;;; Exclude quoted data and type declarations when looking for the use of a lexical binding.
(: page-forms (-> Node (Listof Node)))
(define (page-forms expression)
  (match (syntax->list expression)
    [(cons head rest)
     (if (or (builtin? head #'base:quote) (builtin? head #'base:quote-syntax))
         '()
         (cons expression (append-map page-forms (cons head rest))))]
    [_ '()]))

;;; A spelling selects a single declaration.
;;; All uses below compare the binding of its identifier.
(: page-binding (-> (Listof Node) Symbol (Pairof Node Node)))
(define (page-binding forms label)
  (define found
    (for*/list : Definitions ([form (in-list forms)]
                               [group (in-list (match (nodes form)
                                                [(list* head groups _)
                                                 (if (or (builtin? head #'base:let-values)
                                                         (builtin? head #'base:letrec-values))
                                                     (nodes groups) (ann '() (Listof Node)))]
                                                [_ (ann '() (Listof Node))]))]
                               #:when (match (nodes group)
                                        [(list ids _) (and (pair? (nodes ids))
                                                           (eq? label (syntax-e (car (nodes ids)))))]
                                        [_ #f]))
      (cons (car (nodes (car (nodes group)))) (last (nodes group)))))
  (match found
    [(list (cons id rhs))
     (unless (and (identifier? id) (eq? (identifier-binding id) 'lexical)) (reject label))
     (cons id rhs)]
    [_ (reject label)]))

(: page-calls (-> (Listof Node) Node (Listof Node)))
(define (page-calls forms target)
  (for/list : (Listof Node) ([form (in-list forms)]
                             #:when (match (nodes form)
                                      [(list* app proc _) (and (application? app) (builtin? proc target))]
                                      [_ #f]))
    form))

;;; The first search and the retry must receive the original ordered vector.
(: page-search-entry (-> Node Node Void))
(define (page-search-entry root search)
  (define-values (_ args body) (function-parts root 'compose-pages))
  (match* (args (nodes body))
    [((list paragraphs grid notes) (list head bindings dispatch))
     (unless (builtin? head #'base:let-values) (reject 'page-inputs))
     (define-values (sources input) (one-binding bindings))
     (check root page-composition input `(app ,#'base:list->vector ,paragraphs))
     (define forms (page-forms dispatch))
     (define natural (page-binding forms 'natural))
     (define retry (page-binding forms 'retry))
     (define bought (page-binding forms 'bought))
     (define initial `(app ,#'base:make-vector (app ,#'unsafe-vector-length ,sources) (literal #f)))
     (check root page-composition (cdr natural) `(app ,search ,sources ,grid ,notes ,initial))
     (define attempt `(app ,search ,sources ,grid ,notes ,(car retry)))
     (check root page-composition (cdr bought)
            (conjunction `(app ,#'vector-member (literal #t) ,(car retry)) attempt))
     (unless (= (length (page-calls forms search)) 2) (reject 'page-search))
     (match (nodes (last (nodes dispatch)))
       [(list choice guard failed _)
        (unless (builtin? choice #'base:if) (reject 'page-outcome))
        (check root page-composition guard `(app ,#'base:not (app ,#'base:vector? ,(car natural))))
        (check root page-composition failed (car natural))]
       [_ (reject 'page-outcome)])]
    [(_ _) (reject 'page-inputs)]))

;;; The endnote flag is separate from the optional heading.
;;; The next block must have neither role and at least one measured item.
(: page-pair-test (-> Node Node Node Any))
(define (page-pair-test title sources source)
  (define inline `(app (external ,model-path inline-title?) ,title))
  (define index `(app ,#'base:add1 ,source))
  (define bound `(app ,#'base:< ,index (app ,#'unsafe-vector-length ,sources)))
  (define content `(app ,#'base:positive? (app ,#'unsafe-vector-length ,(note-member 'next 2))))
  (define body (conjunction `(app ,#'base:not ,(note-member 'next 5))
                            (conjunction `(app ,#'base:not ,(note-member 'next 6)) content)))
  (disjunction `(app ,#'base:not ,inline)
               (conjunction bound
                 `(,#'base:let-values (((next) (app ,#'base:vector-ref ,sources ,index))) ,body))))

;;; Only the inline arm may select inline-strip, and rejection must feed the same result guard.
(: page-inline-arm (-> Node Node (Listof Node) Void))
(define (page-inline-arm root grid forms)
  (define (id [label : Symbol]) (car (page-binding forms label)))
  (define opened (page-binding forms 'opened))
  (define found (page-binding forms 'found))
  (match (nodes (cdr opened))
    [(list first note _ remaining)
     (unless (and (builtin? first #'base:if) (builtin? note (id 'note))) (reject 'note-arm))
     (match (nodes remaining)
       [(list choice guard body _)
        (unless (builtin? choice #'base:if) (reject 'inline-arm))
        (check root page-composition guard `(app (external ,model-path inline-title?) ,(id 'title)))
        (define place
          `(app (local inline-strip) ,grid ,(id 'title) ,(id 'para) ,(id 'target) ,(id 'span)
                (app ,#'base:car ,(id 'single)) ,(id 'final?)))
        (check root page-composition body
               `(,#'base:let-values () ,(conjunction (id 'paired?) place)))]
       [_ (reject 'inline-arm)])]
    [_ (reject 'note-arm)])
  (match (nodes (cdr found))
    [(list choice guard _ absent)
     (unless (and (builtin? choice #'base:if) (builtin? guard (car opened)) (quoted? absent #f))
       (reject 'page-opening))]
    [_ (reject 'page-opening)])
  (unless (= (length (page-calls forms (car (definition root 'inline-strip)))) 1) (reject 'inline-strip)))

;;; The hash fold compares both components of the line address.
;;; The order in which the hash exposes its keys cannot affect the maximum.
(: page-last-position (-> Node Any))
(define (page-last-position cache)
  (define later
    (disjunction `(app ,#'base:> block index)
                 (conjunction `(app ,#'base:= block index) `(app ,#'base:> first at))))
  (define same `(app ,#'base:values index at))
  (define update
    `(,#'base:let-values ()
       (,#'base:let-values (((block) ,(note-member 'state 0)))
         (,#'base:let-values (((first) ,(note-member 'state 1)))
           (,#'base:if ,later (app ,#'base:values block first) ,same)))))
  (define result
    `(,#'base:let-values (((next-block next-start) ,update)) (app ,#'base:values next-block next-start)))
  (define recur `(app walk source start (app ,#'base:hash-iterate-next table i)))
  (define step
    `(,#'base:let-values ()
       (,#'base:let-values (((source start) ,result))
         (,#'base:if ,(loop-next #f) ,recur (app ,#'base:values source start)))))
  (define next
    `(,#'base:let-values (((state) (app ,#'base:hash-iterate-key table i)))
       (,#'base:if ,loop-ready ,step ,same)))
  (define visit
    `(,#'base:#%plain-lambda (index at i) (,#'base:let-values () (,#'base:if i ,next ,same))))
  `(,#'base:let-values (((origin) (,#'base:let-values (((a) (literal 0))) a)))
     (,#'base:let-values (((seed-start) (,#'base:let-values (((b) (literal 0))) b)))
       (,#'base:let-values (((table) ,cache)) ,(sequence-guard 'check-in-hash-keys 'table)
         (app (,#'base:letrec-values (((walk) ,visit)) walk) origin seed-start (app ,#'base:hash-iterate-first table))))))

;;; A failed table displaces the paragraph only at the maximum reachable address.
(: page-table-diagnostic (-> Node Node Node (Listof Node) Void))
(define (page-table-diagnostic root sources failed forms)
  (define cache (car (page-binding forms 'cache)))
  (define visit (page-binding forms 'visit))
  (define top (car (page-binding (page-forms (cdr visit)) 'top)))
  (define tables `(app ,#'unsafe-struct-ref (app ,#'base:vector-ref ,sources paragraph) (literal 4)))
  (define key `(app ,#'base:list paragraph offset ,(note-member 'item 0)))
  (define known `(,#'base:#%plain-lambda (item) (app ,#'base:hash-has-key? ,failed ,key)))
  (define latest `(app ,#'base:findf ,known (app ,#'base:reverse registered)))
  (define exhausted
    `(,#'base:let-values ()
       (,#'base:let-values (((paragraph offset) ,(page-last-position cache)))
         (,#'base:let-values (((registered) ,tables)) ,(disjunction latest 'paragraph)))))
  (match (nodes (last (nodes (last (nodes (cdr visit))))))
    [(list choice test result _)
     (unless (builtin? choice #'base:if) (reject 'page-exhaustion))
     (check root page-composition test `(app ,#'base:not ,top))
     (check root page-composition result exhausted)]
    [_ (reject 'page-exhaustion)]))

;;; Both the release fold and the booking test use the half-open interval of the line.
(: page-marked-tables (-> Node Node Any))
(define (page-marked-tables from to)
  (define at (note-member 'table 2))
  `(,#'base:#%plain-lambda (table)
     ,(conjunction `(app ,#'base:<= ,from ,at) `(app ,#'base:< ,at ,to))))

;;; The loop begins with the marked tables and returns the current head when it cannot move.
(: page-table-release (-> Node Void))
(define (page-table-release root)
  (define-values (_release args body) (function-parts root 'release-tables))
  (define forms (page-forms body))
  (define marked (page-binding forms 'marked))
  (match args
    [(list _ _ tables from to _)
     (check root page-composition (cdr marked) `(app ,#'base:filter ,(page-marked-tables from to) ,tables))]
    [_ (reject 'release-tables)])
  (define place (page-binding forms 'place))
  (define (initial? [form : Node])
    (match (nodes form)
      [(list app proc _ _ _ _ _ _ _ _)
       (and (application? app)
            (match (syntax->list proc)
              [(list head _ call) (and (builtin? head #'base:letrec-values) (builtin? call (car place)))]
              [_ #f]))]
      [_ #f]))
  (match (filter initial? forms)
    [(list call)
     (match (nodes call)
       [(list _ _ input first rows _ _ _ _ _)
        (check root page-composition input (car marked))
        (check root page-composition first '(literal 0))
        (check root page-composition rows '(literal ()))]
       [_ (reject 'table-release-arguments)])]
    [_ (reject 'table-release-input)])
  (match (nodes (cadr (nodes (cdr place))))
    [(list pending first rows ordinal slot room _ parts)
     (define state (car (page-binding forms 'state)))
     (define item (page-binding forms 'item))
     (check root page-composition (cdr item) `(app ,#'unsafe-car ,pending))
     (define retry (disjunction room `(app ,#'base:positive? ,slot)))
     (define move (car (page-binding forms 'move)))
     (define next `(app (local after-reserved) ,state ,ordinal ,slot ,room))
     (define again
       `(,#'base:let-values (((dest) ,next))
          (app ,(car place) ,pending ,first ,rows dest (app (local span-floor) ,state dest)
               (literal #f) (app ,move ,slot dest) ,parts)))
     (define (failure? [form : Node])
       (match (nodes form)
         [(list head _ _ answer) (and (builtin? head #'base:if) (builtin? answer (car item)))]
         [_ #f]))
     (match (filter failure? forms)
       [(list branch) (check root page-composition branch `(,#'base:if ,retry ,again ,(car item)))]
       [_ (reject 'table-release-failure)])]
    [_ (reject 'table-release-loop)]))

;;; A table failure records the source, starting item and identifier of the attempted line.
(: page-table-attempt (-> Node Node Node Node Node Node Node (Listof Node) Void))
(define (page-table-attempt root grid failed source context first items forms)
  (define from (page-binding forms 'from))
  (define to (page-binding forms 'to))
  (define last-index (car (page-binding forms 'last)))
  (check root page-composition (cdr from)
         `(app ,#'unsafe-struct-ref (app ,#'base:vector-ref ,items ,first) (literal 1)))
  (check root page-composition (cdr to)
         `(app ,#'unsafe-struct-ref (app ,#'base:vector-ref ,items ,last-index) (literal 2)))
  (define found (page-binding forms 'found))
  (define body (page-forms (cdr found)))
  (define tables (page-binding body 'tables))
  (define tab? (page-binding body 'tab?))
  (define drawn (car (page-binding body 'drawn)))
  (define closed (car (page-binding forms 'closed)))
  (check root page-composition (cdr tables) `(app ,#'unsafe-struct-ref ,context (literal 4)))
  (check root page-composition (cdr tab?)
         `(app ,#'base:ormap ,(page-marked-tables (car from) (car to)) ,(car tables)))
  (define use `(,#'base:if ,(car tab?) (app (local enter-booking) ,grid ,drawn) ,drawn))
  (match (page-calls body (car (definition root 'release-tables)))
    [(list call)
     (check root page-composition call
            `(app (local release-tables) ,closed ,grid ,(car tables) ,(car from) ,(car to) ,use))]
    [_ (reject 'table-release)])
  (define key `(app ,#'base:list ,source ,first (app ,#'unsafe-struct-ref ,(car found) (literal 0))))
  (define write `(app ,#'base:hash-set! ,failed ,key (literal #t)))
  (define (registration? [form : Node])
    (match (nodes form)
      [(list head guard _ _)
       (and (builtin? head #'base:if)
            (match (syntax->list guard)
              [(list app test arg) (and (application? app) (builtin? arg (car found))
                                        (imported? test model-path 'measured-table? page-composition))]
              [_ #f]))]
      [_ #f]))
  (match (filter registration? forms)
    [(list result)
     (check root page-composition result (page-when `(app (external ,model-path measured-table?) ,(car found)) write))]
    [_ (reject 'table-registration)]))

;;; The input to the loop is the state from the pending queue.
;;; Read the title, the note and the paragraph through the same page-source binding.
(: page-pair-advance (-> Node Node Node Node Node Void))
(define (page-pair-advance root sources grid failed advance)
  (match (nodes advance)
    [(list head args body)
     (unless (and (builtin? head #'base:#%plain-lambda) (= 2 (length (nodes args)))) (reject 'advance!))
     (define state (car (nodes args)))
     (define forms (page-forms body))
     (define (value [key : Symbol] [expected : Any])
       (define entry (page-binding forms key))
       (check root page-composition (cdr entry) expected)
       (car entry))
     (define source (value 'source `(app ,#'unsafe-struct-ref ,state (literal 0))))
     (define context (value 'context `(app ,#'base:vector-ref ,sources ,source)))
     (define (field [key : Symbol] [index : Natural])
       (value key `(app ,#'unsafe-struct-ref ,context (literal ,index))))
     (define title (field 'title 5))
     (define items (field 'items 2))
     (void (field 'para 0) (field 'note 6))
     (void (value 'count `(app ,#'unsafe-vector-length ,items)))
     (void (value 'paired? (page-pair-test title sources source)))
     (define attempt (page-binding forms 'attempt!))
     (unless (= 3 (length (page-calls forms (car attempt)))) (reject 'attempt!))
     (define first (value 'first `(app ,#'unsafe-struct-ref ,state (literal 1))))
     (page-table-attempt root grid failed source context first items forms)
     (page-inline-arm root grid forms)]
    [_ (reject 'advance!)]))

(: page-heading-pairs (-> Void))
(define (page-heading-pairs)
  (define root (expanded page-composition))
  (define-values (_source _build _test)
    (request-record root 'page-source #f
                    '(para style items pictures tables heading note kinds permitted held trims contradictions)
                    page-composition))
  (define-values (_state _new _state?)
    (request-record root 'page-state #f
                    '(source start column slot total active pending taken advance keep? room split? trail booked columns sides)
                    page-composition))
  (define-values (search args body) (function-parts root 'page-search))
  (page-search-entry root search)
  (match args
    [(list sources grid _ _)
     (define forms (page-forms body))
     (define advance (page-binding forms 'advance!))
     (match (page-calls forms (car advance))
       [(list call) (check root page-composition call `(app ,(car advance) state path))]
       [_ (reject 'advance!)])
     (define failed (page-binding forms 'failed))
     (check root page-composition (cdr failed) `(app ,#'base:make-hash))
     (page-table-release root)
     (page-table-diagnostic root sources (car failed) forms)
     (page-pair-advance root sources grid (car failed) (cdr advance))]
    [_ (reject 'page-search)]))

(: failed-paragraph (-> Symbol Any Any))
(define (failed-paragraph value key)
  `(,#'base:let-values ()
     (,#'base:let-values (((refusal-start) ,(note-member value 3)))
       ,(page-error key (note-member value 2) 'refusal-start (note-member value 4)))))

(: page-source-size (-> Symbol Any))
(define (page-source-size block)
  `(app ,#'unsafe-bytes-length (app ,#'unsafe-struct-ref ,(note-member block 1) (literal 0))))

;;; Preserve the original block list for error identifiers and zip reports with the same successful results.
(: placed-pages (-> Node Node Any))
(define (placed-pages plan? data)
  (define code
    `(,#'base:if ,(note-member 'bad-block 2) (literal "layout.heading-does-not-fit") (literal "layout.line-does-not-fit")))
  (define failure
    `(,#'base:let-values ()
       (,#'base:let-values (((bad-block) (app ,#'base:vector-ref (app ,#'base:list->vector blocks) results)))
         (,#'base:let-values (((end) ,(page-source-size 'bad-block)))
           ,(page-error (note-member 'bad-block 0) code '(literal 0) 'end)))))
  (define success
    `(,#'base:let-values ()
       (,#'base:let-values (((rows) (app (local page-notes) grid results (app assemble results) ,(note-member 'plan 1))))
         (,#'base:let-values (((reports) (app ,#'kernel-apply ,#'base:append (app ,#'base:map reported blocks results))))
           (app ,#'base:hasheq (literal grid) geometry (literal lines) (app ,#'base:map ,data rows)
                (literal spreads) (app (local document-spreads) grid rows)
                (literal diagnostics) (app ,#'base:append reports ,(note-member 'plan 2)))))))
  (define pages
    `(app (external ,page-composition compose-pages) (app ,#'base:reverse inputs) grid ,(note-member 'plan 0)))
  (define place
    `(,#'base:let-values ()
       (,#'base:let-values (((results) ,pages))
         (,#'base:if (app ,#'base:list? results) ,success
           (,#'base:if (app (external ,model-path measured-table?) results)
             (,#'base:let-values () (app refuse-table results)) ,failure)))))
  `(,#'base:let-values ()
     (,#'base:let-values (((plan) (app (local prepare-notes) doc grid)))
       (,#'base:if (app ,#'base:not (app ,plan? plan))
         (,#'base:let-values () plan)
         (,#'base:let-values (((bad-table) (app ,#'base:findf invalid-table? tables)))
           (,#'base:if bad-table (app refuse-table bad-table) ,place))))))

;;; The typed expander folds the truth test on the column count after the outer presence test.
(: page-admission (-> Node Any))
(define (page-admission root)
  (define-values (_type _build plan?) (request-record root 'note-plan #f '(margin band reports)))
  (define-values (_row _new _test fields) (record-fields root 'page-row #f '(ordinal data) protocol-path))
  (define count (note-member 'title 3))
  (define start (disjunction (note-member 'title 4) '(literal 0)))
  (define width
    `(,#'base:let-values (((span) ,count))
       (,#'base:if (,#'base:begin span (literal #t)) span (literal 0))))
  (define exceeds `(app ,#'base:> (app ,#'base:+ ,start ,width) ,(note-member 'grid 6)))
  (define outside
    (conjunction `(app (external ,model-path block-heading?) title) (conjunction count exceeds)))
  (define item
    (handled-by page-refused? 'raised 'raised `(app (external ,page-composition prepare-page-source) entry pictures tables)))
  (define refusal (failed-paragraph 'item (note-member 'entry 0)))
  (define invalid (conjunction 'title (disjunction 'outside? `(app ,#'unsafe-fx= size (literal 0)))))
  (define heading (page-error (note-member 'entry 0) '(literal "layout.heading-does-not-fit") '(literal 0) 'size))
  (define next `(app prepare (app ,#'unsafe-cdr rest) (app ,#'base:cons item inputs)))
  (define answer
    `(,#'base:if (app ,page-refused? item) ,refusal
       (,#'base:if ,invalid (,#'base:let-values () ,heading) (,#'base:let-values () ,next))))
  (define check-one
    `(,#'base:let-values ()
       (,#'base:let-values (((entry) (app ,#'unsafe-car rest)))
         (,#'base:let-values (((title) ,(note-member 'entry 2)))
           (,#'base:let-values (((size) ,(page-source-size 'entry)))
             (,#'base:let-values (((outside?) ,outside))
               (,#'base:let-values (((item) ,item)) ,answer)))))))
  `(,#'base:#%plain-lambda (rest inputs)
     (,#'base:if (app ,#'base:pair? rest) ,check-one ,(placed-pages plan? (cadr fields)))))

;;; The two vectors retain the order of the body, including a slot for every block without notes.
(: note-vector (-> Boolean Any Any))
(define (note-vector margin? make-item)
  (define capacity (gensym 'capacity))
  (define data (gensym 'data))
  (define used (gensym 'used))
  (define value (gensym 'value))
  (define more (gensym 'more))
  (define larger (gensym 'larger))
  (define loop (gensym 'loop))
  (define available `(app ,#'unsafe-fxmax (literal 4) (app ,#'unsafe-fx* (literal 2) ,capacity)))
  (define grow
    `(,#'base:let-values ()
       (,#'base:let-values (((,more) ,available))
         (,#'base:let-values (((,larger) (app ,#'base:make-vector ,more ,value)))
           (app ,#'base:vector-copy! ,larger (literal 0) ,data)
           (,#'base:set! ,capacity ,more) (,#'base:set! ,data ,larger)))))
  (define insert `(,#'base:let-values () (app ,#'unsafe-vector-set! ,data ,used ,value)))
  (define put
    `(,#'base:let-values (((,value) (,#'base:let-values () ,make-item)))
       (,#'base:if (app ,#'unsafe-fx= ,used ,capacity) ,grow ,insert)
       (,#'base:set! ,used (app ,#'unsafe-fx+ ,used (literal 1)))))
  (define none `(app ,#'base:values))
  (define action `(,#'base:let-values () (,#'base:let-values () ,put) ,none))
  (define step `(,#'base:let-values ((() ,action)) ,none))
  (define next (if margin? `(app ,#'unsafe-fx+ (literal 1) pos) 'rest))
  (define advance
    `(,#'base:let-values ()
       (,#'base:let-values ((() ,step)) (,#'base:if ,(loop-next #f) (app ,loop ,next) ,none))))
  (define iteration `(,#'base:if ,loop-ready ,advance ,none))
  (define by-block
    `(,#'base:#%plain-lambda (remaining)
       (,#'base:if (app ,#'base:pair? remaining)
         (,#'base:let-values (((entry) (app ,#'unsafe-car remaining)))
           (,#'base:let-values (((rest) (app ,#'unsafe-cdr remaining))) ,iteration)) ,none)))
  (define by-slot
    `(,#'base:#%plain-lambda (pos)
       (,#'base:if (app ,#'unsafe-fx< pos length)
         (,#'base:let-values (((group) (app ,#'unsafe-vector-ref vector pos))) ,iteration) ,none)))
  (define walk (if margin? by-slot by-block))
  (define call `(app (,#'base:letrec-values (((,loop) ,walk)) ,loop) ,(if margin? '(literal 0) 'blocks-list)))
  (define input
    (if margin?
        `(,#'base:let-values (((vector length) ,(note-sequence 'raw))) (app ,#'base:void) ,call)
        `(,#'base:let-values (((blocks-list) blocks)) ,(sequence-guard 'check-list 'blocks-list) ,call)))
  (define fill `(,#'base:begin (,#'base:let-values () ,input) (app ,#'base:void)))
  (define first (gensym 'first))
  (define original (gensym 'original))
  (define result (gensym 'result))
  (define (select [size : Node] [read : Node])
    `(,#'base:if (app ,#'unsafe-fx< ,first (app ,size ,original))
       (app ,read ,original ,first) (app ,#'base:vector-ref ,original ,first)))
  (define initial
    `(,#'base:let-values (((,first) (literal 0)) ((,original) ,data))
       (,#'base:if (app ,#'base:impersonator? ,original)
         ,(select #'unsafe-vector-length #'unsafe-vector-ref)
         ,(select #'unsafe-vector*-length #'unsafe-vector*-ref))))
  (define (typed [name : Symbol])
    `(() (,#'base:begin (signature (:-internal ,name (Vectorof (Listof marked-line)))) (app ,#'base:values))))
  (define trim
    `(,#'base:let-values ()
       (,#'base:letrec-values (,(typed 'new-vs) ((,result) (app ,#'base:make-vector ,used ,initial)))
         (app ,#'base:vector-copy! ,result (literal 1) ,data (literal 1) ,used) ,result)))
  `(,#'base:let-values ()
     (,#'base:let-values (((,capacity) (literal 0)))
       (,#'base:letrec-values (,(typed 'vs) ((,data) (app ,#'base:vector)) ((,used) (literal 0)))
         ,fill
         (,#'base:if (app ,#'base:= ,used (app ,#'unsafe-vector-length ,data)) (,#'base:let-values () ,data) ,trim)))))

(: note-sequence (-> Symbol Any))
(define (note-sequence raw)
  `(,#'base:let-values (((,raw) entries)) ,(sequence-guard 'check-vector raw)
     (app ,#'base:values ,raw (app ,#'unsafe-vector-length ,raw))))

;;; Check the last possible error in the order in which note lines become visible.
(: note-at-heading (-> Any))
(define (note-at-heading)
  (define present (conjunction `(app ,#'base:pair? attached) `(app ,#'unsafe-car attached)))
  (define found (disjunction 'prior-error (conjunction (note-member 'source-block 2) present)))
  (define step
    `(,#'base:let-values (((bad) (,#'base:let-values () ,found))) (app ,#'base:values bad)))
  (define recur `(app scan next-error tail (app ,#'unsafe-fx+ (literal 1) index)))
  (define ready `(,#'base:begin ,(conjunction loop-ready '(literal #t)) (literal #t)))
  (define advance
    `(,#'base:let-values ()
       (,#'base:let-values (((next-error) ,step)) (,#'base:if ,(loop-next #t) ,recur next-error))))
  (define iteration
    `(,#'base:let-values (((source-block) (app ,#'unsafe-car list-arg)))
       (,#'base:let-values (((tail) (app ,#'unsafe-cdr list-arg)))
         (,#'base:let-values (((attached) (app ,#'unsafe-vector-ref slots index)))
           (,#'base:if ,ready ,advance prior-error)))))
  (define more (conjunction `(app ,#'base:pair? list-arg) `(app ,#'unsafe-fx< index count)))
  (define loop
    `(,#'base:#%plain-lambda (prior-error list-arg index)
       (,#'base:let-values () (,#'base:if ,more ,iteration prior-error))))
  `(,#'base:let-values (((initial) (,#'base:let-values (((seed) (literal #f))) seed)))
     (,#'base:let-values (((all) blocks))
       (,#'base:let-values (((slots count) ,(note-sequence 'source)))
         ,(sequence-guard 'check-list 'all) (app ,#'base:void)
         (app (,#'base:letrec-values (((scan) ,loop)) scan) initial all (literal 0))))))

;;; The stable comparison uses the byte of each marked line, not the start of its own note.
(: ordered-notes (-> Any))
(define (ordered-notes)
  (define lists (path->string (collection-file-path "list.rkt" "racket" "private")))
  (define proc `(external ,lists ,(string->unreadable-symbol "sort7.1")))
  (define known `(app ,#'base:variable-reference-constant? (,#'base:#%variable-reference ,proc)))
  (define lookup `(app ,#'base:hash-ref by-source ,(note-member 'entry 0) (,#'base:#%plain-lambda () (literal ()))))
  `(,#'base:let-values (((rows) ,lookup))
     (,#'base:let-values (((items) (app ,#'base:reverse rows)))
       (,#'base:let-values (((before) earlier?))
         (,#'base:if ,known (app (external ,lists ,(string->unreadable-symbol "sort.1")) (literal #f) (literal #f) items before)
                            (app ,proc items before))))))

(: note-cap (-> Any))
(define (note-cap)
  `(,#'base:if side? ,(note-member 'grid 0) ,(note-member 'grid 1)))

(: note-depth (-> Symbol Any))
(define (note-depth row)
  `(app ,#'unsafe-struct-ref ,(note-member row 1) (literal 5)))

;;; The first parallel overflow takes precedence over a blocked margin note at the same source.
(: note-summary (-> Node Any))
(define (note-summary build)
  (define (flatten [name : Symbol]) `(app ,#'kernel-apply ,#'base:append (app ,#'base:vector->list ,name)))
  (define in-band `(,#'base:#%plain-lambda (row) (app ,#'unsafe-struct-ref (app mark row) (literal 4))))
  (define ordinary `(,#'base:#%plain-lambda (ordinary) (app ,#'base:not (app in-band? ordinary))))
  (define too-deep `(,#'base:#%plain-lambda (parallel) (app ,#'base:> ,(note-depth 'parallel) cap)))
  (define blocked (disjunction `(app ,#'base:findf outside? ,(flatten 'margin)) (note-at-heading)))
  (define problem (disjunction `(app ,#'base:findf ,too-deep band) blocked))
  (define retain `(app ,#'base:filter ,ordinary group))
  (define fields
    `(((entries) ,(note-vector #f (ordered-notes)))
      (() (,#'base:begin (signature (:-internal in-band? (marked-line -> Boolean))) (app ,#'base:values)))
      ((in-band?) ,in-band)
      ((band) (app ,#'base:filter in-band? ,(flatten 'entries)))
      ((margin) ,(note-vector #t retain))
      ((cap) ,(note-cap))
      ((problem) ,problem)))
  (define code
    `(,#'base:if (app in-band? problem)
       (,#'base:let-values () (literal "layout.line-does-not-fit"))
       (,#'base:if side? (,#'base:let-values () (literal "layout.sidenote-does-not-fit"))
                         (,#'base:let-values () (literal "layout.footnote-does-not-fit")))))
  (define failure (page-error (note-member 'problem 0) 'code (note-member 'line 0) (note-member 'line 1)))
  `(,#'base:let-values ()
     (,#'base:let-values (((blocks) ,(note-member 'doc 1)))
       (,#'base:letrec-values ,fields
         (,#'base:if problem
           (,#'base:let-values ()
             (,#'base:let-values (((line) ,(note-member 'problem 1)))
               (,#'base:let-values (((code) ,code)) ,failure)))
           (,#'base:let-values () (app ,build margin band (app ,#'base:reverse reports))))))))

;;; Register every accepted note once and propagate its original refusal before testing page capacity.
(: page-note-loop (-> Node Void))
(define (page-note-loop root)
  (define-values (_type build _test) (request-record root 'note-plan #f '(margin band reports)))
  (define (field [row : Symbol] [i : Natural])
    `(app ,#'unsafe-struct-ref (app mark ,row) (literal ,i)))
  (define compare `(app ,#'base:< ,(field 'left 2) ,(field 'right 2)))
  (define wide `(app ,#'base:>= ,(field 'side 3) ,(note-member 'grid 2)))
  (define depth `(app ,#'base:+ ,(note-depth 'side) (app (local note-gap) side) (literal 2)))
  (define outside (disjunction wide `(app ,#'base:> ,depth ,(note-cap))))
  (define fields
    `((() (,#'base:begin (signature (:-internal by-source (HashTable String (Listof marked-line)))) (app ,#'base:values)))
      ((by-source) (app ,#'base:make-hash))
      ((side?) (app ,#'base:eq? ,(note-member 'grid 3) (literal vertical-rl)))
      ((mark) (external ,page-composition marked-line-note))
      (() (,#'base:begin (signature (:-internal earlier? (marked-line marked-line -> Boolean))) (app ,#'base:values)))
      ((earlier?) (,#'base:#%plain-lambda (left right) ,compare))
      (() (,#'base:begin (signature (:-internal outside? (marked-line -> Boolean))) (app ,#'base:values)))
      ((outside?) (,#'base:#%plain-lambda (side) ,outside))))
  (define lookup `(app ,#'base:hash-ref by-source target (,#'base:#%plain-lambda () (literal ()))))
  (define marked `(app (external ,page-composition ,(string->unreadable-symbol "marked-line23.1")) key one note (literal 0)))
  (define lines
    (fold-items `(app ,#'unsafe-car answer) 'one '(kept) '(prior) `(app ,#'base:cons ,marked kept) #:list? #t))
  (define diagnostic
    `(app ,#'base:hasheq (literal block_id) key (literal diagnostic) (app (local diagnostic->json) report)))
  (define messages
    (fold-items `(app ,#'unsafe-cdr answer) 'report '(acc) '(reports) `(app ,#'base:cons ,diagnostic acc) #:list? #t))
  (define step
    `(,#'base:let-values ()
       (,#'base:let-values (((target) ,(note-member 'note 1)))
         (,#'base:let-values (((prior) ,lookup))
           (app ,#'base:hash-set! by-source target ,lines)
           (app register (app ,#'unsafe-cdr notes) ,messages)))))
  (define present
    `(,#'base:let-values ()
       (,#'base:let-values (((note) (app ,#'unsafe-car notes)))
         (,#'base:let-values (((block) ,(note-member 'note 0)))
           (,#'base:let-values (((key) ,(note-member 'block 0)))
             (,#'base:let-values (((answer) (app (local compose-paragraph) ,(note-member 'block 1))))
               (,#'base:if (app ,page-refused? answer) ,(failed-paragraph 'answer 'key) ,step)))))))
  (define loop
    `(,#'base:#%plain-lambda (notes reports)
       (,#'base:if (app ,#'base:null? notes) ,(note-summary build) ,present)))
  (check root protocol-path (cdr (definition root 'note-gap))
    `(,#'base:#%plain-lambda (row)
       (app ,#'base:quotient (app ,#'base:add1 ,(note-depth 'row)) (literal 2))))
  (check root protocol-path (cdr (definition root 'prepare-notes))
    `(,#'base:#%plain-lambda (doc grid)
       (,#'base:letrec-values ,fields
         (app (,#'base:letrec-values (((register) ,loop)) register) ,(note-member 'doc 2) (literal ()))))))

;;; A table occupies the caption, header and first data row on the first fragment.
;;; Every data row also needs to fit an empty column on its own.
(: table-admission (-> (Listof Any)))
(define (table-admission)
  (define title `(app ,#'base:hash-has-key? titles ,(note-member 'checked-table 1)))
  (define wide `(app ,#'base:> ,(note-member 'checked-table 3) width))
  (define deep `(,#'base:#%plain-lambda (row-height) (app ,#'base:> row-height depth)))
  (define rows `(app ,#'base:ormap ,deep data-rows))
  (define group
    `(app ,#'base:+ ,(note-member 'checked-table 4) ,(note-member 'checked-table 5) (app ,#'unsafe-car data-rows)))
  (define blocked
    (disjunction `(app ,#'base:null? data-rows) `(app ,#'base:> ,group depth)))
  (define invalid (disjunction title (disjunction wide (disjunction rows blocked))))
  (define failure
    `(app ,#'base:hasheq (literal refusal)
          (app ,#'base:hasheq (literal block_id) ,(note-member 'rejected-table 0)
               (literal code) (literal "layout.table-does-not-fit")
               (literal range) (app ,#'base:list (literal 0) (literal 0)))))
  `((() (,#'base:begin (signature (:-internal invalid-table? (measured-table -> Boolean))) (app ,#'base:values)))
    ((invalid-table?) (,#'base:#%plain-lambda (checked-table)
      (,#'base:let-values (((data-rows) ,(note-member 'checked-table 6))) ,invalid)))
    (() (,#'base:begin (signature (:-internal refuse-table (measured-table -> JsonObject))) (app ,#'base:values)))
    ((refuse-table) (,#'base:#%plain-lambda (rejected-table) ,failure))))

;;; Only the page continuation can evaluate the deferred helpers.
;;; The figure pass reads the original array before the first paragraph can be prepared.
(: illustration-priority (-> Node Void))
(define (illustration-priority root)
  (define (defer [name : Symbol] [type : Any] [arity : Natural])
    `((() (,#'base:begin (signature (:-internal ,name ,type)) (app ,#'base:values)))
      ((,name) (page-closure ,arity))))
  (define helpers
    `(,@(defer 'plates '(page-cut (Listof page-row) -> (Listof page-row)) 2)
      ,@(defer 'graphic '(Integer (Pairof picture Integer) -> page-row) 2)
      ((tables) ,(note-member 'doc 4))
      ,@(table-admission)))
  (define continuation
    `(,@(defer 'body-rows '(measured-block paginated -> (Listof page-row)) 2)
      ,@(defer 'at '(page-cut -> Integer) 1)
      ,@(defer 'finish '((Option Integer) Integer Boolean (Listof page-row) -> (Listof page-row)) 4)
      ,@(defer 'assemble '((Listof paginated) -> (Listof page-row)) 1)
      ,@(defer 'reported '(measured-block paginated -> (Listof Json)) 2)))
  (define prepare
    `(,#'base:let-values ()
       (,#'base:letrec-values ,continuation
         (app (,#'base:letrec-values (((prepare) ,(page-admission root))) prepare) blocks (literal ())))))
  (define fallback (conjunction `(app ,#'base:pair? pictures) `(app ,#'unsafe-car pictures)))
  (define first
    (disjunction 'invalid (disjunction fallback '(app (local fail) (literal "missing illustration")))))
  (define refuse-picture
    `(,#'base:let-values ()
       (app ,#'base:hasheq (literal refusal)
            (app ,#'base:hasheq (literal block_id) (app ,#'unsafe-struct-ref ,first (literal 0))
                 (literal code) (literal "layout.illustration-does-not-fit")
                 (literal range) (app ,#'base:list (literal 0) (literal 0))))))
  (define ready (conjunction `(app ,#'base:not invalid) `(app ,#'base:pair? blocks)))
  (define branch `(,#'base:letrec-values ,helpers (,#'base:if ,ready ,prepare ,refuse-picture)))
  (define add
    `(,#'base:let-values (((key value) (,#'base:let-values () (app ,#'base:values ,(note-member 'block 0) (literal #t)))))
       (app ,#'base:hash-set table key value)))
  (define titles
    (fold-items 'blocks 'block '(table) (list `(app ,#'base:make-immutable-hash ,#'base:null))
                add #:when (note-member 'block 2)))
  (define (too-big [index : Natural] [limit : Symbol])
    `(app ,#'base:> (app ,#'unsafe-struct-ref ,(note-member 'pic 3) (literal ,index)) ,limit))
  (define at-heading
    (conjunction (note-member 'pic 6) `(app ,#'base:hash-has-key? titles ,(note-member 'pic 1))))
  (define invalid (disjunction (too-big 0 'width) (disjunction (too-big 1 'depth) at-heading)))
  (define depth `(app ,#'base:+ (app ,#'base:* (app ,#'base:sub1 ,(note-member 'grid 5)) step) em))
  (define shared `(,#'base:#%plain-lambda (row) (app (external ,model-path inline-title?) ,(note-member 'row 2))))
  (define bindings
    `(((blocks) ,(note-member 'doc 1))
      ((shared?) (app ,#'base:ormap ,shared blocks))
      ((ends?) (app ,#'base:ormap (external ,model-path measured-block-note) blocks))
      ((step) ,(note-member 'grid 7)) ((width) ,(note-member 'grid 2)) ((em) ,(note-member 'grid 4))
      ((depth) ,depth) ((titles) ,titles)
      ((invalid) (app ,#'base:findf (,#'base:#%plain-lambda (pic) ,invalid) pictures))))
  (define body
    (for/fold ([tail : Any branch]) ([binding (in-list (reverse bindings))])
      `(,#'base:let-values (,binding) ,tail)))
  (check root protocol-path (cdr (definition root 'paginated-answer))
         `(,#'base:#%plain-lambda (doc grid geometry pictures) ,body)))

;;; The version branch passes the original identifier, request body and line number to the document reader.
(: document-dispatch (-> Node Node Node Void))
(define (document-dispatch root document? wire?)
  (document-layout root)
  (continuous-layout root)
  (reply-fields root)
  (paragraph-output root)
  (illustration-priority root)
  (page-note-loop root)
  (define resolve
    `(,#'base:#%plain-lambda (style) (app ,#'base:void (app (external "engines/racket/style.rkt" resolve-style) style))))
  (define read
    `(app (external ,model-path parse-document)
          (app ,#'unsafe-struct-ref one (literal 1))
          (app ,#'unsafe-struct-ref one (literal 2))
          ,resolve (external "engines/racket/compose.rkt" check-page-tabs)))
  (define paragraph
    `(app (external ,model-path parse-request) (app ,#'unsafe-struct-ref one (literal 1)) number ,resolve))
  (define refusal? '(external "engines/racket/refusal.rkt" refusal?))
  (check root protocol-path (cdr (definition root 'paragraph-answer))
         `(,#'base:#%plain-lambda (one)
           (,#'base:let-values (((number) (,#'base:if (app ,wire? one) (app ,#'unsafe-struct-ref one (literal 2)) (literal #f))))
            (,#'base:let-values (((para) ,paragraph))
             (,#'base:let-values (((result) (app (local compose-paragraph) para)))
              (app (local response-envelope) (app ,#'unsafe-struct-ref one (literal 0))
                   (,#'base:if (app ,refusal? result)
                    (app (local refusal->json) result)
                    (app (local layout->json) (app ,#'unsafe-car result) (app ,#'unsafe-cdr result)))))))))
  (check root protocol-path (cdr (definition root 'answer))
         `(,#'base:#%plain-lambda (one)
           (,#'base:if (app ,document? one)
             (app ,#'base:hasheq (literal protocol) (local document-protocol)
                  (literal spec) (local specification) (literal id) (app ,#'unsafe-struct-ref one (literal 0))
                  (literal response) (app (local document-answer) ,read))
             (app (local paragraph-answer) one)))))

;;; The required blocks array and optional attachments share a reader with distinct missing-field behavior.
;;; A match definition must check every pair and return the fields in their original order.
(: matched-fields (-> (Listof Symbol) Any Any))
(define (matched-fields fields read)
  (define input (gensym 'input))
  (define value (gensym 'value))
  (define fail (gensym 'fail))
  (define next (gensym 'next))
  (define wrong `(,#'base:let-values () (app ,fail)))
  (define failure
    `(,#'base:#%plain-lambda ()
       (app ,#'match:error ,input (app ,#'syntax-srclocs match-location) (literal match-define))))
  (define locals (for/list : (Listof Symbol) ([field (in-list fields)]) (gensym field)))
  (define done `(,#'base:let-values () (app ,#'base:values ,@locals)))
  (: select (-> (Listof Symbol) Symbol Any Any))
  (define (select remaining source body)
    (define (test [op : Node] [result : Any])
      `(,#'base:if (,#'base:begin (app ,op ,source) (literal #t)) (,#'base:let-values () ,result) ,wrong))
    (match remaining
      ['() (test #'base:null? `(,#'base:let-values () (,#'base:let-values () ,body)))]
      [(cons field more)
       (define head (gensym 'head))
       (define tail (gensym 'tail))
       (define use `(,#'base:let-values (((,field) ,head)) ,body))
       (test #'base:pair?
             `(,#'base:let-values (((,head) (app ,#'unsafe-car ,source)))
               (,#'base:let-values (((,tail) (app ,#'unsafe-cdr ,source))) ,(select more tail use))))]))
  `(,#'base:let-values (((,value) ,read))
    (,#'base:let-values (((,input) ,value))
     (,#'base:let-values (((,fail) ,failure))
      (,#'base:let-values (((,next) (,#'base:#%plain-lambda () ,(select locals input done))))
        (,#'base:begin ,input (,#'base:let-values () (app ,next))))))))

(: note-choice (-> String String String Any))
(define (note-choice parallel side foot)
  `(,#'base:if parallel? (,#'base:let-values () (literal ,parallel))
     (,#'base:if side? (,#'base:let-values () (literal ,side)) (,#'base:let-values () (literal ,foot)))))

;;; The note and mark are closed objects and both identifiers precede the offset.
(: note-inputs (-> Any))
(define (note-inputs)
  (define (object [name : String] [source : Symbol] [field : Symbol])
    `(app (local want-object) (literal ,name) (app (local require-field) ,source (literal ,field))))
  (define mark '(app (local closed!) (literal "anchor") anchor (datum (block_id offset))))
  (define parts
    `(,#'base:let-values (((payload) ,(object "footnote text" 'note 'text)))
       (,#'base:let-values (((dims) ,(object "size" 'payload 'size)))
         (app ,#'base:list (app (local identifier) note (literal id))
              (app (local identifier) anchor (literal block_id))
              (app (local want-offset) (literal "offset") (app (local require-field) anchor (literal offset)))
              payload (app (local want-positive) (literal "inline") (app (local require-field) dims (literal inline)))))))
  (define reference
    `(,#'base:let-values (((anchor) ,(object "anchor" 'note 'anchor))) ,(side-effect mark parts)))
  (define expected
    `(,#'base:if (app ,#'base:equal? (app (local require-field) note (literal kind)) kind)
       (app ,#'base:void) (,#'base:let-values () (app (local fail-input) (literal "invalid note kind")))))
  (define select
    `(,#'base:let-values (((kind) ,(note-choice "parallel" "sidenote" "footnote")))
       ,(side-effect expected reference)))
  (define allowed '(app (local closed!) (literal "note") note (datum (kind id text anchor))))
  `(app (local measured-field) line invalid
        (,#'base:#%plain-lambda ()
          (,#'base:let-values (((note) (app (local want-object) (literal "note") value)))
            ,(side-effect allowed select)))))

;;; Use the reserved area only for parallel notes and retain the residual inset and original byte.
(: document-note-reader (-> Node Void))
(define (document-note-reader model)
  (define-values (_type make-note _test)
    (request-record model 'measured-note #f '(block target offset inset parallel?) model-path))
  (define (kind [name : String])
    (conjunction `(app (external ,json-path json-object?) value)
                 `(app ,#'base:equal? (app ,#'base:hash-ref value (literal kind) (literal #f)) (literal ,name))))
  (define invalid (note-choice "invalid parallel note" "invalid sidenote" "invalid footnote"))
  (define area (conjunction 'parallel? (conjunction 'grid (note-member 'grid 11))))
  (define missing (note-choice "a parallel note requires a reserved area on the page"
                               "a sidenote requires a vertical page" "a footnote requires a horizontal page"))
  (define direction `(app ,#'base:eq? ,(note-member 'grid 3)
                          (,#'base:if side? (literal vertical-rl) (literal horizontal-tb))))
  (define permitted (conjunction 'grid `(,#'base:if parallel? area ,direction)))
  (define check-page `(,#'base:if ,permitted (app ,#'base:void)
                        (,#'base:let-values () (app (local bad-field) line ,missing))))
  (define reject-note '(app (local bad-field) line invalid))
  (define conflict (conjunction 'area `(app ,#'base:not (app ,#'base:= ,(note-member 'area 1) em))))
  (define measure `(,#'base:if area ,(note-member 'area 2) ,(note-member 'grid 2)))
  (define input `(app ,#'base:hasheq (literal kind) (literal "paragraph") (literal id) id (literal text) text))
  (define paragraph
    `(app (local parse-block) ,input (app ,#'base:symbol->string ,(note-member 'grid 3))
          (app ,#'base:max (literal 1) (app ,#'base:- measure inset)) line check-style))
  (define clusters `(app ,#'unsafe-struct-ref ,(note-member 'block 1) (literal 3)))
  (define empty `(app ,#'unsafe-fx= (app ,#'unsafe-vector-length ,clusters) (literal 0)))
  (define content
    `(,#'base:let-values (((measure) ,measure))
      (,#'base:let-values (((inset) (app ,#'base:remainder measure em)))
       (,#'base:let-values (((block) ,paragraph))
         ,(page-when empty reject-note) (app ,make-note block target index inset parallel?)))))
  (define fields '(id target index text em))
  (define body
    `(,#'base:let-values (((,@fields) ,(matched-fields fields (note-inputs))))
       ,(side-effect (page-when conflict reject-note) content)))
  (check model model-path (cdr (definition model 'parse-note))
    `(,#'base:#%plain-lambda (value grid line check-style)
      (,#'base:let-values (((side?) ,(kind "sidenote")))
       (,#'base:let-values (((parallel?) ,(kind "parallel")))
        (,#'base:let-values (((invalid) ,invalid))
         (,#'base:let-values (((area) ,area)) ,(side-effect check-page body))))))))

;;; Both records start with a nonempty key and a closed mark on the original paragraph.
(: attached-object (-> String (Listof Symbol) Any Any))
(define (attached-object name fields body)
  (define id (string-append name " id"))
  (define empty (page-when `(app ,#'unsafe-fx= (app ,#'unsafe-string-length key) (literal 0))
                           `(app (local fail-input) (literal ,(string-append id " must be non-empty")))))
  (define mark '(app (local want-object) (literal "anchor") (app (local require-field) obj (literal anchor))))
  (define closed '(app (local closed!) (literal "anchor") anchor (datum (block_id offset))))
  (define parts
    `(,#'base:let-values (((target) (app (local identifier) anchor (literal block_id))))
       (,#'base:let-values (((offset) (app (local want-offset) (literal "offset")
                                           (app (local require-field) anchor (literal offset))))) ,body)))
  (define read-mark `(,#'base:let-values (((anchor) ,mark)) ,(side-effect closed parts)))
  (define read-key
    `(,#'base:let-values (((key) (app (local want-string) (literal ,id) (app (local require-field) obj (literal id)))))
       ,(side-effect empty read-mark)))
  (define allowed `(app (local closed!) (literal ,name) obj (datum ,fields)))
  `(,#'base:#%plain-lambda (value)
    (,#'base:let-values (((obj) (app (local want-object) (literal ,name) value)))
      ,(side-effect allowed read-key))))

(: attachment-gap (-> Symbol Any))
(define (attachment-gap fields)
  (conjunction `(app ,#'base:hash-has-key? ,fields (literal gap))
               `(app (local want-non-negative) (literal "gap") (app (local require-field) ,fields (literal gap)))))

;;; Read both weights in order and preserve an absent gap for the page-specific default.
(: picture-input (-> Node Void))
(define (picture-input model)
  (define-values (_wrap wrap _wrap?)
    (request-record model 'wrap-setting #f '(side gap least) model-path))
  (define-values (_picture picture _picture?)
    (request-record model 'picture #f '(id target offset size inside outside wrap) model-path))
  (define valid (page-unless `(app ,#'base:member side (datum ("inline-start" "inline-end"))) "invalid illustration side"))
  (define least
    `(app (local want-positive) (literal "minimum_cells")
          (app ,#'base:hash-ref opts (literal minimum_cells) (,#'base:#%plain-lambda () (literal 9)))))
  (define setting
    `(,#'base:let-values (((opts) (app (local want-object) (literal "wrap") (app (local require-field) obj (literal wrap)))))
       (,#'base:let-values (((side) (app (local want-string) (literal "side") (app (local require-field) opts (literal side)))))
         (app (local closed!) (literal "wrap") opts (datum (side gap minimum_cells)))
         ,valid (app ,wrap side ,(attachment-gap 'opts) ,least))))
  (define optional (conjunction `(app ,#'base:hash-has-key? obj (literal wrap)) setting))
  (define weights
    `(app (local want-array) (literal "illustration weight")
          (app ,#'base:hash-ref obj (literal weight) (,#'base:#%plain-lambda () (datum (2 1))))))
  (define two (page-unless `(app ,#'unsafe-fx= (app ,#'base:length weights) (literal 2)) "expected two illustration weights"))
  (define record
    `(,#'base:let-values (((option) ,optional))
       (app ,picture key target offset dims (app (local want-positive) (literal "inside") (app ,#'base:car weights))
            (app (local want-positive) (literal "outside") (app ,#'base:car (app ,#'base:cdr weights))) option)))
  (define size '(app (local parse-size) (literal "illustration") (app (local require-field) obj (literal size))))
  (define data
    `(,#'base:let-values (((dims) ,size))
       (,#'base:let-values (((weights) ,weights)) ,(side-effect two record))))
  (check model model-path (cdr (definition model 'parse-picture))
         (attached-object "illustration" '(id size anchor weight wrap) data)))

;;; Sum the caption and header groups separately but retain every individual data row.
(: table-input (-> Node Void))
(define (table-input model)
  (define-values (_table make-table _table?)
    (request-record model 'measured-table #f '(id target offset width caption header rows gap every? both?) model-path))
  (define row `(app ,#'base:cons (,#'base:let-values () (app (local want-positive) (literal "row depth") item)) rows))
  (define group
    `(app (local want-array) (literal "rows")
          (app ,#'base:hash-ref obj name (,#'base:#%plain-lambda () (datum ())))))
  (define fold (fold-items group 'item '(rows) (list #'base:null) row #:list? #t))
  (define depths `(,#'base:#%plain-lambda (name) (app ,#'base:reverse ,fold)))
  (define missing (page-when `(app ,#'base:null? data) '(app (local fail-input) (literal "a table needs a data row"))))
  (define normal `(app ,#'base:string=? choice default))
  (define alternate `(app ,#'base:string=? choice alternative))
  (define check-choice (page-unless (disjunction normal alternate) "invalid table choice"))
  (define value
    `(app (local want-string) (app ,#'base:symbol->string flag)
       (app ,#'base:hash-ref obj flag (,#'base:#%plain-lambda () default))))
  (define choose
    `(,#'base:#%plain-lambda (flag default alternative)
      (,#'base:let-values (((choice) ,value)) ,check-choice ,alternate)))
  (define (sum [name : Symbol]) `(app ,#'kernel-apply ,#'base:+ (app depths (literal ,name))))
  (define width '(app (local want-positive) (literal "inline") (app (local require-field) obj (literal inline))))
  (define body
    `(,#'base:let-values (((width) ,width))
       (,#'base:letrec-values
        ((() (,#'base:begin (signature (:-internal depths (Symbol -> (Listof Positive-Integer)))) (app ,#'base:values)))
         ((depths) ,depths)
         ((data) (app depths (literal rows)))
         (() (,#'base:begin ,missing (app ,#'base:values)))
         ((gap) ,(attachment-gap 'obj))
         (() (,#'base:begin (signature (:-internal alternative? (Symbol String String -> Boolean))) (app ,#'base:values)))
         ((alternative?) ,choose))
        (app ,make-table key target offset width ,(sum 'caption) ,(sum 'header) data gap
             (app alternative? (literal repeat_header) (literal "page") (literal "every"))
             (app alternative? (literal split_rule) (literal "continuation") (literal "both"))))))
  (check model model-path (cdr (definition model 'parse-table))
         (attached-object "table" '(id anchor inline caption header rows gap repeat_header split_rule) body)))

;;; A page is required at the first element, after the array type check.
(: paged-items (-> Symbol Symbol String String Any))
(define (paged-items key reader missing invalid)
  (define value (gensym 'value))
  (define rows (gensym 'rows))
  (define page `(,#'base:if grid (app ,#'base:void) (,#'base:let-values () (app (local bad-field) line (literal ,missing)))))
  (define read `(app (local measured-field) line (literal ,invalid) (,#'base:#%plain-lambda () (app (local ,reader) ,value))))
  (define step `(app ,#'base:cons (,#'base:let-values () ,page ,read) ,rows))
  `(app ,#'base:reverse ,(fold-items `(app items (literal ,key)) value (list rows) (list #'base:null) step #:list? #t)))

;;; Resolve the two structure accessors used as predicates by ormap.
;;; The block reader has already checked the field order and each generated accessor.
(: block-predicates (-> Node (Values Node Node)))
(define (block-predicates model)
  (define groups
    (for/list : (Listof (Listof Node)) ([form (in-list (cdr (nodes (last (nodes model)))))]
                                         #:when (match (nodes form)
                                                  [(list head names _)
                                                   (and (builtin? head #'base:define-values)
                                                        (pair? (nodes names))
                                                        (eq? (syntax-e (car (nodes names))) 'struct:measured-block))]
                                                  [_ #f]))
      (nodes (cadr (nodes form)))))
  (match groups
    [(list (list _ _ _ _ _ heading note)) (values heading note)]
    [_ (reject 'block-predicates)]))

;;; Every body cluster contributes its first byte and the identifier of its own block.
(: register-clusters (-> Any))
(define (register-clusters)
  (define cells `(app ,#'unsafe-struct-ref ,(note-member 'body-block 1) (literal 3)))
  (define key `(app ,#'base:cons ,(note-member 'body-block 0) ,(note-member 'current-cluster 0)))
  (define register `(app ,#'base:hash-set! anchors ,key (literal #t)))
  (define none `(app ,#'base:values))
  (define read `(,#'base:let-values () (,#'base:let-values () ,register) ,none))
  (define effect `(,#'base:let-values ((() ,read)) ,none))
  (define step
    `(,#'base:let-values ()
       (,#'base:let-values ((() ,effect))
         (,#'base:if ,(loop-next #f) (app advance (app ,#'unsafe-fx+ (literal 1) position)) ,none))))
  (define iteration
    `(,#'base:let-values (((current-cluster) (app ,#'unsafe-vector-ref cells position)))
       (,#'base:if ,loop-ready ,step ,none)))
  (define loop
    `(,#'base:#%plain-lambda (position)
       (,#'base:if (app ,#'unsafe-fx< position size) ,iteration ,none)))
  (define input
    `(,#'base:let-values (((source) ,cells)) ,(sequence-guard 'check-vector 'source)
       (app ,#'base:values source (app ,#'unsafe-vector-length source))))
  `(,#'base:begin
     (,#'base:let-values ()
       (,#'base:let-values (((cells size) ,input))
         (app ,#'base:void) (app (,#'base:letrec-values (((advance) ,loop)) advance) (literal 0))))
     (app ,#'base:void)))

;;; Reject a repeated identifier before recording it, across all four input lists.
(: register-ids (-> Symbol Boolean Boolean Any))
(define (register-ids sequence nested? bound?)
  (define current (gensym 'object))
  (define key (gensym 'key))
  (define id (if nested? `(app ,#'unsafe-struct-ref ,(note-member current 0) (literal 0)) (note-member current 0)))
  (define candidate (if bound? key id))
  (define check-id
    (page-when `(app ,#'base:hash-has-key? seen ,candidate)
               '(app (local fail-input) (literal "duplicate block identifier"))))
  (define register `(app ,#'base:hash-set! seen ,candidate (literal #t)))
  (if bound?
      (each-item sequence current `(,#'base:let-values (((,key) ,id)) ,check-id ,register))
      (each-item sequence current check-id #:after (list register))))

(: known-mark (-> Symbol Natural Natural Any Any))
(define (known-mark item target offset reason)
  (define pair `(app ,#'base:cons ,(note-member item target) ,(note-member item offset)))
  `(,#'base:if (app ,#'base:hash-has-key? anchors ,pair) (app ,#'base:void)
     (,#'base:let-values () (app (local fail-input) ,reason))))

;;; The forward loop makes an endnote depend only on earlier ordinary paragraphs.
(: register-marks (-> Any))
(define (register-marks)
  (define when-present
    (disjunction 'ends
      (disjunction `(app ,#'base:pair? notes)
        (disjunction `(app ,#'base:pair? pictures) `(app ,#'base:pair? tables)))))
  (define prior (known-mark 'ending 0 1 '(literal "an endnote must reference the start of an earlier body cluster")))
  (define visit
    `(,#'base:let-values (((ending) ,(note-member 'body-block 3)))
       (,#'base:if ending (,#'base:let-values () ,prior)
         ,(page-when `(app ,#'base:not ,(note-member 'body-block 2)) (register-clusters)))))
  (page-when when-present (each-item 'blocks 'body-block visit)))

;;; Check pictures, tables and notes against the completed index in that order.
(: reference-steps (-> (Listof Any)))
(define (reference-steps)
  (define reason
    `(,#'base:if ,(note-member 'current-note 4)
       (,#'base:let-values () (literal "a parallel note must reference the start of a body cluster"))
       (,#'base:if (app ,#'base:eq? mode (literal vertical-rl))
         (,#'base:let-values () (literal "a sidenote must reference the start of a body cluster"))
         (,#'base:let-values () (literal "a footnote must reference the start of a body cluster")))))
  (define (visit [source : Symbol] [item : Symbol] [message : Any])
    (each-item source item (known-mark item 1 2 message)))
  (list (register-ids 'blocks #f #t) (register-ids 'notes #t #t)
        (register-ids 'pictures #f #f) (register-ids 'tables #f #f)
        (register-marks)
        (visit 'pictures 'picture-mark '(literal "an illustration must reference the start of a body cluster"))
        (visit 'tables 'table-mark '(literal "a table must reference the start of a body cluster"))
        (visit 'notes 'current-note reason)))

(: reference-locals (-> Node (Listof Any)))
(define (reference-locals model)
  (define-values (heading note) (block-predicates model))
  (define (need-page [condition : Any] [reason : String])
    (define check (page-when (conjunction `(app ,#'base:not grid) condition)
                             `(app (local bad-field) line (literal ,reason))))
    `(() (,#'base:begin ,check (app ,#'base:values))))
  (list (need-page `(app ,#'base:ormap ,heading blocks) "a block heading needs a page grid")
        `((ends) (app ,#'base:ormap ,note blocks))
        (need-page 'ends "an endnote needs a page grid")
        `(() (,#'base:begin (signature (:-internal seen (HashTable String Boolean))) (app ,#'base:values)))
        `((seen) (app ,#'base:make-hash))
        `(() (,#'base:begin (signature (:-internal anchors (HashTable (Pairof String Natural) Boolean))) (app ,#'base:values)))
        `((anchors) (app ,#'base:make-hash))))

(: document-arrays (-> Node Any))
(define (document-arrays model)
  (define input
    `(,#'base:if (app ,#'base:eq? name (literal blocks))
       (app (local require-field) request name)
       (app ,#'base:hash-ref request name (,#'base:#%plain-lambda () (datum ())))))
  (define items
    `(,#'base:#%plain-lambda (name)
      (app (local measured-field) line (app ,#'base:format (literal "invalid ~a") name)
           (,#'base:#%plain-lambda () (app (local want-array) (app ,#'base:symbol->string name) ,input)))))
  (define block `(app (local parse-block) value (app ,#'base:symbol->string mode) measure line check-style))
  (define body `(app ,#'base:cons (,#'base:let-values () ,block) reversed))
  (define parsed (fold-items '(app items (literal blocks)) 'value '(reversed) (list #'base:null) body #:list? #t))
  (define note '(app (local parse-note) item grid line check-style))
  (define collect `(app ,#'base:cons (,#'base:let-values () ,note) accumulated))
  (define notes (fold-items '(app items (literal notes)) 'item '(accumulated) (list #'base:null) collect #:list? #t))
  (define-values (_type make-document _test)
    (request-record model 'measured-document #f '(grid blocks notes pictures tables) model-path))
  (define (validate [text : Any]) `(app check-tabs (app (local validate-paragraph) ,text)))
  (define note-text `(app ,#'unsafe-struct-ref ,(note-member 'checked-note 0) (literal 1)))
  `(,#'base:letrec-values
    ((() (,#'base:begin (signature (:-internal items (Symbol -> (Listof Json)))) (app ,#'base:values)))
      ((items) ,items)
      ((blocks) (app ,#'base:reverse ,parsed))
      ((notes) (app ,#'base:reverse ,notes))
      ((pictures) ,(paged-items 'illustrations 'parse-picture "an illustration requires a page" "invalid illustration"))
      ((tables) ,(paged-items 'tables 'parse-table "a table requires a page" "invalid table"))
      ,@(reference-locals model))
    ,@(reference-steps)
    ,(each-item 'blocks 'checked-block (validate (note-member 'checked-block 1)))
    ,(each-item 'notes 'checked-note (validate note-text))
    (app ,make-document grid blocks notes pictures tables)))

;;; Retain the order of the closed-object check, mode lookup, exclusive presence test and width selection.
(: document-fields (-> Node Any))
(define (document-fields model)
  (define (field [reason : Any] [read : Any])
    `(app (local measured-field) line ,reason (,#'base:#%plain-lambda () ,read)))
  (define (present [key : Symbol]) `(app ,#'base:hash-has-key? request (literal ,key)))
  (define known
    (field '(literal "unexpected document field")
           '(app (local closed!) (literal "document") request
                 (datum (writing_mode page line_extent blocks notes illustrations tables)))))
  (define direction
    (field `(,#'base:if (app ,#'base:string? (app (local field) request (literal writing_mode)))
              (literal "invalid writing_mode") (literal "writing_mode must be a string"))
           '(app (local want-enum) (literal "writing_mode")
                 (app (local require-field) request (literal writing_mode)) (local writing-modes))))
  (define error '(literal "expected a page grid or a line extent"))
  (define exclusive
    (page-when `(app ,#'base:equal? ,(present 'page) ,(present 'line_extent))
               (field error `(app (local fail-input) ,error))))
  (define page `(,#'base:if ,(present 'page) (app (local parse-page) request mode line) (literal #f)))
  (define extent
    (field '(literal "invalid line_extent")
           '(app (local want-positive) (literal "line_extent") (app (local require-field) request (literal line_extent)))))
  (define reading
    `(,#'base:let-values (((grid) ,page))
       (,#'base:let-values (((measure) (,#'base:if grid (app ,#'unsafe-struct-ref grid (literal 2)) ,extent)))
         ,(document-arrays model))))
  (side-effect known `(,#'base:let-values (((mode) ,direction)) ,(side-effect exclusive reading))))

;;; Expansion preserves a direct four-argument entry and three optional-argument adapters.
(: document-reader (-> Node Void))
(define (document-reader model)
  (define implementation
    `(,#'base:#%plain-lambda (body number style tabs)
      (,#'base:let-values (((request) body))
       (,#'base:let-values (((line) (,#'base:if (literal #f) (literal #f) number)))
        (,#'base:let-values (((check-style) (,#'base:if (literal #f) ,#'base:void style)))
         (,#'base:let-values (((check-tabs) (,#'base:if (literal #f) ,#'base:void tabs)))
          (,#'base:let-values () ,(document-fields model))))))))
  (check model model-path (cdr (definition model 'parse-document))
         `(,#'base:let-values (((read) ,implementation))
           (,#'base:case-lambda
            ((a) (app read a (literal #f) ,#'base:void ,#'base:void))
            ((b n f g) (app read b n f g))
            ((c l k) (app read c l k ,#'base:void))
            ((d i) (app read d i ,#'base:void ,#'base:void))))))

;;; Resolve each compact field access through the page structure that supplied the constructor.
(: page-geometry (-> Node Operands Void))
(define (page-geometry root limits)
  (define model (expanded model-path))
  (formatting model model-path 'fail-input)
  (page-members model)
  (page-values model)
  (document-reader model)
  (document-block-reader model)
  (document-note-reader model)
  (picture-input model)
  (table-input model)
  (cluster-reader model)
  (construct-readers model)
  (break-and-stop-readers model)
  (tab-reader)
  (refusal-reader)
  (math-reader)
  (style-reader)
  (parallel-area-reader model)
  (page-heading-pairs)
  (define-values (_grid make-grid _grid?)
    (request-record model 'page-grid #f
                    '(width height measure mode em lines columns line-step column-step orphans widows band labels)
                    model-path))
  (check model model-path (cdr (definition model 'page-labels)) (requested-labels))
  (check model model-path (cdr (definition model 'parse-page)) (page-reader make-grid) limits)
  (unless (= (hash-ref limits 'page-width) (hash-ref limits 'page-height)) (reject 'page-axes))
  (check model model-path (cdr (definition model 'recorded-page))
         `(,#'base:#%plain-lambda (request)
            (,#'base:if (app ,#'base:hash-has-key? request (literal page))
              (app (local parse-page) request
                   (app (local want-enum) (literal "writing_mode")
                        (app (local require-field) request (literal writing_mode)) (local writing-modes))
                   (literal #f))
              (literal #f))))
  (check root protocol-path (cdr (definition root 'result-geometry))
         `(,#'base:#%plain-lambda (grid)
            (,#'base:if grid
              (app ,#'base:hasheq (literal width) (app ,#'unsafe-struct-ref grid (literal 0))
                   (literal height) (app ,#'unsafe-struct-ref grid (literal 1))
                   (literal line_extent) (app ,#'unsafe-struct-ref grid (literal 2)))
              (literal null)))))

;;; The same grid and row list must reach the request check and both layout alternatives.
(: document-geometry (-> Any))
(define (document-geometry)
  (define within 'column-limit)
  (define fits
    `(,#'base:let-values (((absent) (app ,#'base:not layout)))
       (,#'base:if absent absent ,(all-items 'lines 'row within #:paired? #t))))
  (define equal `(app ,#'base:equal? grid (app (local result-geometry) layout)))
  (define test
    `(,#'base:let-values (((layout) (app (external ,model-path recorded-page) request)))
       ,(conjunction equal fits)))
  (handled #'base:exn:fail? '(literal #t) test))

;;; Empty spreads select a continuous result only under a null grid.
(: document-rows (-> Any))
(define (document-rows)
  (define id (result-field 'block_id '(local recorded-text?)))
  (define message (result-fields id (result-field 'diagnostic '(local recorded-diagnostic))))
  (define line (result-fields id (result-field 'line '(local recorded-line))))
  (define continuous (conjunction 'empty-spreads `(app ,#'base:andmap ,line lines)))
  (define grid-check
    (apply result-fields
           (for/list : (Listof Any) ([key (in-list '(width height line_extent))])
             (result-field key '(local recorded-positive)))))
  (define rows
    `(,#'base:if (app ,#'base:eq? grid (literal null))
       (,#'base:let-values () ,continuous)
       (,#'base:let-values ()
         (app (local check-record) (app ,grid-check grid))
         (app (local record-spreads) spreads lines)
         (app (local record-rows) lines)
         (literal #t))))
  (define fields
    `(,#'base:let-values (((grid) (app (local result-value) value (literal grid))))
       (,#'base:let-values (((lines) (app (local result-array) value (literal lines))))
        (,#'base:let-values (((spreads) (app (local result-array) value (literal spreads))))
         (,#'base:let-values (((message) ,message))
           (app (local check-record)
                (app (app (local recorded-items) message) (app (local result-value) value (literal diagnostics))))
           (app (local check-record) ,(document-geometry))
           ,rows)))))
  `(,#'base:let-values () ,(side-effect '(app (local result-count) value (literal 4)) fields)))

;;; Match both document outcomes under the exception handler reached by the document version.
(: result-refusal (-> Node Operands Void))
(define (result-refusal root limits)
  (define-values (_descriptor make-error bad?) (request-record root 'bad-record #'base:struct:exn:fail '()))
  (result-access root make-error)
  (page-geometry root limits)
  (result-objects root limits)
  (define-values (_part make-part _part?) (request-record root 'note-part #f '(id mark end at next side)))
  (check root protocol-path (cdr (definition root 'record-note)) (note-expression make-part) limits)
  (check root protocol-path (cdr (definition root 'record-rows)) (object-fold))
  (check root protocol-path (cdr (definition root 'record-columns)) (column-fold))
  (check root protocol-path (cdr (definition root 'record-spreads)) (spread-fold) limits)
  (define detail
    (side-effect '(app (local result-count) value (literal 3))
                 (side-effect '(app (local result-label) value) (refusal-codes))))
  (check root protocol-path (cdr (definition root 'document-refusal?))
         `(,#'base:#%plain-lambda (value) ,detail) limits)
  (define response
    `(,#'base:if (app ,#'base:hash-has-key? (app (local result-object) value) (literal refusal))
       (,#'base:let-values ()
        (app (local result-count) value (literal 1))
        (app (local document-refusal?) (app (local result-value) value (literal refusal))))
       ,(document-rows)))
  (check root protocol-path (cdr (definition root 'suite-document?))
         `(,#'base:#%plain-lambda (request value) ,(handled bad? '(literal #f) response)) limits))

(: header-error (-> String Any))
(define (header-error message)
  `(,#'base:let-values () (app (local fail) (literal ,(string-append "line ~a: " message)) number)))

(: require-header (-> Any String Any))
(define (require-header test message)
  `(,#'base:if ,test (app ,#'base:void) ,(header-error message)))

;;; Every key must match one of the six symbols, independent of the order of the hash keys.
(: closed-header (-> Any))
(define (closed-header)
  (define allowed
    (foldr (lambda ([field : Symbol] [tail : Any])
             `(,#'base:if (app ,#'base:equal? key (literal ,field)) (literal #t) ,tail))
           (ann `(app ,#'base:equal? key (literal rules)) Any) '(protocol spec id request expected)))
  (define visit
    `(,#'base:let-values ()
       (,#'base:let-values ()
        (,#'base:let-values (((key) name))
         (,#'base:if ,allowed (,#'base:let-values () (app ,#'base:void))
           ,(header-error "unexpected envelope field"))))
       (app ,#'base:values)))
  (define advance?
    `(,#'base:begin
       (,#'base:if ,loop-ready (app ,#'base:not (literal #f)) (literal #f)) (literal #t)))
  (define loop
    `(,#'base:#%plain-lambda (remaining)
       (,#'base:if (app ,#'base:pair? remaining)
        (,#'base:let-values (((name) (app ,#'unsafe-car remaining)))
         (,#'base:let-values (((rest) (app ,#'unsafe-cdr remaining)))
          (,#'base:if ,loop-ready
           (,#'base:let-values ()
            (,#'base:let-values ((() (,#'base:let-values ((() ,visit)) (app ,#'base:values))))
             (,#'base:if ,advance? (app loop rest) (app ,#'base:values))))
           (app ,#'base:values))))
        (app ,#'base:values))))
  `(,#'base:begin
     (,#'base:let-values ()
      (,#'base:let-values (((items) (app ,#'base:hash-keys envelope)))
       ,check-sequence
       (app (,#'base:letrec-values (((loop) ,loop)) loop) items)))
     (app ,#'base:void)))

(: suite-routing (-> Node Node Any))
(define (suite-routing wire document)
  (define paired
    `(presence (app ,#'base:equal? expected? (app ,#'base:hash-has-key? envelope (literal rules)))
               ,(header-error "expected and rules must occur together")))
  (define rules
    (require-header `(app (local suite-rules?) (app ,#'base:hash-ref envelope (literal rules)))
                    "invalid suite rules"))
  (define recorded
    (require-header `(,#'base:if document? (app (local suite-document?) body expected)
                         (app (local suite-response?) expected))
                    "invalid expected response"))
  (define answer
    `(,#'base:let-values (((expected) (app ,#'base:hash-ref envelope (literal expected)))) ,recorded))
  `(,#'base:let-values (((expected?) (app ,#'base:hash-has-key? envelope (literal expected))))
    ,paired
    (,#'base:if expected? (,#'base:let-values () ,(side-effect rules answer)) (app ,#'base:void))
    (,#'base:if document? (app ,document id body number) (app ,wire id body number))))

(: header-fields (-> Node Any Any))
(define (header-fields missing? rest)
  (define object `(app (external ,json-path json-object?) envelope))
  (define version
    `(,#'base:let-values (((known) document?))
       (,#'base:if known known (app ,#'base:equal? version (local protocol)))))
  (define spec `(app ,#'base:equal? (app (local member*) envelope (literal spec)) (local specification)))
  (define id
    `(,#'base:if (app ,#'base:string? id)
       (app ,#'base:positive? (app ,#'unsafe-string-length id)) (literal #f)))
  (define body
    `(,#'base:if (app ,missing? body) ,(header-error "request is required") (app ,#'base:void)))
  (define valid
    (require-header `(app (external ,json-path json-object?) body) "request must be an object"))
  (define payload
    `(,#'base:let-values (((body) (app (local member*) envelope (literal request))))
       ,(side-effect body (side-effect valid (side-effect (closed-header) rest)))))
  (define identified
    `(,#'base:let-values (((id) (app (local member*) envelope (literal id))))
       ,(side-effect (require-header id "id must be a non-empty string") payload)))
  (define supported
    (side-effect (require-header version "unsupported protocol")
                 (side-effect (require-header spec "unsupported specification") identified)))
  (side-effect (require-header object "message must be an object")
               `(,#'base:let-values (((version) (app (local member*) envelope (literal protocol))))
                  (,#'base:let-values (((document?) (app ,#'base:equal? version (local document-protocol))))
                   ,supported))))

;;; The expansion of a string loop visits the scalar at each position.
(: quoted-output (-> Any))
(define (quoted-output)
  (define quote-byte `(app ,#'base:write-char (literal #\") out))
  (define prefix `(,#'base:if (app ,#'unsafe-fx< code (literal 16)) (literal "\\u000") (literal "\\u00")))
  (define hex
    `(,#'base:let-values (((code) (app ,#'base:char->integer character)))
       (app ,#'base:display ,prefix out)
       (app ,#'base:display (app ,#'base:number->string code (literal 16)) out)))
  (define other
    `(,#'base:let-values ()
      (,#'base:if (app ,#'base:char<? character (literal #\space)) ,hex (app ,#'base:write-char character out))))
  (define dispatch
    (for/fold ([rest : Any other]) ([key (in-list '(#\tab #\return #\newline #\page #\backspace #\\ #\"))]
                                   [bytes (in-list '("\\t" "\\r" "\\n" "\\f" "\\b" "\\\\" "\\\""))])
      (selection key `(app ,#'base:display (literal ,bytes) out) rest)))
  (define emit `(,#'base:let-values (((tag) character)) ,dispatch))
  (define none `(app ,#'base:values))
  (define action `(,#'base:let-values () (,#'base:let-values () ,emit) ,none))
  (define step `(,#'base:let-values ((() ,action)) ,none))
  (define recur `(app walk (app ,#'unsafe-fx+ (literal 1) pos)))
  (define advance
    `(,#'base:let-values ()
      (,#'base:let-values ((() ,step)) (,#'base:if ,(loop-next #f) ,recur ,none))))
  (define visit
    `(,#'base:let-values (((character) (app ,#'base:string-ref vector pos)))
       (,#'base:if ,loop-ready ,advance ,none)))
  (define walk `(,#'base:#%plain-lambda (pos) (,#'base:if (app ,#'unsafe-fx< pos count) ,visit ,none)))
  (define source
    `(,#'base:let-values (((text) value))
      ,(sequence-guard 'check-string 'text)
      (app ,#'base:values text (app ,#'unsafe-string-length text))))
  `(,#'base:#%plain-lambda (value out)
     ,quote-byte
     (,#'base:begin
      (,#'base:let-values ()
        (,#'base:let-values (((vector count) ,source))
          (app ,#'base:void)
          (app (,#'base:letrec-values (((walk) ,walk)) walk) (literal 0))))
      (app ,#'base:void))
     ,quote-byte))

(: sorted-keys (-> Any))
(define (sorted-keys)
  (define lists (path->string (collection-file-path "list.rkt" "racket" "private")))
  (define proc `(external ,lists ,(string->unreadable-symbol "sort7.1")))
  (define known `(app ,#'base:variable-reference-constant? (,#'base:#%variable-reference ,proc)))
  `(,#'base:let-values (((keys) (app ,#'base:hash-keys value)))
    (,#'base:let-values (((before) ,#'base:symbol<?))
      (,#'base:if ,known (app (external ,lists ,(string->unreadable-symbol "sort.1")) (literal #f) (literal #f) keys before)
                         (app ,proc keys before)))))

(: output-items (-> Char Char Any Symbol Any * Any))
(define (output-items left right sequence item . fields)
  (define index (gensym 'index))
  (define comma
    `(,#'base:if (app ,#'base:zero? ,index) (app ,#'base:void)
       (,#'base:let-values () (app ,#'base:write-char (literal #\,) out))))
  (define emit `(,#'base:let-values () ,comma ,@fields))
  (define steps (fold-items sequence item '() '() `(app ,#'base:values) #:index index #:before (list emit)))
  `(,#'base:let-values ()
    (app ,#'base:write-char (literal ,left) out)
    (,#'base:begin (,#'base:let-values () ,steps) (app ,#'base:void))
    (app ,#'base:write-char (literal ,right) out)))

(: json-output (-> Node Void))
(define (json-output root)
  (check root json-path (cdr (definition root 'write-string)) (quoted-output))
  (define array (output-items #\[ #\] 'value 'item '(app (local write-json) item out)))
  (define object
    (output-items #\{ #\} (sorted-keys) 'key
                  `(app (local write-string) (app ,#'base:symbol->string key) out)
                  `(app ,#'base:write-char (literal #\:) out)
                  `(app (local write-json) (app ,#'base:hash-ref value key) out)))
  (define (literal [key : (U Boolean Symbol)] [bytes : String] [other : Any])
    `(,#'base:if (app ,#'base:eq? value (literal ,key))
       (,#'base:let-values () (app ,#'base:display (literal ,bytes) out))
       ,other))
  (define compound `(,#'base:if (app ,#'base:list? value) ,array ,object))
  (define atoms (literal #t "true" (literal #f "false" (literal 'null "null" compound))))
  (check root json-path (cdr (definition root 'write-json))
         `(,#'base:#%plain-lambda (value out)
            (,#'base:if (app ,#'base:string? value)
             (,#'base:let-values () (app (local write-string) value out))
             (,#'base:if (app ,#'base:integer? value)
              (,#'base:let-values () (app ,#'base:display value out))
              ,atoms)))))

(: envelope-reader (-> Node Node Operands Void))
(define (envelope-reader root json limits)
  (json-output json)
  (check json json-path (cdr (definition json 'json-object?))
         `(,#'base:#%plain-lambda (value) (app ,#'base:hash? value)))
  (define-values (request _ctor _test) (request-record root 'request #f '(id body)))
  (define-values (wire make-wire _wire?) (request-record root 'wire-request request '(number)))
  (define-values (_doc make-document document?) (request-record root 'document-request wire '()))
  (document-dispatch root document? _wire?)
  (define-values (_none missing missing?) (request-record root 'missing #f '()))
  (check root protocol-path (cdr (definition root 'absent)) `(app ,missing))
  (check root protocol-path (cdr (definition root 'member*))
         `(,#'base:#%plain-lambda (object name)
            (app ,#'base:hash-ref object name (,#'base:#%plain-lambda () (local absent)))))
  (check root protocol-path (cdr (definition root 'protocol)) '(literal "jlreq.conformance/1"))
  (check root protocol-path (cdr (definition root 'document-protocol)) '(literal "jlreq.conformance/2"))
  (check root protocol-path (cdr (definition root 'specification)) '(literal "jlreq-2020-08-11+unicode-17.0.0"))
  (suite-labels root)
  (result-predicates root missing?)
  (result-placements root)
  (result-paragraph root limits)
  (result-refusal root limits)
  (define checks (header-fields missing? (suite-routing make-wire make-document)))
  (check root protocol-path (cdr (definition root 'envelope->request))
         `(,#'base:let-values
           (((read)
             (,#'base:#%plain-lambda (input index)
              (,#'base:let-values (((envelope) input))
               (,#'base:let-values (((number) (,#'base:if (literal #f) (literal 1) index)))
                (,#'base:let-values () ,checks))))))
           (,#'base:case-lambda
            ((x) (app read x (literal 1)))
            ((value line) (app read value line))))
         limits))

(: dispatch (-> Node Void))
(define (dispatch root)
  (formatting root protocol-path)
  (check root protocol-path (cdr (definition root 'write-response))
         `(,#'base:#%plain-lambda (envelope out)
            (app (external ,json-path write-json) envelope out)
            (app ,#'base:write-char (literal #\newline) out)))
  (check root protocol-path (cdr (definition root 'line->request))
         `(,#'base:let-values
            (((submit)
              (,#'base:#%plain-lambda (payload full index)
               (,#'base:let-values (((line) payload))
                (,#'base:let-values (((limited) (,#'base:if (literal #f) (literal #f) full)))
                 (,#'base:let-values (((number) (,#'base:if (literal #f) (literal 1) index)))
                  (,#'base:let-values ()
                   (,#'base:if (app (external ,json-path json-blank?) line)
                    (,#'base:let-values () (literal #f))
                    (,#'base:if limited
                     (,#'base:let-values ()
                      (app (local fail) (literal "input exceeds the 200000 message limit")))
                     (,#'base:let-values ()
                      (app (local envelope->request)
                           (app (external ,json-path parse-json) line number) number)))))))))))
            (,#'base:case-lambda
             ((x) (app submit x (literal #f) (literal 1)))
             ((text maxed at) (app submit text maxed at))
             ((y limit) (app submit y limit (literal 1)))))))

(: service (-> Node Void))
(define (service root)
  (check root main-path (cdr (definition root 'serve))
         `(,#'base:#%plain-lambda ()
            (,#'base:let-values (((in) (app ,#'base:current-input-port)))
             (,#'base:let-values (((out) (app ,#'base:current-output-port)))
              (app (,#'base:letrec-values
                    (((loop)
                      (,#'base:#%plain-lambda (number total messages)
                       (,#'base:let-values (((line consumed) (app (local read-record) in total)))
                        (,#'base:if line
                         (,#'base:let-values ()
                          (,#'base:let-values
                           (((one) (app (external ,protocol-path line->request)
                                        (app (local decode-line) line number)
                                        (app ,#'base:= messages (literal 200000)) number)))
                           (,#'base:if one
                            (,#'base:let-values ()
                             (app (external ,protocol-path write-response)
                                  (app (external ,protocol-path answer) one) out)
                             (app ,#'base:flush-output out))
                            (app ,#'base:void))
                           (app loop (app ,#'base:add1 number) consumed
                                (,#'base:if one (app ,#'base:add1 messages) messages))))
                         (app ,#'base:void)))))) loop)
                   (literal 1) (literal 0) (literal 0)))))))

(define handling (path->string (collection-file-path "more-scheme.rkt" "racket" "private")))
(define printing (path->string (collection-file-path "modbeg.rkt" "racket" "private")))

;;; Check the expanded exception handler and the thunk that always runs under it.
(: handled (-> Any Any Any Any * Any))
(define (handled predicate on-error body . tail)
  (apply handled-by predicate (gensym 'raised) on-error body tail))

(: handled-by (-> Any Symbol Any Any Any * Any))
(define (handled-by predicate raised on-error body . tail)
  (define pred (gensym 'predicate))
  (define handler (gensym 'handler))
  (define mark (gensym 'mark))
  (define error (gensym 'error))
  `(,#'base:let-values
     (((,pred) ,predicate) ((,handler) (,#'base:#%plain-lambda (,raised) ,on-error)))
     (,#'base:let-values
      (((,mark) (app ,#'base:continuation-mark-set-first (literal #f) ,#'break-enabled-key)))
      (app (external ,handling call-handled-body) ,mark
           (,#'base:#%plain-lambda (,error)
            (app (external ,handling select-handler/no-breaks) ,error ,mark
                 (app ,#'base:list (app ,#'base:cons ,pred ,handler))))
           (,#'base:#%plain-lambda () (,#'base:let-values () ,body ,@tail))))))

(: decode (-> Node Void))
(define (decode root)
  (check root main-path (cdr (definition root 'decode-line))
         `(,#'base:#%plain-lambda (line number)
            ,(handled #'base:exn:fail:contract?
                      `(app (local die) (app ,#'base:format (literal "line ~a: input is not UTF-8") number))
                      `(app ,#'base:bytes->string/utf-8 line (literal #f))))))

(: entry-actions (-> Node (Listof Node)))
(define (entry-actions root)
  (define bodies
    (for/list : (Listof Node) ([form (in-list (cdr (nodes (last (nodes root)))))]
                                #:when (match (nodes form)
                                         [(list head name _ _)
                                          (and (builtin? head #'base:module*) (eq? 'main (syntax-e name)))]
                                         [_ #f]))
      (last (nodes form))))
  (match bodies
    [(list body)
     (filter (lambda ([item : Node])
               (match (nodes item) [(cons head _) (application? head)] [_ #f]))
             (cdr (nodes body)))]
    [_ (reject 'main)]))

(: top-level (-> Any Any))
(define (top-level body)
  `(app ,#'base:call-with-values (,#'base:#%plain-lambda () ,body) (external ,printing print-values)))

(: entry (-> Node Void))
(define (entry root)
  (match (entry-actions root)
    [(list tables run flush done)
     (define startup
       (handled #'base:exn:fail?
                `(app (local die)
                    (app ,#'base:format (literal "specification tables: ~a") (app ,#'base:exn-message raised)))
                '(app (external "engines/racket/tables.rkt" self-check))))
     (define wrapper
       (handled #'base:exn:fail? `(app (local die) (app ,#'base:exn-message raised))
                '(app (local serve))))
     (check root main-path tables (top-level startup))
     (check root main-path run (top-level wrapper))
     (check root main-path flush (top-level `(app ,#'base:flush-output)))
     (check root main-path done `(app ,#'base:void))]
    [_ (reject 'actions)]))

(: error-exit (-> Node Void))
(define (error-exit root)
  (check root main-path (cdr (definition root 'die))
         `(,#'base:#%plain-lambda (message)
            (app ,#'base:eprintf (literal "jlreq: ~a\n") message)
            (app ,#'base:exit (literal 2)))))

(: framing (-> Node Void))
(define (framing root)
  (define limits : Operands (make-hasheq))
  (check root main-path (cdr (definition root 'read-record))
         `(,#'base:#%plain-lambda (in total)
            (,#'base:let-values (((out) (app ,#'base:open-output-bytes)))
             (app (,#'base:letrec-values
                   (((loop)
                     (,#'base:#%plain-lambda (size used)
                      (,#'base:let-values (((byte) (app ,#'base:read-byte in)))
                       (,#'base:if (app ,#'base:eof-object? byte)
                        (,#'base:let-values ()
                         (app ,#'base:values
                              (,#'base:if (app ,#'base:positive? size)
                               (app ,#'base:get-output-bytes out) (literal #f)) used))
                        (,#'base:if (app ,#'base:= used (natural total))
                         (,#'base:let-values ()
                          (app (local die) (literal "input exceeds the 268435456 byte total limit")))
                         (,#'base:if (app ,#'unsafe-fx= byte (natural delimiter))
                          (,#'base:let-values ()
                           (app ,#'base:values (app ,#'base:get-output-bytes out) (app ,#'base:add1 used)))
                          (,#'base:if (app ,#'base:= size (natural limit))
                           (,#'base:let-values ()
                            (app (local die) (literal "input message exceeds the 1048576 byte line limit")))
                           (,#'base:let-values ()
                            (app ,#'base:write-byte byte out)
                            (app loop (app ,#'base:add1 size) (app ,#'base:add1 used)))))))))))
                   loop)
                  (literal 0) total)))
         limits)
  (printf "byte-loop\t~a\t~a\t~a\n"
          (hash-ref limits 'total) (hash-ref limits 'delimiter) (hash-ref limits 'limit)))

(: hex-alphabet (-> Node (List Natural Natural Natural)))
(define (hex-alphabet root)
  (define limits : Operands (make-hasheq))
  (: interval (-> Char Symbol Any Any))
  (define (interval first last otherwise)
    (define delta
      `(app ,#'unsafe-fx- (app ,#'base:char->integer character) (app ,#'base:char->integer (literal ,first))))
    `(,#'base:if (app ,#'base:char<=? (literal ,first) character (scalar ,last))
       (,#'base:let-values () ,(if (char=? first #\0) delta `(app ,#'base:+ (literal 10) ,delta)))
       ,otherwise))
  (define invalid `(,#'base:let-values () (app (local fail) (literal "a Unicode escape needs four hexadecimal digits"))))
  (check root json-path (cdr (definition root 'hex-digit))
         `(,#'base:#%plain-lambda (character)
            ,(interval #\0 'decimal (interval #\A 'upper (interval #\a 'lower invalid))))
         limits)
  (check root json-path (cdr (definition root 'hex4))
         `(,#'base:#%plain-lambda (text start)
            (,#'base:let-values (((end) (app ,#'base:+ start (literal 4))))
             (,#'base:if (app ,#'base:> end (app ,#'unsafe-string-length text))
              (,#'base:let-values ()
               (app (local fail) (literal "an incomplete Unicode escape appears at byte ~a") start))
              (app ,#'base:void))
             (app (,#'base:letrec-values
                   (((loop)
                     (,#'base:#%plain-lambda (at value)
                      (,#'base:if (app ,#'base:= at end) value
                       (app loop (app ,#'base:add1 at)
                         (app ,#'base:+ (app ,#'base:* (literal 16) value)
                          (app (local hex-digit) (app ,#'base:string-ref text at))))))))
                   loop)
                  start (literal 0)))))
  (list (hash-ref limits 'decimal) (hash-ref limits 'upper) (hash-ref limits 'lower)))

(: side-effect (-> Any Any Any))
(define (side-effect action body)
  `(,#'base:let-values ((() (,#'base:begin ,action (app ,#'base:values)))) ,body))

(: selection (-> (U Symbol Char) Any Any Any))
(define (selection key body rest)
  `(,#'base:if (app ,#'base:equal? tag (literal ,key)) (,#'base:let-values () ,body) ,rest))

(: escape-branch (-> Any))
(define (escape-branch)
  (define next-unit
    `(,#'base:if
       (,#'base:if (app ,#'base:<= (app ,#'base:+ next (literal 6)) (app ,#'unsafe-string-length text))
        (,#'base:if (app ,#'base:char=? (app ,#'base:string-ref text next) (literal #\\))
         (app ,#'base:char=? (app ,#'base:string-ref text (app ,#'base:add1 next)) (literal #\u))
         (literal #f))
        (literal #f))
       (app ,#'base:void)
       (,#'base:let-values ()
        (app (local fail) (literal "a high surrogate at byte ~a has no low surrogate") at))))
  (define paired
    `(,#'base:let-values (((second) (app (local hex4) text (app ,#'base:+ next (literal 2)))))
       (,#'base:if (app ,#'base:<= (literal 56320) second (literal 57343))
        (app ,#'base:void)
        (,#'base:let-values ()
         (app (local fail) (literal "a high surrogate at byte ~a has an invalid low surrogate") at)))
       (app ,#'base:values
        (app ,#'base:integer->char
         (app ,#'base:+ (literal 65536)
          (app ,#'base:* (app ,#'base:- first (literal 55296)) (literal 1024))
          (app ,#'base:- second (literal 56320))))
        (app ,#'base:+ next (literal 6)))))
  `(,#'base:let-values (((first) (app (local hex4) text (app ,#'unsafe-fx+ at (literal 1)))))
     (,#'base:let-values (((next) (app ,#'unsafe-fx+ at (literal 5))))
      (,#'base:if (app ,#'base:<= (literal 55296) first (literal 56319))
       (,#'base:let-values () ,(side-effect next-unit paired))
       (,#'base:if (app ,#'base:<= (literal 56320) first (literal 57343))
        (,#'base:let-values () (app (local fail) (literal "an unpaired low surrogate appears at byte ~a") at))
        (,#'base:let-values () (app ,#'base:values (app ,#'base:integer->char first) next)))))))

(: escaped (-> Node Void))
(define (escaped root)
  (define cases
    (for/fold ([rest : Any (selection #\u (escape-branch)
                            `(,#'base:let-values ()
                              (app (local fail) (literal "an invalid JSON escape appears at byte ~a") at)))])
              ([key (in-list '(#\t #\r #\n #\f #\b #\/ #\\ #\"))]
               [output (in-list '(#\tab #\return #\newline #\page #\backspace #\/ #\\ #\"))])
      (selection key `(app ,#'base:values (literal ,output) (app ,#'unsafe-fx+ at (literal 1))) rest)))
  (check root json-path (cdr (definition root 'escaped-character))
         `(,#'base:#%plain-lambda (text at)
            (,#'base:if (app ,#'base:>= at (app ,#'unsafe-string-length text))
             (,#'base:let-values () (app (local fail) (literal "a JSON string ends in a backslash")))
             (app ,#'base:void))
            (,#'base:let-values (((tag) (app ,#'base:string-ref text at))) ,cases))))

(: strings (-> Node Void))
(define (strings root)
  (define bounds
    `(,#'base:if (app ,#'base:>= at (app ,#'unsafe-string-length text))
       (,#'base:let-values () (app (local fail) (literal "an unterminated JSON string starts at byte ~a") start))
       (app ,#'base:void)))
  (define character
    `(,#'base:let-values (((ch) (app ,#'base:string-ref text at)))
       (,#'base:if (app ,#'base:char=? ch (literal #\"))
        (,#'base:let-values ()
         (app ,#'base:values (app ,#'base:list->string (app ,#'base:reverse chars))
          (app ,#'unsafe-fx+ at (literal 1))))
        (,#'base:if (app ,#'base:char=? ch (literal #\\))
         (,#'base:let-values ()
          (,#'base:let-values (((decoded next) (app (local escaped-character) text (app ,#'unsafe-fx+ at (literal 1)))))
           (app loop next (app ,#'base:cons decoded chars))))
         (,#'base:if (app ,#'base:char<? ch (literal #\space))
          (,#'base:let-values ()
           (app (local fail) (literal "an unescaped control character appears at byte ~a") at))
          (,#'base:let-values ()
           (app loop (app ,#'unsafe-fx+ at (literal 1)) (app ,#'base:cons ch chars))))))))
  (check root json-path (cdr (definition root 'parse-string))
         `(,#'base:#%plain-lambda (text start)
            (,#'base:if (,#'base:if (app ,#'base:< start (app ,#'unsafe-string-length text))
                         (app ,#'base:char=? (app ,#'base:string-ref text start) (literal #\"))
                         (literal #f))
             (app ,#'base:void)
             (,#'base:let-values () (app (local fail) (literal "a JSON string was expected at byte ~a") start)))
            (app (,#'base:letrec-values
                  (((loop) (,#'base:#%plain-lambda (at chars) ,(side-effect bounds character)))) loop)
                 (app ,#'unsafe-fx+ start (literal 1)) (literal ())))))

;;; Read the flag by its binding and check the diagnostic associated with it.
(: json-guard (-> Node Node (Values Natural Any)))
(define (json-guard root form)
  (: diagnose (-> Symbol String Any))
  (define (diagnose condition message)
    `(,#'base:if (app (local ,condition))
       (,#'base:let-values () (app (local fail) (literal ,message) number))
       (app ,#'base:void)))
  (match (nodes form)
    [(list _ (app nodes (list _ test)) _ _)
     (cond
       [(builtin? test (car (definition root 'repeated-name?)))
        (values 1 (diagnose 'repeated-name? "line ~a: object key appears more than once"))]
       [(builtin? test (car (definition root 'outside-integers?)))
        (values 2 (diagnose 'outside-integers? "line ~a: expected a protocol integer"))]
       [else (reject 'json-flag)])]
    [_ (reject 'json-guard)]))

;;; Keep syntax errors ahead of the two checks on complete texts.
(: json-parser (-> Node Operands Void))
(define (json-parser root limits)
  (define read-value
    `(,#'base:let-values (((value next) (app (local parse-value) text (literal 0) (literal 0))))
       (,#'base:if (app ,#'base:= (app (local skip-whitespace) text next) (app ,#'base:string-length text))
        (app ,#'base:void)
        (,#'base:let-values () (app (local fail) (literal "trailing text"))))
       value))
  (define parse (handled #'base:exn:fail? '(app (local fail) (literal "line ~a: invalid JSON") number) read-value))
  (define context
    `(,#'base:with-continuation-mark ,#'parameterization-key
       (app ,#'extend-parameterization (app ,#'base:continuation-mark-set-first (literal #f) ,#'parameterization-key)
        (local repeated-name?) (literal #f) (local outside-integers?) (literal #f))
       (,#'base:let-values ()
        (,#'base:let-values (((result) ,parse))
         (json-guard first)
         (json-guard second)
         result))))
  (check root json-path (cdr (definition root 'parse-json))
         `(,#'base:let-values
            (((read)
              (,#'base:#%plain-lambda (source index)
               (,#'base:let-values (((text) source))
                (,#'base:let-values (((number) (,#'base:if (literal #f) (literal 1) index)))
                 (,#'base:let-values () ,context))))))
            (,#'base:case-lambda
             ((payload) (app read payload (literal 1)))
             ((line count) (app read line count))))
         limits))

;;; Check literal length, contents, the original value, and the first unread character.
(: literal-reader (-> Node Void))
(define (literal-reader root)
  (check root json-path (cdr (definition root 'consume-literal))
         `(,#'base:#%plain-lambda (text start word value)
            (,#'base:let-values (((end) (app ,#'base:+ start (app ,#'unsafe-string-length word))))
             (,#'base:if
              (,#'base:if (app ,#'base:<= end (app ,#'unsafe-string-length text))
               (app ,#'base:string=? (app ,#'base:substring text start end) word) (literal #f))
              (app ,#'base:void)
              (,#'base:let-values () (app (local fail) (literal "an invalid JSON value appears at byte ~a") start)))
             (app ,#'base:values value end)))))

;;; Require at least one ASCII digit, then stop at the first non-digit.
(: digit-reader (-> Node Void))
(define (digit-reader root)
  (check root json-path (cdr (definition root 'digit?))
         `(,#'base:#%plain-lambda (ch) (app ,#'base:char<=? (literal #\0) ch (literal #\9))))
  (check root json-path (cdr (definition root 'digits-end))
         `(,#'base:#%plain-lambda (text start)
            (app (,#'base:letrec-values
                  (((loop)
                    (,#'base:#%plain-lambda (at)
                     (,#'base:if
                      (,#'base:if (app ,#'base:< at (app ,#'unsafe-string-length text))
                       (app (local digit?) (app ,#'base:string-ref text at)) (literal #f))
                      (,#'base:let-values () (app loop (app ,#'unsafe-fx+ at (literal 1))))
                      (,#'base:if (app ,#'base:= at start)
                       (,#'base:let-values () (app (local fail) (literal "expected a digit")))
                       (,#'base:let-values () at)))))) loop)
                 start))))

;;; Follow the sign, integer, fraction, and exponent through the delayed integer check.
(: number-reader (-> Node Operands Void))
(define (number-reader root limits)
  (define positions
    `((() (,#'base:begin (signature (:-internal at? (Natural (Listof Char) -> Boolean))) (app ,#'base:values)))
      ((at?)
       (,#'base:#%plain-lambda (index choices)
        (,#'base:if (app ,#'base:< index (app ,#'unsafe-string-length text))
         (,#'base:if (app ,#'base:memv (app ,#'base:string-ref text index) choices) (literal #t) (literal #f))
         (literal #f))))
      ((first) (,#'base:if (app at? start (datum (#\-))) (app ,#'base:add1 start) start))
      ((whole) (,#'base:if (app at? first (datum (#\0))) (app ,#'base:add1 first)
                (app (local digits-end) text first)))
      ((fraction) (,#'base:if (app at? whole (datum (#\.)))
                   (app (local digits-end) text (app ,#'base:add1 whole)) whole))
      ((end) (,#'base:if (app at? fraction (datum (#\e #\E)))
              (,#'base:let-values (((sign) (app ,#'base:add1 fraction)))
               (app (local digits-end) text
                    (,#'base:if (app at? sign (datum (#\+ #\-))) (app ,#'base:add1 sign) sign)))
              fraction))))
  (define number
    `((n) (,#'base:if (app ,#'base:= end whole)
           (,#'base:if (app ,#'base:<= (app ,#'base:- end start) (natural width))
            (app ,#'base:string->number (app ,#'base:substring text start end) (literal 10))
            (literal #f))
           (literal #f))))
  (define result
    `(,#'base:if
       (,#'base:if (app ,#'base:exact-integer? n)
        (app ,#'base:<= (literal -9223372036854775808) n (literal 9223372036854775807)) (literal #f))
       (,#'base:let-values () (app ,#'base:values n end))
       (,#'base:let-values () (app (local outside-integers?) (literal #t))
        (app ,#'base:values (literal 0) end))))
  (check root json-path (cdr (definition root 'parse-number))
         `(,#'base:#%plain-lambda (text start) (,#'base:letrec-values (,@positions ,number) ,result))
         limits))

(: value-reader (-> Node Operands Void))
(define (value-reader root limits)
  (define number
    `(,#'base:let-values ()
       (,#'base:if
        (,#'base:let-values (((minus) (app ,#'base:char=? (app ,#'base:string-ref text at) (literal #\-))))
         (,#'base:if minus minus (app (local digit?) (app ,#'base:string-ref text at))))
        (app (local parse-number) text at)
        (app (local fail) (literal "an invalid JSON value appears at byte ~a") at))))
  (define scalars
    (selection #\t '(app (local consume-literal) text at (literal "true") (literal #t))
     (selection #\f '(app (local consume-literal) text at (literal "false") (literal #f))
      (selection #\n '(app (local consume-literal) text at (literal "null") (literal null)) number))))
  (define choices
    (selection #\" '(app (local parse-string) text at)
     (selection #\[ `(app (local parse-array) text at (app ,#'base:add1 depth))
      (selection #\{ `(app (local parse-object) text at (app ,#'base:add1 depth)) scalars))))
  (check root json-path (cdr (definition root 'parse-value))
         `(,#'base:#%plain-lambda (text start depth)
            (,#'base:let-values (((at) (app (local skip-whitespace) text start)))
             (,#'base:if (app ,#'base:>= at (app ,#'unsafe-string-length text))
              (,#'base:let-values () (app (local fail) (literal "a JSON value was expected")))
              (app ,#'base:void))
             (,#'base:if (,#'base:if (app ,#'base:= depth (natural depth))
                            (app ,#'base:memv (app ,#'base:string-ref text at) (datum (#\[ #\{))) (literal #f))
              (,#'base:let-values () (app (local fail) (literal "too many nested objects or arrays")))
              (app ,#'base:void))
             (,#'base:let-values (((tag) (app ,#'base:string-ref text at))) ,choices)))
         limits))

(: collection-limit (-> String Symbol Any))
(define (collection-limit message index)
  `(,#'base:if (app ,#'base:>= ,index (app ,#'unsafe-string-length text))
     (,#'base:let-values () (app (local fail) (literal ,message) start))
     (app ,#'base:void)))

(: collection-reader (-> Node Symbol Char Any Any String String Any Void))
(define (collection-reader root name closing seed finish unfinished comma body)
  (define empty
    `(,#'base:if empty?
       (app ,#'base:values ,finish (app ,#'unsafe-fx+ at (literal 1)))
       (app (local fail) (literal ,comma) at)))
  (check root json-path (cdr (definition root name))
         `(,#'base:#%plain-lambda (text start depth)
            (app (,#'base:letrec-values
                  (((loop)
                    (,#'base:#%plain-lambda (at items empty?)
                     ,(collection-limit unfinished 'at)
                     (,#'base:if (app ,#'base:char=? (app ,#'base:string-ref text at) (literal ,closing))
                      ,empty ,body))))
                  loop)
                 (app (local skip-whitespace) text (app ,#'base:add1 start)) ,seed (literal #t)))))

(: separator (-> Char String Any Any Any))
(define (separator closing invalid finish more)
  (define done `(app ,#'base:values ,finish (app ,#'unsafe-fx+ separator (literal 1))))
  (define again
    `(app loop (app (local skip-whitespace) text (app ,#'unsafe-fx+ separator (literal 1))) ,more (literal #f)))
  (define bad `(,#'base:let-values () (app (local fail) (literal ,invalid) separator)))
  `(,#'base:let-values (((tag) (app ,#'base:string-ref text separator)))
     ,(selection closing done (selection #\, again bad))))

(: array-reader (-> Node Void))
(define (array-reader root)
  (define unfinished "an unterminated JSON array starts at byte ~a")
  (define more `(app ,#'base:cons value items))
  (define end
    (separator #\] "a JSON array expects `,` or `]` at byte ~a" `(app ,#'base:reverse ,more) more))
  (collection-reader root 'parse-array #\] '(datum ()) `(app ,#'base:reverse items)
                     unfinished "a JSON array has a trailing comma at byte ~a"
                     `(,#'base:let-values (((value next) (app (local parse-value) text at depth)))
                        (,#'base:let-values (((separator) (app (local skip-whitespace) text next)))
                         ,(collection-limit unfinished 'separator) ,end))))

(: object-reader (-> Node Void))
(define (object-reader root)
  (define unfinished "an unterminated JSON object starts at byte ~a")
  (define duplicate
    `(,#'base:if (app ,#'base:hash-has-key? items key)
       (,#'base:let-values () (app (local repeated-name?) (literal #t))) (app ,#'base:void)))
  (define colon
    `(,#'base:if
       (,#'base:if (app ,#'base:< colon (app ,#'unsafe-string-length text))
        (app ,#'base:char=? (app ,#'base:string-ref text colon) (literal #\:)) (literal #f))
       (app ,#'base:void)
       (,#'base:let-values () (app (local fail) (literal "a JSON object expects `:` at byte ~a") colon))))
  (define end
    `(,#'base:let-values (((extended) (app ,#'base:hash-set items key value)))
       ,(separator #\} "a JSON object expects `,` or `}` at byte ~a" 'extended 'extended)))
  (define entry
    `(,#'base:let-values
       (((value next) (app (local parse-value) text
                       (app (local skip-whitespace) text (app ,#'unsafe-fx+ colon (literal 1))) depth)))
       (,#'base:let-values (((separator) (app (local skip-whitespace) text next)))
        ,(side-effect (collection-limit unfinished 'separator) end))))
  (define field
    `(,#'base:let-values (((colon) (app (local skip-whitespace) text after-key)))
       ,(side-effect colon entry)))
  (collection-reader root 'parse-object #\} `(app ,#'base:hasheq) 'items
                     unfinished "a JSON object has a trailing comma at byte ~a"
                     `(,#'base:let-values (((key-text after-key) (app (local parse-string) text at)))
                        (,#'base:let-values (((key) (app ,#'base:string->symbol key-text)))
                         ,(side-effect duplicate field)))))

(module+ main
  (define root (expanded main-path))
  (entry root)
  (error-exit root)
  (service root)
  (decode root)
  (match (vector->list (current-command-line-arguments))
    [(list "framing") (framing root)]
    [(list (and mode (or "unicode" "json" "decimal" "metadata" "line-width" "heading-start" "empty-spreads" "blank-label" "leading-rule" "first-separator" "column-limit" "page-direction")))
     (define limits : Operands (make-hasheq))
     (define json (expanded json-path))
     (check json json-path (cdr (definition json 'json-object?))
            `(,#'base:#%plain-lambda (value) (app ,#'base:hash? value)))
     (formatting json json-path)
     (define protocol (expanded protocol-path))
     (dispatch protocol)
     (envelope-reader protocol json limits)
     (define axes (hash-ref limits 'page-width))
     (unless (or (equal? mode "page-direction") (= axes 0)) (reject 'page-direction))
     (define column (hash-ref limits 'column))
     (unless (or (equal? mode "column-limit") (= column 0)) (reject 'column-limit))
     (define separator (hash-ref limits 'separator))
     (unless (or (equal? mode "first-separator") (= separator 0)) (reject 'first-separator))
     (define leading (hash-ref limits 'leading))
     (unless (or (equal? mode "leading-rule") (= leading 0)) (reject 'leading-rule))
     (define label (hash-ref limits 'label))
     (unless (or (equal? mode "blank-label") (= label 0)) (reject 'blank-label))
     (define spread (hash-ref limits 'spread))
     (unless (or (equal? mode "empty-spreads") (= spread 0)) (reject 'empty-spreads))
     (define heading (hash-ref limits 'heading))
     (unless (or (equal? mode "heading-start") (= heading 0)) (reject 'heading-start))
     (define line (hash-ref limits 'line))
     (unless (or (equal? mode "line-width") (= line 0)) (reject 'line-extent))
     (define pair (hash-ref limits 'pair))
     (unless (or (equal? mode "metadata") (= pair 1)) (reject 'pair))
     (json-parser json limits)
     (value-reader json limits)
     (array-reader json)
     (object-reader json)
     (strings json)
     (escaped json)
     (unless (equal? (map char->integer (characters json)) '(32 9 10 13)) (reject 'space))
     (for ([name (in-list '(repeated-name? outside-integers?))])
       (check json json-path (cdr (definition json name)) `(app ,#'base:make-parameter (literal #f))))
     (literal-reader json)
     (digit-reader json)
     (number-reader json limits)
     (define hex (hex-alphabet json))
     (define width (hash-ref limits 'width))
     (unless (or (equal? mode "unicode") (equal? hex '(57 70 102))) (reject 'hex))
     (unless (or (equal? mode "decimal") (= width 20)) (reject 'width))
     (define depth (hash-ref limits 'depth))
     (define first (hash-ref limits 'first))
     (define second (hash-ref limits 'second))
     (unless (or (and (= first 1) (= second 2)) (and (= first 2) (= second 1))) (reject 'guards))
     (cond
       [(equal? mode "json") (printf "json\t~a\t~a\t~a\n" depth first second)]
       [else
        (unless (and (= depth 127) (= first 1)) (reject 'json-order))
        (cond
          [(equal? mode "page-direction") (printf "page-direction\t~a\n" axes)]
          [(equal? mode "column-limit") (printf "column-limit\t~a\n" column)]
          [(equal? mode "first-separator") (printf "first-separator\t~a\n" separator)]
          [(equal? mode "leading-rule") (printf "leading-rule\t~a\n" leading)]
          [(equal? mode "blank-label") (printf "blank-label\t~a\n" label)]
          [(equal? mode "empty-spreads") (printf "empty-spreads\t~a\n" spread)]
          [(equal? mode "heading-start") (printf "heading-start\t~a\n" heading)]
          [(equal? mode "line-width") (printf "line-width\t~a\n" line)]
          [(equal? mode "metadata") (printf "metadata\t~a\n" pair)]
          [(equal? mode "decimal") (printf "decimal\t~a\n" width)]
          [else (printf "hex-digits\t~a\t~a\t~a\n" (car hex) (cadr hex) (caddr hex))])])]
    [(list)
     (define json (expanded json-path))
     (formatting json json-path)
     (dispatch (expanded protocol-path))
     (display "skip-chars")
     (for ([ch (in-list (characters json))]) (printf "\t~a" (char->integer ch)))
     (newline)]
    [_ (reject 'operation)]))
