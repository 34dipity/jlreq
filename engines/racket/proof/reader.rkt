#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require (only-in '#%kernel [exn:fail kernel-failure] [apply kernel-apply])
         racket/match racket/list (only-in '#%paramz break-enabled-key) (prefix-in base: racket/base)
         (only-in racket/unsafe/ops unsafe-fx+ unsafe-fx= unsafe-string-length)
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
      [(list 'literal value) (unless (quoted? actual value) (reject pattern))]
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

(: formatting (-> Node Path-String Void))
(define (formatting root path)
  (check root path (cdr (definition root 'fail))
         `(,#'base:#%plain-lambda (variadic template arguments)
            (app ,#'base:raise
                 (app ,#'kernel-failure (app ,#'kernel-apply ,#'base:format template arguments)
                      (app ,#'base:current-continuation-marks))))))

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
(: handled (-> Any Any Any Any))
(define (handled predicate on-error body)
  `(,#'base:let-values
     (((predicate) ,predicate) ((handler) (,#'base:#%plain-lambda (raised) ,on-error)))
     (,#'base:let-values
      (((mark) (app ,#'base:continuation-mark-set-first (literal #f) ,#'break-enabled-key)))
      (app (external ,handling call-handled-body) mark
           (,#'base:#%plain-lambda (error)
            (app (external ,handling select-handler/no-breaks) error mark
                 (app ,#'base:list (app ,#'base:cons predicate handler))))
           (,#'base:#%plain-lambda () (,#'base:let-values () ,body))))))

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

(module+ main
  (define root (expanded main-path))
  (entry root)
  (error-exit root)
  (service root)
  (decode root)
  (match (vector->list (current-command-line-arguments))
    [(list "framing") (framing root)]
    [(list)
     (define json (expanded json-path))
     (formatting json json-path)
     (dispatch (expanded protocol-path))
     (display "skip-chars")
     (for ([ch (in-list (characters json))]) (printf "\t~a" (char->integer ch)))
     (newline)]
    [_ (reject 'operation)]))
