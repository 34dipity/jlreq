#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/list
         racket/match
         racket/string
         "tsv.rkt"
         (prefix-in data: "specdata.rkt"))

(provide unit-per-em
         max-amount
         max-stage
         class?
         has-adjacency?
         axis-class?
         class-of-label
         row-label
         column-label
         amount-of-token
         (struct-out listing)
         (struct-out range-entry)
         (struct-out fold)
         (struct-out script-range)
         (struct-out class-entry)
         (struct-out term)
         (struct-out no-break)
         (struct-out spacing)
         (struct-out rigid)
         (struct-out movable)
         (struct-out matrix)
         appendix-a
         appendix-a-listings
         appendix-a-keys
         appendix-a-remarks
         folding
         ideographs
         scripts
         classes
         questions
         matrices
         matrix-of
         coordinate
         cell-at
         states?
         parse-cell
         parse-matrix
         self-check)

(: fail (-> String Any * Nothing))
(define (fail template . arguments)
  (raise (exn:fail (apply format template arguments) (current-continuation-marks))))

(define-type Class Integer)
(define-type Axis Integer)
(define-type Amount Integer)
(define-type Stage (Option Integer))
(define-type Side (U 'before 'after))

(: unit-per-em Positive-Integer)
(define unit-per-em 720)

(: max-amount Positive-Integer)
(define max-amount unit-per-em)

(: max-stage Positive-Integer)
(define max-stage 9)

(: class? (-> Integer Boolean))
(define (class? value)
  (<= 1 value 30))

(: has-adjacency? (-> Integer Boolean))
(define (has-adjacency? value)
  (and (class? value) (not (= value 17)) (not (= value 18))))

(: axis-class? (-> Integer Boolean))
(define (axis-class? value)
  (or (eqv? value 0) (has-adjacency? value)))

(: class-of-label (-> String Class))
(define (class-of-label label)
  (cond
    [(or (string=? label "line-head") (string=? label "line-end")) 0]
    [(and (= (string-length label) 5) (string=? (substring label 0 3) "cl-"))
     (define value (string->number (substring label 3 5) 10))
     (cond
       [(not (exact-integer? value)) (fail "`~a` is not a class label" label)]
       [(class? value) value]
       [else (fail "`~a` names class ~a, and 3.9.2 closes the set at 30" label value)])]
    [else (fail "`~a` is not a class label" label)]))

(: row-label (-> Axis String))
(define (row-label value)
  (if (eqv? value 0) "line-head" (format "cl-~a" (pad2 value))))

(: column-label (-> Axis String))
(define (column-label value)
  (if (eqv? value 0) "line-end" (format "cl-~a" (pad2 value))))

(: pad2 (-> Integer String))
(define (pad2 value)
  (if (< value 10) (format "0~a" value) (number->string value)))

(: coordinate (-> Axis Axis Integer))
(define (coordinate before after)
  (+ (* before 64) after))

(: amount-of-token (-> String Amount))
(define (amount-of-token token)
  (: whole (-> String Integer))
  (define (whole text)
    (define value (string->number text 10))
    (unless (exact-integer? value)
      (fail "`~a` is not an integer" text))
    value)
  (define slash (find-char token #\/))
  (define value
    (if (not slash)
        (* (whole token) unit-per-em)
        (let ([numerator (whole (substring token 0 slash))]
              [denominator (whole (substring token (add1 slash)))])
          (when (<= denominator 0)
            (fail "`~a` divides by ~a" token denominator))
          (define scaled (* numerator unit-per-em))
          (unless (zero? (remainder scaled denominator))
            (fail "`~a` is not exactly representable in 1/~a em" token unit-per-em))
          (quotient scaled denominator))))
  (unless (<= 0 value max-amount)
    (fail "`~a` is ~a/~a em, outside [0, 1] em" token value unit-per-em))
  value)

(: find-char (-> String Char (Option Natural)))
(define (find-char text character)
  (let search : (Option Natural) ([index : Natural 0])
    (cond
      [(>= index (string-length text)) #f]
      [(char=? (string-ref text index) character) index]
      [else (search (add1 index))])))


(struct term ([amount : Amount] [side : Side] [hang? : Boolean]) #:transparent)

(struct no-break ([levels : (Listof Integer)]) #:transparent)
(struct spacing ([terms : (Listof term)]) #:transparent)
(struct rigid ([amount : Amount] [stage : Stage]) #:transparent)
(struct movable ([amount : Amount] [limit : Amount] [two-valued? : Boolean] [stage : Integer]) #:transparent)

(define-type Cell (U 'blank 'prohibited 'ruby-hang 'residual no-break spacing rigid movable))

(: words (-> String (Listof String)))
(define (words text)
  (string-split text " " #:trim? #t))

(: split-stage (-> String (Values String Stage)))
(define (split-stage token)
  (match (reverse (words token))
    [(list* last-piece "stage" prefix)
     (define ordinal (string->number last-piece 10))
     (unless (and (exact-integer? ordinal) (<= 1 ordinal max-stage))
       (fail "`~a` names stage `~a`" token last-piece))
     (values (string-join (reverse prefix) " ") ordinal)]
    [_ (values token #f)]))

(struct separator ([at : Natural] [width : Positive-Integer] [two-valued? : Boolean]) #:transparent)

(: find-separator (-> String (Option separator)))
(define (find-separator head)
  (let search : (Option separator) ([index : Natural 0])
    (cond
      [(>= index (string-length head)) #f]
      [else
       (define character (string-ref head index))
       (cond
         [(char=? character #\-) (separator index 1 #f)]
         [(char=? character #\=) (separator index 1 #t)]
         [(or (char=? character #\u2013) (char=? character #\u2014)) (separator index 1 #f)]
         [else (search (add1 index))])])))

(: parse-term (-> String term))
(define (parse-term piece)
  (match (words piece)
    [(list* amount-token side-token rest)
     (define side : Side
       (cond
         [(string=? side-token "be") 'before]
         [(string=? side-token "af") 'after]
         [else (fail "`~a` names the side `~a`, and the legend writes `be` or `af`" piece side-token)]))
     (define hang?
       (match rest
         ['() #f]
         [(list "hang") #t]
         [_ (fail "`~a` carries `~a`, which the legend does not write" piece (string-join rest " "))]))
     (term (amount-of-token amount-token) side hang?)]
    [_ (fail "`~a` is not an amount and a side" piece)]))

(: parse-cell (-> String Cell))
(define (parse-cell token)
  (define trimmed (string-trim token))
  (cond
    [(or (string=? trimmed "") (string=? trimmed "blank")) 'blank]
    [(string=? trimmed "×") 'prohibited]
    [(string=? trimmed "ruby hang") 'ruby-hang]
    [(string=? trimmed "residual") 'residual]
    [(string=? trimmed "not") (no-break '())]
    [(string-prefix? trimmed "not ")
     (no-break (for/list ([piece (in-list (string-split (substring trimmed 4) "," #:trim? #t))])
                 (define level (string->number (string-trim piece) 10))
                 (unless (and (exact-integer? level) (<= 1 level 4))
                   (fail "`~a` names the C.3 level `~a`" trimmed piece))
                 level))]
    [(regexp-match? #rx"(^| )(be|af)( |$)" trimmed)
     (spacing (for/list ([piece (in-list (string-split trimmed "+" #:trim? #t))])
                (parse-term piece)))]
    [else
     (define-values (head stage) (split-stage trimmed))
     (define separator (find-separator head))
     (cond
       [separator
        (unless stage
          (fail "`~a` states a limit and no stage" trimmed))
        (movable (amount-of-token (string-trim (substring head 0 (separator-at separator))))
                 (amount-of-token
                  (string-trim (substring head (+ (separator-at separator) (separator-width separator)))))
                 (separator-two-valued? separator)
                 stage)]
       [else (rigid (amount-of-token (string-trim head)) stage)])]))


(struct matrix ([number : Integer]
                [row-axis : (Vectorof Axis)]
                [column-axis : (Vectorof Axis)]
                [cells : (HashTable Integer Cell)]
                [notes : (HashTable Integer String)])
  #:transparent)

(struct matrix-entry ([before : Axis] [after : Axis] [cell : Cell] [note : String]) #:transparent)

(: axis-vector (-> (Listof Axis) (Vectorof Axis)))
(define (axis-vector axes)
  (list->vector (remove-duplicates (sort axes <))))

(: parse-matrix (-> Integer String matrix))
(define (parse-matrix number text)
  (define file (tsv-parse text))
  (define table-column (tsv-column file "table"))
  (define before-column (tsv-column file "before"))
  (define after-column (tsv-column file "after"))
  (define token-column (tsv-column file "token"))
  (define note-column (tsv-column file "note"))
  (define entries : (Listof matrix-entry)
    (for/list : (Listof matrix-entry) ([row (in-list (tsv-rows file))])
      (define stated (string->number (string-trim (tsv-field row table-column)) 10))
      (unless (eqv? stated number)
        (fail "table~a.tsv carries a row of table ~a" number stated))
      (matrix-entry (class-of-label (string-trim (tsv-field row before-column)))
                    (class-of-label (string-trim (tsv-field row after-column)))
                    (parse-cell (tsv-field row token-column))
                    (string-trim (tsv-field row note-column)))))
  (define cells : (HashTable Integer Cell) (make-hash))
  (define notes : (HashTable Integer String) (make-hash))
  (for ([entry (in-list entries)])
    (define before (matrix-entry-before entry))
    (define after (matrix-entry-after entry))
    (define key (coordinate before after))
    (when (hash-has-key? cells key)
      (fail "Table ~a states (~a, ~a) twice" number (row-label before) (column-label after)))
    (hash-set! cells key (matrix-entry-cell entry))
    (hash-set! notes key (matrix-entry-note entry)))
  (matrix number
          (axis-vector (map matrix-entry-before entries))
          (axis-vector (map matrix-entry-after entries))
          cells
          notes))

(: cell-at (-> matrix Axis Axis (Option Cell)))
(define (cell-at table before after)
  (hash-ref (matrix-cells table) (coordinate before after) #f))

(: states? (-> matrix Axis Axis Boolean))
(define (states? table before after)
  (hash-has-key? (matrix-cells table) (coordinate before after)))


(struct listing ([class : Class] [key : (Listof Integer)] [remark-en : String] [remark-ja : String]) #:transparent)

(: key-of-field (-> String (Listof Integer)))
(define (key-of-field text)
  (define pieces (string-split (string-trim text) " " #:trim? #t))
  (when (null? pieces)
    (fail "an Appendix A row has an empty key"))
  (for/list ([piece (in-list pieces)])
    (define scalar (string->number piece 16))
    (unless (and (exact-integer? scalar)
                 (<= 0 scalar #x10FFFF)
                 (not (<= #xD800 scalar #xDFFF)))
      (fail "`~a` is not a Unicode scalar" piece))
    scalar))

(: appendix-a (Listof listing))
(define appendix-a
  (let* ([file (tsv-parse data:appendix-a)]
         [class-column (tsv-column file "class")]
         [key-column (tsv-column file "key")]
         [en-column (tsv-column file "remark-en")]
         [ja-column (tsv-column file "remark-ja")])
    (for/list ([row (in-list (tsv-rows file))])
      (listing (class-of-label (string-trim (tsv-field row class-column)))
               (key-of-field (tsv-field row key-column))
               (tsv-field row en-column)
               (tsv-field row ja-column)))))

(: appendix-a-listings (HashTable (Listof Integer) listing))
(define appendix-a-listings
  (let ([table : (HashTable (Listof Integer) listing) (make-hash)])
    (for ([row (in-list appendix-a)])
      (hash-set! table (cons (listing-class row) (listing-key row)) row))
    table))

(: appendix-a-keys (HashTable (Listof Integer) (Listof Class)))
(define appendix-a-keys
  (let ([table : (HashTable (Listof Integer) (Listof Class)) (make-hash)])
    (for ([row (in-list appendix-a)])
      (hash-update! table
                    (listing-key row)
                    (lambda ([classes : (Listof Class)]) (cons (listing-class row) classes))
                    (lambda () '())))
    table))

(: appendix-a-remarks (Listof (Pairof String String)))
(define appendix-a-remarks
  (let ([seen : (HashTable (Pairof String String) Boolean) (make-hash)])
    (for/list ([row (in-list appendix-a)]
               #:unless (hash-has-key? seen (cons (listing-remark-en row) (listing-remark-ja row))))
      (define pair (cons (listing-remark-en row) (listing-remark-ja row)))
      (hash-set! seen pair #t)
      pair)))

(: scalar-of-field (-> String Integer))
(define (scalar-of-field text)
  (define key (key-of-field text))
  (match key
    [(list scalar) scalar]
    [_ (fail "`~a` names ~a scalars where one was expected" (string-trim text) (length key))]))

(struct fold ([source : Integer] [target : Integer] [frame : String]) #:transparent)

(: folding (Listof fold))
(define folding
  (let* ([file (tsv-parse data:folding)]
         [source-column (tsv-column file "source")]
         [target-column (tsv-column file "target")]
         [frame-column (tsv-column file "frame")])
    (for/list ([row (in-list (tsv-rows file))])
      (fold (scalar-of-field (tsv-field row source-column))
            (scalar-of-field (tsv-field row target-column))
            (string-trim (tsv-field row frame-column))))))

(struct range-entry ([first : Integer] [last : Integer]) #:transparent)

(: ideographs (Listof range-entry))
(define ideographs
  (let* ([file (tsv-parse data:ideographs)]
         [first-column (tsv-column file "first")]
         [last-column (tsv-column file "last")])
    (for/list ([row (in-list (tsv-rows file))])
      (range-entry (scalar-of-field (tsv-field row first-column))
                   (scalar-of-field (tsv-field row last-column))))))

(struct script-range ([script : String] [first : Integer] [last : Integer]) #:transparent)

(: scripts (Listof script-range))
(define scripts
  (let* ([file (tsv-parse data:scripts)]
         [script-column (tsv-column file "script")]
         [first-column (tsv-column file "first")]
         [last-column (tsv-column file "last")])
    (for/list ([row (in-list (tsv-rows file))])
      (script-range (string-trim (tsv-field row script-column))
                    (scalar-of-field (tsv-field row first-column))
                    (scalar-of-field (tsv-field row last-column))))))

(struct class-entry ([class : Class] [name-en : String] [name-ja : String] [enumeration : String]) #:transparent)

(: classes (Listof class-entry))
(define classes
  (let* ([file (tsv-parse data:classes)]
         [class-column (tsv-column file "class")]
         [en-column (tsv-column file "name_en")]
         [ja-column (tsv-column file "name_ja")]
         [enumeration-column (tsv-column file "enumeration")])
    (for/list ([row (in-list (tsv-rows file))])
      (class-entry (class-of-label (string-trim (tsv-field row class-column)))
                   (tsv-field row en-column)
                   (tsv-field row ja-column)
                   (tsv-field row enumeration-column)))))

(: questions tsv)
(define questions (tsv-parse data:questions))

(: matrices (Vectorof matrix))
(define matrices
  (vector (parse-matrix 1 data:table1)
          (parse-matrix 2 data:table2)
          (parse-matrix 3 data:table3)
          (parse-matrix 4 data:table4)
          (parse-matrix 5 data:table5)
          (parse-matrix 6 data:table6)))

(: matrix-of (-> Integer matrix))
(define (matrix-of number)
  (unless (<= 1 number 6)
    (fail "there is no Table ~a" number))
  (vector-ref matrices (sub1 number)))


(: expect (-> String Any Any Void))
(define (expect what expected actual)
  (unless (equal? expected actual)
    (fail "~a: the specification has ~a, this build read ~a" what expected actual)))

(: self-check (-> Void))
(define (self-check)
  (expect "Appendix A rows" 1687 (length appendix-a))
  (expect "Appendix A listings" 1686 (hash-count appendix-a-listings))
  (expect "Appendix A distinct keys" 1133 (hash-count appendix-a-keys))
  (expect "Appendix A distinct Remarks pairs" 14 (length appendix-a-remarks))
  (for ([row (in-list appendix-a)])
    (unless (class? (listing-class row))
      (fail "Appendix A lists class ~a, which is not a character class" (listing-class row)))
    (when (null? (listing-key row))
      (fail "an Appendix A row has an empty key")))

  (expect "folding entries" 226 (length folding))
  (expect "Unified_Ideograph ranges" 16 (length ideographs))
  (expect "Hiragana and Katakana ranges" 22 (length scripts))

  (expect "character classes" 30 (length classes))
  (expect "Style questions" 23 (tsv-row-count questions))

  (for ([table (in-vector matrices)])
    (define number (matrix-number table))
    (define axis (if (or (= number 2) (= number 6)) 28 29))
    (expect (format "Table ~a cells" number) (* axis axis) (hash-count (matrix-cells table)))
    (expect (format "Table ~a row axis" number) axis (vector-length (matrix-row-axis table)))
    (expect (format "Table ~a column axis" number) axis (vector-length (matrix-column-axis table)))
    (for ([value (in-vector (matrix-row-axis table))])
      (unless (axis-class? value)
        (fail "Table ~a has a row axis entry of ~a" number value)))
    (for ([value (in-vector (matrix-column-axis table))])
      (unless (axis-class? value)
        (fail "Table ~a has a column axis entry of ~a" number value)))
    (define edge-expected (and (not (= number 2)) (not (= number 6))))
    (: has-edge? (-> (Vectorof Axis) Boolean))
    (define (has-edge? axis-vector)
      (for/or ([value (in-vector axis-vector)]) (eqv? value 0)))
    (unless (and (eq? (has-edge? (matrix-row-axis table)) edge-expected)
                 (eq? (has-edge? (matrix-column-axis table)) edge-expected))
      (fail "Table ~a disagrees with `line-edge-axes-only-where-they-exist`" number))
    (for* ([before (in-vector (matrix-row-axis table))]
           [after (in-vector (matrix-column-axis table))])
      (unless (states? table before after)
        (fail "Table ~a has no cell at (~a, ~a)" number (row-label before) (column-label after))))
    (for ([found (in-hash-values (matrix-cells table))])
      (check-amounts number found)))

  (for ([table (in-vector matrices)])
    (define number (matrix-number table))
    (for ([found (in-hash-values (matrix-cells table))])
      (cond
        [(and (eq? found 'residual) (not (= number 6)))
         (fail "Table ~a states `residual`, which is 3.8.4 step (d)'s and Table 6's" number)]
        [(and (no-break? found) (not (= number 2)))
         (fail "Table ~a states `not`, which is Table 2's" number)]
        [(and (spacing? found) (not (= number 1)))
         (fail "Table ~a states a Table 1 spacing token" number)]
        [else (void)]))))

(define (check-amounts number found)
  (: check-amount (-> Amount Void))
  (define (check-amount value)
    (unless (<= 0 value max-amount)
      (fail "Table ~a states ~a/~a em" number value unit-per-em)))
  (: check-stage (-> Stage Void))
  (define (check-stage stage)
    (when stage
      (unless (<= 1 stage max-stage)
        (fail "Table ~a states stage ~a" number stage))))
  (cond
    [(spacing? found) (for ([one (in-list (spacing-terms found))]) (check-amount (term-amount one)))]
    [(rigid? found)
     (check-amount (rigid-amount found))
     (check-stage (rigid-stage found))]
    [(movable? found)
     (check-amount (movable-amount found))
     (check-amount (movable-limit found))
     (check-stage (movable-stage found))]
    [else (void)]))
