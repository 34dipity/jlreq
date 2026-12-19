#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require racket/list)

(provide Json
         JsonObject
         json-object?
         json-blank?
         parse-json
         write-json)

(define-type Json
  (Rec Value
    (U String Integer Boolean 'null (Listof Value) (Immutable-HashTable Symbol Value))))
(define-type JsonObject (Immutable-HashTable Symbol Json))

(: fail (-> String Any * Nothing))
(define (fail template . arguments)
  (raise (exn:fail (apply format template arguments) (current-continuation-marks))))

(: json-object? (-> Json Boolean : JsonObject))
(define (json-object? value)
  (hash? value))

(: whitespace? (-> Char Boolean))
(define (whitespace? character)
  (or (char=? character #\space)
      (char=? character #\tab)
      (char=? character #\newline)
      (char=? character #\return)))

(: skip-whitespace (-> String Natural Natural))
(define (skip-whitespace text start)
  (let loop : Natural ([at : Natural start])
    (if (and (< at (string-length text)) (whitespace? (string-ref text at)))
        (loop (add1 at))
        at)))

(: json-blank? (-> String Boolean))
(define (json-blank? text)
  (= (skip-whitespace text 0) (string-length text)))

(: hex-digit (-> Char Integer))
(define (hex-digit character)
  (cond
    [(char<=? #\0 character #\9) (- (char->integer character) (char->integer #\0))]
    [(char<=? #\A character #\F) (+ 10 (- (char->integer character) (char->integer #\A)))]
    [(char<=? #\a character #\f) (+ 10 (- (char->integer character) (char->integer #\a)))]
    [else (fail "a Unicode escape needs four hexadecimal digits")]))

(: hex4 (-> String Natural Integer))
(define (hex4 text start)
  (define end (+ start 4))
  (when (> end (string-length text))
    (fail "an incomplete Unicode escape appears at byte ~a" start))
  (let loop : Integer ([at : Natural start] [value : Integer 0])
    (if (= at end)
        value
        (loop (add1 at) (+ (* 16 value) (hex-digit (string-ref text at)))))))

(: escaped-character (-> String Natural (Values Char Natural)))
(define (escaped-character text at)
  (when (>= at (string-length text))
    (fail "a JSON string ends in a backslash"))
  (case (string-ref text at)
    [(#\") (values #\" (add1 at))]
    [(#\\) (values #\\ (add1 at))]
    [(#\/) (values #\/ (add1 at))]
    [(#\b) (values #\backspace (add1 at))]
    [(#\f) (values #\page (add1 at))]
    [(#\n) (values #\newline (add1 at))]
    [(#\r) (values #\return (add1 at))]
    [(#\t) (values #\tab (add1 at))]
    [(#\u)
     (define first (hex4 text (add1 at)))
     (define next (+ at 5))
     (cond
       [(<= #xD800 first #xDBFF)
        (unless (and (<= (+ next 6) (string-length text))
                     (char=? (string-ref text next) #\\)
                     (char=? (string-ref text (add1 next)) #\u))
          (fail "a high surrogate at byte ~a has no low surrogate" at))
        (define second (hex4 text (+ next 2)))
        (unless (<= #xDC00 second #xDFFF)
          (fail "a high surrogate at byte ~a has an invalid low surrogate" at))
        (values (integer->char (+ #x10000
                                  (* (- first #xD800) #x400)
                                  (- second #xDC00)))
                (+ next 6))]
       [(<= #xDC00 first #xDFFF)
        (fail "an unpaired low surrogate appears at byte ~a" at)]
       [else (values (integer->char first) next)])]
    [else (fail "an invalid JSON escape appears at byte ~a" at)]))

(: parse-string (-> String Natural (Values String Natural)))
(define (parse-string text start)
  (unless (and (< start (string-length text)) (char=? (string-ref text start) #\"))
    (fail "a JSON string was expected at byte ~a" start))
  (let loop ([at : Natural (add1 start)] [characters : (Listof Char) '()])
    (when (>= at (string-length text))
      (fail "an unterminated JSON string starts at byte ~a" start))
    (define character (string-ref text at))
    (cond
      [(char=? character #\") (values (list->string (reverse characters)) (add1 at))]
      [(char=? character #\\)
       (define-values (escaped next) (escaped-character text (add1 at)))
       (loop next (cons escaped characters))]
      [(char<? character #\space)
       (fail "an unescaped control character appears at byte ~a" at)]
      [else (loop (add1 at) (cons character characters))])))

(: digit? (-> Char Boolean))
(define (digit? character)
  (char<=? #\0 character #\9))

(: digits-end (-> String Natural Natural))
(define (digits-end text start)
  (let loop : Natural ([at : Natural start])
    (cond
      [(and (< at (string-length text)) (digit? (string-ref text at))) (loop (add1 at))]
      [(= at start) (fail "expected a digit")]
      [else at])))

(define outside-integers? : (Parameterof Boolean) (make-parameter #f))

(: parse-number (-> String Natural (Values Integer Natural)))
(define (parse-number text start)
  (define (at? [index : Natural] [characters : (Listof Char)]) : Boolean
    (and (< index (string-length text)) (memv (string-ref text index) characters) #t))
  (define first (if (at? start '(#\-)) (add1 start) start))
  (define whole (if (at? first '(#\0)) (add1 first) (digits-end text first)))
  (define fraction (if (at? whole '(#\.)) (digits-end text (add1 whole)) whole))
  (define end
    (if (at? fraction '(#\e #\E))
        (let ([sign (add1 fraction)])
          (digits-end text (if (at? sign '(#\+ #\-)) (add1 sign) sign)))
        fraction))
  (define n (and (= end whole) (<= (- end start) 20) (string->number (substring text start end) 10)))
  (cond
    [(and (exact-integer? n) (<= -9223372036854775808 n 9223372036854775807)) (values n end)]
    [else
     (outside-integers? #t)
     (values 0 end)]))

(: consume-literal (-> String Natural String Json (Values Json Natural)))
(define (consume-literal text start literal value)
  (define end (+ start (string-length literal)))
  (unless (and (<= end (string-length text))
               (string=? (substring text start end) literal))
    (fail "an invalid JSON value appears at byte ~a" start))
  (values value end))

(define repeated-name? : (Parameterof Boolean) (make-parameter #f))

(: parse-array (-> String Natural Natural (Values (Listof Json) Natural)))
(define (parse-array text start depth)
  (let loop ([at : Natural (skip-whitespace text (add1 start))]
             [items : (Listof Json) '()]
             [empty? : Boolean #t])
    (when (>= at (string-length text))
      (fail "an unterminated JSON array starts at byte ~a" start))
    (if (char=? (string-ref text at) #\])
        (if empty?
            (values (reverse items) (add1 at))
            (fail "a JSON array has a trailing comma at byte ~a" at))
        (let-values ([(value next) (parse-value text at depth)])
          (define separator (skip-whitespace text next))
          (when (>= separator (string-length text))
            (fail "an unterminated JSON array starts at byte ~a" start))
          (case (string-ref text separator)
            [(#\]) (values (reverse (cons value items)) (add1 separator))]
            [(#\,) (loop (skip-whitespace text (add1 separator)) (cons value items) #f)]
            [else (fail "a JSON array expects `,` or `]` at byte ~a" separator)])))))

(: parse-object (-> String Natural Natural (Values JsonObject Natural)))
(define (parse-object text start depth)
  (let loop ([at : Natural (skip-whitespace text (add1 start))]
             [object : JsonObject (hasheq)]
             [empty? : Boolean #t])
    (when (>= at (string-length text))
      (fail "an unterminated JSON object starts at byte ~a" start))
    (if (char=? (string-ref text at) #\})
        (if empty?
            (values object (add1 at))
            (fail "a JSON object has a trailing comma at byte ~a" at))
        (let-values ([(key-text after-key) (parse-string text at)])
          (define key (string->symbol key-text))
          (when (hash-has-key? object key)
            (repeated-name? #t))
          (define colon (skip-whitespace text after-key))
          (unless (and (< colon (string-length text)) (char=? (string-ref text colon) #\:))
            (fail "a JSON object expects `:` at byte ~a" colon))
          (define-values (value next) (parse-value text (skip-whitespace text (add1 colon)) depth))
          (define separator (skip-whitespace text next))
          (when (>= separator (string-length text))
            (fail "an unterminated JSON object starts at byte ~a" start))
          (define extended (hash-set object key value))
          (case (string-ref text separator)
            [(#\}) (values extended (add1 separator))]
            [(#\,) (loop (skip-whitespace text (add1 separator)) extended #f)]
            [else (fail "a JSON object expects `,` or `}` at byte ~a" separator)])))))

(: parse-value (-> String Natural Natural (Values Json Natural)))
(define (parse-value text start depth)
  (define at (skip-whitespace text start))
  (when (>= at (string-length text))
    (fail "a JSON value was expected"))
  (when (and (= depth 127) (memv (string-ref text at) '(#\[ #\{)))
    (fail "too many nested objects or arrays"))
  (case (string-ref text at)
    [(#\") (parse-string text at)]
    [(#\[) (parse-array text at (add1 depth))]
    [(#\{) (parse-object text at (add1 depth))]
    [(#\t) (consume-literal text at "true" #t)]
    [(#\f) (consume-literal text at "false" #f)]
    [(#\n) (consume-literal text at "null" 'null)]
    [else
     (if (or (char=? (string-ref text at) #\-) (digit? (string-ref text at)))
         (parse-number text at)
         (fail "an invalid JSON value appears at byte ~a" at))]))

(: parse-json (->* (String) (Positive-Integer) Json))
(define (parse-json text [number 1])
  (parameterize ([repeated-name? #f] [outside-integers? #f])
    (define result
      (with-handlers ([exn:fail? (lambda ([_ : exn:fail]) (fail "line ~a: invalid JSON" number))])
        (define-values (value next) (parse-value text 0 0))
        (unless (= (skip-whitespace text next) (string-length text))
          (fail "trailing text"))
        value))
    (when (repeated-name?) (fail "line ~a: object key appears more than once" number))
    (when (outside-integers?) (fail "line ~a: expected a protocol integer" number))
    result))

(: write-string (-> String Output-Port Void))
(define (write-string value out)
  (write-char #\" out)
  (for ([character (in-string value)])
    (case character
      [(#\") (display "\\\"" out)]
      [(#\\) (display "\\\\" out)]
      [(#\backspace) (display "\\b" out)]
      [(#\page) (display "\\f" out)]
      [(#\newline) (display "\\n" out)]
      [(#\return) (display "\\r" out)]
      [(#\tab) (display "\\t" out)]
      [else
       (if (char<? character #\space)
           (let ([code (char->integer character)])
             (display (if (< code 16) "\\u000" "\\u00") out)
             (display (number->string code 16) out))
           (write-char character out))]))
  (write-char #\" out))

(: write-json (-> Json Output-Port Void))
(define (write-json value out)
  (cond
    [(string? value) (write-string value out)]
    [(integer? value) (display value out)]
    [(eq? value #t) (display "true" out)]
    [(eq? value #f) (display "false" out)]
    [(eq? value 'null) (display "null" out)]
    [(list? value)
     (write-char #\[ out)
     (for ([item (in-list value)] [index (in-naturals)])
       (unless (zero? index) (write-char #\, out))
       (write-json item out))
     (write-char #\] out)]
    [else
     (write-char #\{ out)
     (for ([key (in-list (sort (hash-keys value) symbol<?))] [index (in-naturals)])
       (unless (zero? index) (write-char #\, out))
       (write-string (symbol->string key) out)
       (write-char #\: out)
       (write-json (hash-ref value key) out))
     (write-char #\} out)]))
