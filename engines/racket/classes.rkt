#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0


(require racket/list
         racket/match
         (prefix-in tables: "tables.rkt")
         "model.rkt"
         "style.rkt")

(provide classify
         classify-cluster
         math-class-of
         math-token-class
         construct-class?
         middle-dot-in-construct?
         folded-key
         script-of
         unified-ideograph?
         line-edge)

(define-type Key (Listof Integer))
(define-type Listing (Pairof Integer String))

(: line-edge Zero)
(define line-edge 0)

(: construct-class? (-> Integer Boolean))
(define (construct-class? value)
  (or (<= 20 value 25) (= value 28) (= value 29) (= value 30)))


(: listings-by-key (HashTable Key (Listof Listing)))
(define listings-by-key
  (let ([table : (HashTable Key (Listof Listing)) (make-hash)])
    (for ([row (in-list (reverse tables:appendix-a))])
      (hash-update! table
                    (tables:listing-key row)
                    (lambda ([rows : (Listof Listing)])
                      (cons (cons (tables:listing-class row) (tables:listing-remark-en row)) rows))
                    (lambda () '())))
    table))

(: folding-map (HashTable Integer Integer))
(define folding-map
  (let ([table : (HashTable Integer Integer) (make-hash)])
    (for ([one (in-list tables:folding)])
      (hash-set! table (tables:fold-source one) (tables:fold-target one)))
    table))

(: unified-ideograph? (-> Integer Boolean))
(define (unified-ideograph? scalar)
  (for/or ([range (in-list tables:ideographs)])
    (<= (tables:range-entry-first range) scalar (tables:range-entry-last range))))

(: script-of (-> Integer (Option String)))
(define (script-of scalar)
  (for/or ([range (in-list tables:scripts)])
    (and (<= (tables:script-range-first range) scalar (tables:script-range-last range))
         (tables:script-range-script range))))


(: contains? (-> String String Boolean))
(define (contains? text piece)
  (define limit (- (string-length text) (string-length piece)))
  (let search ([index 0])
    (cond
      [(> index limit) #f]
      [(string=? (substring text index (+ index (string-length piece))) piece) #t]
      [else (search (add1 index))])))

(: remark-frames (-> String (Option (Listof Frame))))
(define (remark-frames remark)
  (define proportional? (contains? remark "proportional"))
  (define half? (contains? remark "half-width"))
  (define quarter? (contains? remark "quarter em width"))
  (define third? (contains? remark "one third em width"))
  (cond
    [(or proportional? half? quarter? third?)
     (append (if half? '(half-em) '()) (if proportional? '(proportional) '()))]
    [else #f]))

(: remark-writing-mode (-> String (Option WritingMode)))
(define (remark-writing-mode remark)
  (cond
    [(contains? remark "used in horizontal composition") 'horizontal-tb]
    [(contains? remark "used in vertical composition") 'vertical-rl]
    [else #f]))

(: japanese-design? (-> Integer Boolean))
(define (japanese-design? value)
  (or (= value 1) (= value 2) (= value 5) (= value 6) (= value 7) (= value 19)))

(: mode-fits? (-> String WritingMode Boolean))
(define (mode-fits? remark writing-mode)
  (define mode (remark-writing-mode remark))
  (or (not mode) (eq? mode writing-mode)))

(: width-fits? (-> Integer String Frame Boolean))
(define (width-fits? value remark frame)
  (define frames (remark-frames remark))
  (and (if frames (and (memq frame frames) #t) #t)
       (not (and (eq? frame 'proportional) (japanese-design? value)))))

(: listing-available? (-> Integer String Frame WritingMode Boolean))
(define (listing-available? value remark frame writing-mode)
  (and (mode-fits? remark writing-mode) (width-fits? value remark frame)))


(: role-class (-> (Option Role) (Option Integer)))
(define (role-class role)
  (case role
    [(grouped-numeral decimal-point digit-group-separator) 24]
    [(unit-symbol) 25]
    [else #f]))

(: listings-of (-> Key (Listof Listing)))
(define (listings-of key)
  (define stated (hash-ref listings-by-key key (lambda () '())))
  (cond
    [(and (= (length key) 1) (unified-ideograph? (car key)) (not (assv 19 stated)))
     (append stated (list (cons 19 "")))]
    [else stated]))

(: classify (-> Key Frame WritingMode (Option Role) Style Integer))
(define (classify key frame writing-mode role style)
  (define stated (listings-of key))
  (cond
    [(null? stated) (unlisted-class frame style)]
    [else
     (define forced (role-class role))
     (define warichu
       (and (eq? role 'warichu-bracket)
            (cond
              [(assv 28 stated) 28]
              [(assv 29 stated) 29]
              [else #f])))
     (define available : (Listof Listing)
       (for/list : (Listof Listing) ([one : Listing (in-list stated)]
                                     #:when (listing-available? (car one) (cdr one) frame writing-mode))
         one))
     (define nearly : (Listof Listing)
       (for/list : (Listof Listing) ([one : Listing (in-list stated)]
                                     #:when (and (mode-fits? (cdr one) writing-mode)
                                                 (or (eq? frame 'proportional)
                                                     (not (equal? (remark-frames (cdr one))
                                                                  '(proportional))))))
         one))
     (define pool
       (cond
         [(and (eq? frame 'half-em) (assv 24 available))
          (filter (lambda ([one : Listing]) (not (= (car one) 19))) available)]
         [(not (null? available)) available]
         [(not (null? nearly)) nearly]
         [else stated]))
     (cond
       [(and warichu (assv warichu available)) warichu]
       [(and forced (assv forced available)) forced]
       [(and (answer-is? style "classification.grouped_numeral_qualification" "by-role")
             (not forced)
             (assv 24 available))
        27]
       [else (tie-break pool style)])]))

(: tie-break (-> (Listof Listing) Style Integer))
(define (tie-break pool style)
  (define classes
    (sort (remove-duplicates (map (lambda ([one : Listing]) (car one)) pool)) <))
  (define reachable (filter (lambda ([value : Integer]) (not (construct-class? value))) classes))
  (define chosen (if (null? reachable) classes reachable))
  (match chosen
    ['() (fail-input "internal.empty-classification")]
    [(cons first rest)
     (if (answer-is? style "classification.ambiguous_context" "highest-class")
         (for/fold ([highest : Integer first]) ([value : Integer (in-list rest)])
           (max highest value))
         first)]))

(: unlisted-class (-> Frame Style Integer))
(define (unlisted-class frame style)
  (cond
    [(answer-is? style "classification.unlisted_code_point" "ideographic") 19]
    [(eq? frame 'proportional) 27]
    [else 19]))


(: folded-key (-> String Key))
(define (folded-key text)
  (define raw : Key
    (for/list : Key ([character : Char (in-string text)]) (char->integer character)))
  (if (hash-has-key? listings-by-key raw)
      raw
      (for/list : Key ([scalar : Integer (in-list raw)])
        (hash-ref folding-map scalar (lambda () scalar)))))

(: math-class-of (-> Key (Option Integer)))
(define (math-class-of key)
  (for/or ([one (in-list (listings-of key))])
    (and (memv (car one) '(17 18)) (car one))))

(: math-token-class (-> String (Option Integer)))
(define (math-token-class text)
  (and (= (string-length text) 1) (math-class-of (folded-key text))))

(: classify-cluster (-> paragraph cluster Style Integer))
(define (classify-cluster para one style)
  (classify (folded-key (cluster-text para one))
            (cluster-frame-of para one)
            (paragraph-writing-mode para)
            (cluster-role one)
            style))

(: middle-dot-in-construct? (-> Integer (Option Role) Boolean))
(define (middle-dot-in-construct? value role)
  (and (= value 5) (memq role '(grouped-numeral unit-symbol formula)) #t))
