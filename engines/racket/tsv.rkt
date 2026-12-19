#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/string racket/vector)

(provide (struct-out tsv)
         tsv-parse
         tsv-column
         tsv-row-count
         tsv-field
         tsv-field-of
         tsv-unescape)

(define-type Row (Vectorof String))

(struct tsv ([header : Row] [rows : (Listof Row)]) #:transparent)

(: fail (-> String Any * Nothing))
(define (fail template . arguments)
  (raise (exn:fail (apply format template arguments) (current-continuation-marks))))

(: tsv-unescape (-> String String))
(define (tsv-unescape field)
  (if (not (regexp-match? #rx"\\\\" field))
      field
      (let ([out (open-output-string)] [size (string-length field)])
        (let step ([index 0])
          (cond
            [(>= index size) (void)]
            [(not (char=? (string-ref field index) #\\))
             (write-char (string-ref field index) out)
             (step (add1 index))]
            [(>= (add1 index) size) (fail "`~a` ends in a backslash, which is not an escape" field)]
            [else
             (case (string-ref field (add1 index))
               [(#\n)
                (write-char #\newline out)
                (step (+ index 2))]
               [(#\\)
                (write-char #\\ out)
                (step (+ index 2))]
               [else
                (fail "`~a` holds the escape `\\~a`, which nothing writes"
                      field
                      (string (string-ref field (add1 index))))])]))
        (get-output-string out))))

(: split-tabs (-> String Row))
(define (split-tabs line)
  (list->vector (string-split line "\t" #:trim? #f)))

(: text-lines (-> String (Listof String)))
(define (text-lines text)
  (for/list ([line (in-list (string-split text "\n" #:trim? #f))])
    (if (and (> (string-length line) 0) (char=? (string-ref line (sub1 (string-length line))) #\return))
        (substring line 0 (sub1 (string-length line)))
        line)))

(: data-line? (-> String Boolean))
(define (data-line? line)
  (and (> (string-length line) 0)
       (not (char=? (string-ref line 0) #\#))
       (not (string=? (string-trim line) ""))))

(: tsv-parse (-> String tsv))
(define (tsv-parse text)
  (define significant : (Listof String) (filter data-line? (text-lines text)))
  (when (null? significant)
    (fail "the file holds no header line"))
  (define header : Row (vector-map tsv-unescape (split-tabs (car significant))))
  (define width (vector-length header))
  (define rows : (Listof Row)
    (for/list : (Listof Row) ([line : String (in-list (cdr significant))]
                              [index : Natural (in-naturals 1)])
      (define fields (split-tabs line))
      (unless (= (vector-length fields) width)
        (fail "data row ~a has ~a field(s) where the header names ~a"
              index
              (vector-length fields)
              width))
      (vector-map tsv-unescape fields)))
  (tsv header rows))

(: tsv-column (-> tsv String Natural))
(define (tsv-column file name)
  (define header (tsv-header file))
  (let search : Natural ([index : Natural 0])
    (cond
      [(>= index (vector-length header)) (fail "the file has no column named `~a`" name)]
      [(string=? (string-trim (vector-ref header index)) name) index]
      [else (search (add1 index))])))

(: tsv-row-count (-> tsv Natural))
(define (tsv-row-count file)
  (length (tsv-rows file)))

(: tsv-field (-> Row Natural String))
(define (tsv-field row index)
  (vector-ref row index))

(: tsv-field-of (-> tsv Row String String))
(define (tsv-field-of file row name)
  (tsv-field row (tsv-column file name)))
