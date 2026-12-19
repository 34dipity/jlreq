#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require (for-syntax racket/base
                     racket/file
                     racket/path
                     compiler/cm-accomplice))

(provide embed-file)

(define-syntax (embed-file stx)
  (syntax-case stx ()
    [(_ relative)
     (let ([literal (syntax-e #'relative)]
           [source (syntax-source stx)])
       (unless (string? literal)
         (raise-syntax-error 'embed-file "expected a literal path string" stx #'relative))
       (unless (path? source)
         (raise-syntax-error 'embed-file
                             "the enclosing module has no source path to resolve against"
                             stx))
       (let ([absolute (simplify-path (build-path (path-only source) literal) #f)])
         (unless (file-exists? absolute)
           (raise-syntax-error 'embed-file (format "~a does not exist" absolute) stx #'relative))
         (register-external-file absolute)
         (datum->syntax stx
                        (string->immutable-string (file->string absolute #:mode 'binary))
                        stx)))]))
