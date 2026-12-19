#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

(require racket/list
         racket/match
         "arith.rkt"
         "json.rkt"
         (prefix-in tables: "tables.rkt"))

(provide Frame
         WritingMode
         Alignment
         BreakKind
         Role
         RubyKind
         ConstructKind
         StyleInput
         (struct-out extent)
         (struct-out cluster)
         (struct-out brk)
         (struct-out construct)
         (struct-out no-payload)
         (struct-out mark-payload)
         (struct-out count-payload)
         (struct-out furiwake-payload)
         (struct-out annotation-payload)
         (struct-out ruby-run-input)
         (struct-out ruby-payload)
         (struct-out shaped-value)
         (struct-out tab-stop)
         (struct-out paragraph)
         (struct-out parallel-area)
         parallel-width
         (struct-out page-grid)
         (struct-out block-heading)
         (struct-out inline-title)
         (struct-out endnote)
         (struct-out measured-block)
         (struct-out measured-document)
         (struct-out measured-note)
         (struct-out picture)
         (struct-out wrap-setting)
         (struct-out measured-table)
         parse-document
         recorded-page
         parse-request
         cluster-text
         cluster-size-of
         cluster-frame-of
         source-slice
         fail-input)

(: fail-input (-> String Any * Nothing))
(define (fail-input template . arguments)
  (raise (exn:fail (apply format template arguments) (current-continuation-marks))))

(define-type Frame (U 'full-em 'proportional 'half-em))
(define-type WritingMode (U 'horizontal-tb 'vertical-rl))
(define-type Alignment (U 'start 'center 'end 'justify))
(define-type BreakKind (U 'allowed 'mandatory 'discretionary))
(define-type Role
  (U 'text
     'decimal-point
     'digit-group-separator
     'sentence-medial
     'sentence-terminator
     'grouped-numeral
     'unit-symbol
     'quantity-symbol
     'formula
     'warichu-bracket))
(define-type TabAlignment (U 'start 'center 'end 'character))
(define-type RubyKind (U 'mono 'group 'jukugo))
(define-type ConstructKind
  (U 'ruby
     'tate-chu-yoko
     'warichu
     'formula
     'emphasis-dots
     'furiwake
     'jidori
     'reference-mark
     'script))
(define-type StyleInput (U 'jlreq-default String JsonObject))

(struct extent ([inline : Positive-Integer] [block : Positive-Integer]) #:transparent)

(struct cluster ([start : Natural]
                 [end : Natural]
                 [advance : Natural]
                 [size : (Option extent)]
                 [frame : (Option Frame)]
                 [role : (Option Role)])
  #:transparent)

(struct brk ([offset : Natural] [kind : BreakKind]) #:transparent)

(struct no-payload () #:transparent)
(struct mark-payload ([mark : Char]) #:transparent)
(struct count-payload ([cells : Positive-Integer]) #:transparent)
(struct furiwake-payload ([columns : Positive-Integer] [line-gap : Natural]) #:transparent)
(struct annotation-payload ([annotation : shaped-value] [subscript? : Boolean]) #:transparent)
(struct ruby-run-input ([base-start : Natural]
                        [base-end : Natural]
                        [annotation-start : Natural]
                        [annotation-end : Natural])
  #:transparent)
(struct ruby-payload ([kind : RubyKind]
                      [annotation : shaped-value]
                      [runs : (Listof ruby-run-input)])
  #:transparent)
(define-type ConstructPayload
  (U no-payload mark-payload count-payload furiwake-payload annotation-payload ruby-payload))
(struct construct ([kind : ConstructKind]
                   [start : Natural]
                   [end : Natural]
                   [payload : ConstructPayload])
  #:transparent)

(struct tab-stop ([position : Positive-Integer]
                  [alignment : TabAlignment]
                  [character : (Option Char)])
  #:transparent)

(struct paragraph
        ([source : Bytes]
         [size : extent]
         [frame : Frame]
         [clusters : (Vectorof cluster)]
         [line-extent : Positive-Integer]
         [breaks : (Listof brk)]
         [constructs : (Listof construct)]
         [tab-stops : (Listof tab-stop)]
         [first-line-indent : Integer]
         [alignment : (Option Alignment)]
         [widow-minimum : (Option Positive-Integer)]
         [writing-mode : WritingMode]
         [style : StyleInput])
        #:transparent)

(struct shaped-value ([source : Bytes]
                      [size : extent]
                      [frame : Frame]
                      [clusters : (Vectorof cluster)])
  #:transparent)

(struct missing () #:transparent)
(define absent (missing))

(: field (-> JsonObject Symbol (U Json missing)))
(define (field object name)
  (hash-ref object name (lambda () absent)))

(: present? (-> (U Json missing) Boolean : Json))
(define (present? value)
  (not (missing? value)))

(: closed! (-> String JsonObject (Listof Symbol) Void))
(define (closed! what object known)
  (for ([name (in-list (hash-keys object))])
    (unless (memq name known)
      (fail-input "~a states `~a`, which protocol v1 does not carry" what name))))

(: want-object (-> String Json JsonObject))
(define (want-object what value)
  (unless (json-object? value)
    (fail-input "~a is not a JSON object" what))
  value)

(: want-array (-> String Json (Listof Json)))
(define (want-array what value)
  (unless (list? value)
    (fail-input "~a is not a JSON array" what))
  value)

(: want-string (-> String Json String))
(define (want-string what value)
  (unless (string? value)
    (fail-input "~a is not a string" what))
  value)

(: want-integer (-> String Json Integer))
(define (want-integer what value)
  (unless (integer? value)
    (fail-input "~a is not an integer" what))
  value)

(: want-enum (All (Choice) (-> String Json (Listof (Pairof String Choice)) Choice)))
(define (want-enum what value permitted)
  (define text (want-string what value))
  (define found (assoc text permitted))
  (unless found
    (fail-input "~a is `~a`, which is not one of the values protocol v1 states" what text))
  (cdr found))

(: want-i32 (-> String Json Integer))
(define (want-i32 what value)
  (define number (want-integer what value))
  (unless (i32? number)
    (fail-input "~a is ~a, outside the i32 range the schema states" what number))
  number)

(: want-non-negative (-> String Json Natural))
(define (want-non-negative what value)
  (define number (want-i32 what value))
  (when (negative? number)
    (fail-input "~a is ~a, and the schema states a non-negative number" what number))
  (assert number exact-nonnegative-integer?))

(: want-positive (-> String Json Positive-Integer))
(define (want-positive what value)
  (define number (want-i32 what value))
  (unless (positive? number)
    (fail-input "~a is ~a, and the schema states a positive number" what number))
  (assert number exact-positive-integer?))

(: want-offset (-> String Json Natural))
(define (want-offset what value)
  (define number (want-integer what value))
  (when (negative? number)
    (fail-input "~a is ~a, and an offset is not negative" what number))
  (assert number exact-nonnegative-integer?))

(: frames (Listof (Pairof String Frame)))
(define frames '(("full-em" . full-em) ("proportional" . proportional) ("half-em" . half-em)))
(: writing-modes (Listof (Pairof String WritingMode)))
(define writing-modes '(("horizontal-tb" . horizontal-tb) ("vertical-rl" . vertical-rl)))

(struct parallel-area ([edge : String] [em : Positive-Integer] [measure : Positive-Integer]
                       [line-gap : Natural] [note-gap : Natural] [clearance : Natural]
                       [spread? : Boolean]) #:transparent)

(: parallel-width (-> (Option parallel-area) Natural))
(define (parallel-width area)
  (if area (+ (parallel-area-measure area) (parallel-area-clearance area)) 0))

(: parse-parallel-area (-> JsonObject Boolean Positive-Integer Positive-Integer (Option parallel-area)))
(define (parse-parallel-area page vertical? em across)
  (and (hash-has-key? page 'parallel_area)
       (let ([area (want-object "parallel_area" (require-field page 'parallel_area))])
         (closed! "parallel_area" area '(edge em characters_per_line line_gap note_gap clearance adjustment))
         (define edge (want-string "edge" (require-field area 'edge)))
         (unless (member edge (if vertical? '("head" "foot") '("right" "fore-edge")))
           (fail-input "parallel edge"))
         (define cell (want-positive "em" (require-field area 'em)))
         (define count (want-positive "characters_per_line" (require-field area 'characters_per_line)))
         (define (gap [key : Symbol] [default : Natural]) : Natural
           (if (hash-has-key? area key)
               (want-non-negative (symbol->string key) (require-field area key))
               default))
         (define leading (gap 'line_gap (quotient (add1 cell) 2)))
         (define between (gap 'note_gap leading))
         (define clearance (gap 'clearance (* 2 em)))
         (define adjustment (if (hash-has-key? area 'adjustment) (require-field area 'adjustment) "page"))
         (unless (or (equal? adjustment "page") (and vertical? (equal? adjustment "spread")))
           (fail-input "parallel adjustment"))
         (define measure (* cell count))
         (unless (and (< cell em) (i32? (+ across measure clearance)))
           (fail-input "parallel size"))
         (parallel-area edge cell measure leading between clearance (equal? adjustment "spread")))))

(struct page-grid ([width : Positive-Integer] [height : Positive-Integer]
                   [measure : Positive-Integer] [mode : WritingMode]
                   [em : Positive-Integer] [lines : Positive-Integer] [columns : Positive-Integer]
                   [line-step : Positive-Integer] [column-step : Positive-Integer]
                   [orphans : Positive-Integer] [widows : Positive-Integer]
                   [band : (Option parallel-area)] [labels : (Option JsonObject)]) #:transparent)

(: grid-span (-> Positive-Integer Positive-Integer Natural Positive-Integer))
(define (grid-span cell count gap)
  (define result (+ (* cell count) (* (sub1 count) gap)))
  (unless (i32? result) (fail-input "page dimension exceeds i32"))
  result)

(: page-labels (-> JsonObject (Option JsonObject)))
(define (page-labels page)
  (and (hash-has-key? page 'labels)
       (let ([copy (want-object "labels" (require-field page 'labels))])
         (closed! "labels" copy '(odd_head even_head page_number head_position number_position
                                   gap inset pair_spacing number_clearance
                                   omit_heads_on omit_numbers_on bottom_center_numbers_on))
         (for ([key (in-list '(omit_heads_on omit_numbers_on bottom_center_numbers_on))]
               #:when (hash-has-key? copy key))
           (define seen : (Mutable-HashTable Positive-Integer Boolean) (make-hash))
           (for ([v (in-list (want-array "page numbers" (require-field copy key)))])
             (define page (want-positive "physical page" v))
             (when (hash-has-key? seen page) (fail-input "repeated page number"))
             (hash-set! seen page #t)))
         (for ([name (in-list '(head_position number_position))] #:when (hash-has-key? copy name))
           (unless (member (require-field copy name)
                           '("top-outer" "top-center" "bottom-outer" "bottom-center" "fore-edge"))
             (fail-input "invalid label edge")))
         (when (hash-has-key? copy 'gap) (want-non-negative "gap" (require-field copy 'gap)))
         (when (and (hash-has-key? copy 'inset) (not (boolean? (require-field copy 'inset))))
           (fail-input "invalid label inset"))
         (when (and (hash-has-key? copy 'pair_spacing)
                    (not (member (require-field copy 'pair_spacing) '("double" "one-and-half"))))
           (fail-input "invalid label spacing"))
         (when (and (hash-has-key? copy 'number_clearance)
                    (not (member (require-field copy 'number_clearance) '("adjacent" "overlap"))))
           (fail-input "invalid number clearance"))
         (unless (or (hash-has-key? copy 'odd_head)
                     (and (not (hash-has-key? copy 'even_head)) (hash-has-key? copy 'page_number)))
           (fail-input "missing running head"))
         (for ([name (in-list '(odd_head even_head))] #:when (hash-has-key? copy name))
           (define title (want-object "head" (require-field copy name)))
           (closed! "head" title '(text size))
           (identifier title 'text)
           (parse-size "head" (require-field title 'size)))
         (when (hash-has-key? copy 'page_number)
           (parse-size "page number" (require-field copy 'page_number)))
         copy)))

(: recorded-page (-> JsonObject (Option page-grid)))
(define (recorded-page request)
  (and (hash-has-key? request 'page)
       (parse-page request (want-enum "writing_mode" (require-field request 'writing_mode) writing-modes) #f)))

(: parse-page (-> JsonObject WritingMode (Option Positive-Integer) page-grid))
(define (parse-page request mode line)
  (define body
    (measured-field line "invalid page"
      (lambda ()
        (define page (want-object "page" (require-field request 'page)))
        (closed! "page" page '(em characters_per_line lines_per_column columns line_gap column_gap
                              parallel_area orphan_minimum_lines widow_minimum_lines labels))
        page)))
  (define (count [name : Symbol]) : Positive-Integer
    (measured-field line (format "invalid page ~a" name)
      (lambda () (want-positive (symbol->string name) (require-field body name)))))
  (define (gap [name : Symbol]) : Natural
    (measured-field line (format "invalid page ~a" name)
      (lambda () (want-non-negative (symbol->string name) (require-field body name)))))
  (define em (count 'em))
  (define characters (count 'characters_per_line))
  (define lines (count 'lines_per_column))
  (define columns (count 'columns))
  (define line-gap (gap 'line_gap))
  (define column-gap (gap 'column_gap))
  (define (minimum [name : Symbol]) : Positive-Integer
    (measured-field line (format "invalid page ~a" name)
      (lambda ()
        (define value (field body name))
        (if (present? value) (want-count (symbol->string name) value) 1))))
  (define dimensions
    (measured-field line "page dimension exceeds i32"
      (lambda ()
        (define measure (grid-span em characters 0))
        (list measure (grid-span measure columns column-gap) (grid-span em lines line-gap)))))
  (define vertical? (eq? mode 'vertical-rl))
  (define orphans (minimum 'orphan_minimum_lines))
  (define widows (minimum 'widow_minimum_lines))
  (define band
    (measured-field line "invalid parallel note area"
      (lambda () (parse-parallel-area body vertical? em (cadr dimensions)))))
  (define inline (+ (cadr dimensions) (parallel-width band)))
  (define block (caddr dimensions))
  (page-grid (if vertical? block inline) (if vertical? inline block) (car dimensions) mode
             em lines columns (+ em line-gap) (+ (car dimensions) column-gap)
             orphans widows band
             (measured-field line "invalid page labels" (lambda () (page-labels body)))))

(struct block-heading ([span : Positive-Integer] [move-even? : Boolean] [boundary : String]
                       [columns : (Option Positive-Integer)] [first : (Option Natural)]) #:transparent)
(struct inline-title ([cut? : Boolean] [gap : (Option Natural)] [spacing : (Option (Pairof Natural Natural))]
                      [compact? : Boolean]) #:transparent)
(struct endnote ([target : String] [offset : Natural] [cells : (Option Positive-Integer)]
                 [indent : Positive-Integer] [gap-override : (Option Natural)]) #:transparent)
(struct measured-block ([id : String] [text : paragraph] [heading : (Option (U block-heading inline-title))]
                        [note : (Option endnote)]) #:transparent)
(struct measured-note ([block : measured-block] [target : String] [offset : Natural] [inset : Natural] [parallel? : Boolean]) #:transparent)
(struct wrap-setting ([side : String] [gap : (Option Natural)] [least : Positive-Integer]) #:transparent)
(struct picture ([id : String] [target : String] [offset : Natural] [size : extent]
                 [inside : Positive-Integer] [outside : Positive-Integer] [wrap : (Option wrap-setting)]) #:transparent)
(struct measured-table ([id : String] [target : String] [offset : Natural] [width : Positive-Integer]
                        [caption : Integer] [header : Integer] [rows : (Listof Positive-Integer)]
                        [gap : (Option Natural)] [every? : Boolean] [both? : Boolean]) #:transparent)
(struct measured-document ([grid : (Option page-grid)] [blocks : (Listof measured-block)]
                           [notes : (Listof measured-note)] [pictures : (Listof picture)]
                           [tables : (Listof measured-table)]) #:transparent)

(: bad-field (-> (Option Positive-Integer) String Nothing))
(define (bad-field line reason)
  (if line (fail-input "line ~a: ~a" line reason) (fail-input "~a" reason)))

(: identifier (-> JsonObject Symbol String))
(define (identifier body name)
  (define value (want-string (symbol->string name) (require-field body name)))
  (when (string=? value "") (fail-input "empty identifier"))
  value)

(: parse-block (-> Json String Positive-Integer (Option Positive-Integer) (-> StyleInput Void) measured-block))
(define (parse-block value mode measure line check-style)
  (define body (measured-field line "invalid block" (lambda () (want-object "block" value))))
  (define note
    (and (equal? (hash-ref body 'kind (lambda () #f)) "endnote")
         (measured-field line "invalid endnote"
           (lambda ()
             (closed! "endnote" body '(id kind text anchor continuation_indent line_gap first_line_characters))
             (define mark (want-object "anchor" (require-field body 'anchor)))
             (closed! "anchor" mark '(block_id offset))
             (define cells
               (and (hash-has-key? body 'first_line_characters)
                    (want-positive "first_line_characters" (require-field body 'first_line_characters))))
             (define indent (want-positive "continuation_indent" (hash-ref body 'continuation_indent (lambda () 2))))
             (when (> indent 2) (fail-input "invalid endnote indent"))
             (endnote (identifier mark 'block_id) (want-offset "offset" (require-field mark 'offset)) cells indent
                      (and (hash-has-key? body 'line_gap) (want-non-negative "line_gap" (require-field body 'line_gap))))))))
  (define heading : (Option (U block-heading inline-title))
    (measured-field line "invalid block"
      (lambda ()
        (cond
          [note #f]
          [(equal? (require-field body 'kind) "paragraph")
           (closed! "paragraph" body '(id kind text))
           #f]
          [(member (require-field body 'kind) '("run-in-heading" "cut-in-heading"))
           (define cut? (equal? (require-field body 'kind) "cut-in-heading"))
           (closed! "heading" body (if cut? '(id kind text gap spacing compact_foot) '(id kind text gap)))
           (define compact (hash-ref body 'compact_foot (lambda () #f)))
           (unless (boolean? compact) (fail-input "invalid compact_foot"))
           (define spacing
             (and (hash-has-key? body 'spacing)
                  (let ([parts (want-object "spacing" (require-field body 'spacing))])
                    (closed! "spacing" parts '(indent line_gap))
                    (cons (want-non-negative "indent" (require-field parts 'indent))
                          (want-non-negative "line_gap" (require-field parts 'line_gap))))))
           (inline-title cut? (and (hash-has-key? body 'gap) (want-non-negative "gap" (require-field body 'gap)))
                         spacing compact)]
          [(equal? (require-field body 'kind) "heading")
           (closed! "heading" body '(id kind text line_span column_span first_column even_page_end break_before))
           (define move (hash-ref body 'even_page_end (lambda () "keep")))
           (unless (or (equal? move "move") (equal? move "keep")) (fail-input "invalid heading option"))
           (define boundary (want-string "break_before" (hash-ref body 'break_before (lambda () "auto"))))
           (unless (member boundary '("auto" "column" "page" "recto" "verso")) (fail-input "invalid heading start"))
           (define columns (and (hash-has-key? body 'column_span) (want-positive "column_span" (require-field body 'column_span))))
           (define first (and (hash-has-key? body 'first_column) (want-non-negative "first_column" (require-field body 'first_column))))
           (when (or (and columns (< columns 2)) (and first (not columns))) (fail-input "invalid column span"))
           (block-heading (want-positive "line_span" (require-field body 'line_span)) (equal? move "move") boundary columns first)]
          [else (fail-input "unknown block kind")]))))
  (define id (measured-field line "invalid block id" (lambda () (identifier body 'id))))
  (define text
    (measured-field line "invalid block text"
      (lambda ()
        (define content (want-object "text" (require-field body 'text)))
        (when (or (hash-has-key? content 'line_extent) (hash-has-key? content 'writing_mode))
          (fail-input "conflicting document settings"))
        content)))
  (define request : JsonObject (hash-set (hash-set text 'line_extent measure) 'writing_mode mode))
  (define content (paragraph-fields request line check-style #t))
  (when (and note (zero? (bytes-length (paragraph-source content)))) (bad-field line "invalid endnote"))
  (measured-block id content heading note))

(: parse-note (-> Json (Option page-grid) (Option Positive-Integer) (-> StyleInput Void) measured-note))
(define (parse-note value grid line check-style)
  (define side? (and (json-object? value) (equal? (hash-ref value 'kind #f) "sidenote")))
  (define parallel? (and (json-object? value) (equal? (hash-ref value 'kind #f) "parallel")))
  (define invalid (cond [parallel? "invalid parallel note"] [side? "invalid sidenote"] [else "invalid footnote"]))
  (define area (and parallel? grid (page-grid-band grid)))
  (unless (and grid (if parallel? area (eq? (page-grid-mode grid) (if side? 'vertical-rl 'horizontal-tb))))
    (bad-field line (cond [parallel? "a parallel note requires a reserved area on the page"]
                          [side? "a sidenote requires a vertical page"]
                          [else "a footnote requires a horizontal page"])))
  (match-define (list id target index text em)
    (measured-field line invalid
      (lambda ()
        (define note (want-object "note" value))
        (closed! "note" note '(kind id text anchor))
        (define kind (cond [parallel? "parallel"] [side? "sidenote"] [else "footnote"]))
        (unless (equal? (require-field note 'kind) kind) (fail-input "invalid note kind"))
        (define anchor (want-object "anchor" (require-field note 'anchor)))
        (closed! "anchor" anchor '(block_id offset))
        (define text (want-object "footnote text" (require-field note 'text)))
        (define dims (want-object "size" (require-field text 'size)))
        (list (identifier note 'id) (identifier anchor 'block_id)
              (want-offset "offset" (require-field anchor 'offset))
              text (want-positive "inline" (require-field dims 'inline))))))
  (when (and area (not (= (parallel-area-em area) em))) (bad-field line invalid))
  (define measure (if area (parallel-area-measure area) (page-grid-measure grid)))
  (define inset (remainder measure em))
  (define block (parse-block (hasheq 'kind "paragraph" 'id id 'text text)
                             (symbol->string (page-grid-mode grid)) (max 1 (- measure inset)) line check-style))
  (when (zero? (vector-length (paragraph-clusters (measured-block-text block))))
    (bad-field line invalid))
  (measured-note block target index inset parallel?))

(: parse-picture (-> Json picture))
(define (parse-picture value)
  (define obj (want-object "illustration" value))
  (closed! "illustration" obj '(id size anchor weight wrap))
  (define key (want-string "illustration id" (require-field obj 'id)))
  (when (zero? (string-length key)) (fail-input "illustration id must be non-empty"))
  (define anchor (want-object "anchor" (require-field obj 'anchor)))
  (closed! "anchor" anchor '(block_id offset))
  (define target (identifier anchor 'block_id))
  (define byte-index (want-offset "offset" (require-field anchor 'offset)))
  (define dims (parse-size "illustration" (require-field obj 'size)))
  (define weights (want-array "illustration weight" (hash-ref obj 'weight (lambda () '(2 1)))))
  (unless (= (length weights) 2) (fail-input "expected two illustration weights"))
  (define wrap
    (and (hash-has-key? obj 'wrap)
         (let* ([opts (want-object "wrap" (require-field obj 'wrap))]
                [side (want-string "side" (require-field opts 'side))])
           (closed! "wrap" opts '(side gap minimum_cells))
           (unless (member side '("inline-start" "inline-end")) (fail-input "invalid illustration side"))
           (wrap-setting side (and (hash-has-key? opts 'gap) (want-non-negative "gap" (require-field opts 'gap)))
                         (want-positive "minimum_cells" (hash-ref opts 'minimum_cells (lambda () 9)))))))
  (picture key target byte-index dims (want-positive "inside" (car weights)) (want-positive "outside" (cadr weights)) wrap))

(: parse-table (-> Json measured-table))
(define (parse-table value)
  (define obj (want-object "table" value))
  (closed! "table" obj '(id anchor inline caption header rows gap repeat_header split_rule))
  (define id (want-string "table id" (require-field obj 'id)))
  (when (zero? (string-length id)) (fail-input "table id must be non-empty"))
  (define mark (want-object "anchor" (require-field obj 'anchor)))
  (closed! "anchor" mark '(block_id offset))
  (define target (identifier mark 'block_id))
  (define byte-index (want-offset "offset" (require-field mark 'offset)))
  (define width (want-positive "inline" (require-field obj 'inline)))
  (define (depths [key : Symbol]) : (Listof Positive-Integer)
    (for/list : (Listof Positive-Integer) ([item (in-list (want-array "rows" (hash-ref obj key (lambda () '()))))])
      (want-positive "row depth" item)))
  (define row-depths (depths 'rows))
  (when (null? row-depths) (fail-input "a table needs a data row"))
  (define gap (and (hash-has-key? obj 'gap) (want-non-negative "gap" (require-field obj 'gap))))
  (define (alternative? [key : Symbol] [default : String] [alternative : String]) : Boolean
    (define choice (want-string (symbol->string key) (hash-ref obj key (lambda () default))))
    (unless (or (string=? choice default) (string=? choice alternative)) (fail-input "invalid table choice"))
    (string=? choice alternative))
  (measured-table id target byte-index width (apply + (depths 'caption)) (apply + (depths 'header)) row-depths gap
                  (alternative? 'repeat_header "page" "every") (alternative? 'split_rule "continuation" "both")))

(: parse-document (->* (JsonObject) ((Option Positive-Integer) (-> StyleInput Void) (-> paragraph Void)) measured-document))
(define (parse-document request [line #f] [check-style void] [check-tabs void])
  (measured-field line "unexpected document field"
    (lambda () (closed! "document" request '(writing_mode page line_extent blocks notes illustrations tables))))
  (define mode
    (measured-field line (if (string? (field request 'writing_mode))
                             "invalid writing_mode" "writing_mode must be a string")
      (lambda () (want-enum "writing_mode" (require-field request 'writing_mode) writing-modes))))
  (when (equal? (hash-has-key? request 'page) (hash-has-key? request 'line_extent))
    (measured-field line "expected a page grid or a line extent"
      (lambda () (fail-input "expected a page grid or a line extent"))))
  (define grid (and (hash-has-key? request 'page) (parse-page request mode line)))
  (define measure
    (if grid (page-grid-measure grid)
        (measured-field line "invalid line_extent"
          (lambda () (want-positive "line_extent" (require-field request 'line_extent))))))
  (define (items [name : Symbol]) : (Listof Json)
    (measured-field line (format "invalid ~a" name)
      (lambda ()
        (want-array (symbol->string name)
                    (if (eq? name 'blocks) (require-field request name)
                        (hash-ref request name (lambda () '())))))))
  (define blocks
    (for/list : (Listof measured-block) ([value (in-list (items 'blocks))])
      (parse-block value (symbol->string mode) measure line check-style)))
  (define notes
    (for/list : (Listof measured-note) ([item (in-list (items 'notes))])
      (parse-note item grid line check-style)))
  (define pictures
    (for/list : (Listof picture) ([item (in-list (items 'illustrations))])
      (unless grid (bad-field line "an illustration requires a page"))
      (measured-field line "invalid illustration" (lambda () (parse-picture item)))))
  (define tables
    (for/list : (Listof measured-table) ([item (in-list (items 'tables))])
      (unless grid (bad-field line "a table requires a page"))
      (measured-field line "invalid table" (lambda () (parse-table item)))))
  (when (and (not grid) (ormap measured-block-heading blocks))
    (bad-field line "a block heading needs a page grid"))
  (define ends (ormap measured-block-note blocks))
  (when (and (not grid) ends) (bad-field line "an endnote needs a page grid"))
  (define seen : (HashTable String Boolean) (make-hash))
  (define anchors : (HashTable (Pairof String Natural) Boolean) (make-hash))
  (for ([one (in-list blocks)])
    (define key (measured-block-id one))
    (when (hash-has-key? seen key) (fail-input "duplicate block identifier"))
    (hash-set! seen key #t))
  (for ([note (in-list notes)])
    (define key (measured-block-id (measured-note-block note)))
    (when (hash-has-key? seen key) (fail-input "duplicate block identifier"))
    (hash-set! seen key #t))
  (for ([pic (in-list pictures)])
    (when (hash-has-key? seen (picture-id pic)) (fail-input "duplicate block identifier"))
    (hash-set! seen (picture-id pic) #t))
  (for ([item (in-list tables)])
    (when (hash-has-key? seen (measured-table-id item)) (fail-input "duplicate block identifier"))
    (hash-set! seen (measured-table-id item) #t))
  (when (or ends (pair? notes) (pair? pictures) (pair? tables))
    (for ([one (in-list blocks)])
      (define note (measured-block-note one))
      (cond
        [note
         (unless (hash-has-key? anchors (cons (endnote-target note) (endnote-offset note)))
           (fail-input "an endnote must reference the start of an earlier body cluster"))]
        [(not (measured-block-heading one))
         (for ([item (in-vector (paragraph-clusters (measured-block-text one)))])
           (hash-set! anchors (cons (measured-block-id one) (cluster-start item)) #t))])))
  (for ([pic (in-list pictures)])
    (unless (hash-has-key? anchors (cons (picture-target pic) (picture-offset pic)))
      (fail-input "an illustration must reference the start of a body cluster")))
  (for ([item (in-list tables)])
    (unless (hash-has-key? anchors (cons (measured-table-target item) (measured-table-offset item)))
      (fail-input "a table must reference the start of a body cluster")))
  (for ([note (in-list notes)])
    (unless (hash-has-key? anchors (cons (measured-note-target note) (measured-note-offset note)))
      (fail-input (cond [(measured-note-parallel? note) "a parallel note must reference the start of a body cluster"]
                        [(eq? mode 'vertical-rl) "a sidenote must reference the start of a body cluster"]
                        [else "a footnote must reference the start of a body cluster"]))))
  (for ([block (in-list blocks)])
    (check-tabs (validate-paragraph (measured-block-text block))))
  (for ([note (in-list notes)])
    (check-tabs (validate-paragraph (measured-block-text (measured-note-block note)))))
  (measured-document grid blocks notes pictures tables))

(: alignments (Listof (Pairof String Alignment)))
(define alignments '(("start" . start) ("center" . center) ("end" . end) ("justify" . justify)))
(: break-kinds (Listof (Pairof String BreakKind)))
(define break-kinds '(("allowed" . allowed) ("mandatory" . mandatory) ("discretionary" . discretionary)))
(: roles (Listof (Pairof String Role)))
(define roles
  '(("text" . text)
    ("decimal-point" . decimal-point)
    ("digit-group-separator" . digit-group-separator)
    ("sentence-medial" . sentence-medial)
    ("sentence-terminator" . sentence-terminator)
    ("grouped-numeral" . grouped-numeral)
    ("unit-symbol" . unit-symbol)
    ("quantity-symbol" . quantity-symbol)
    ("formula" . formula)
    ("warichu-bracket" . warichu-bracket)))
(: tab-alignments (Listof (Pairof String TabAlignment)))
(define tab-alignments '(("start" . start) ("center" . center) ("end" . end) ("character" . character)))
(: ruby-kinds (Listof (Pairof String RubyKind)))
(define ruby-kinds '(("mono" . mono) ("group" . group) ("jukugo" . jukugo)))

(: parse-size (-> String Json extent))
(define (parse-size what value)
  (define object (want-object what value))
  (closed! what object '(inline block))
  (define inline (field object 'inline))
  (define block (field object 'block))
  (unless (present? inline) (fail-input "~a does not state inline" what))
  (unless (present? block) (fail-input "~a does not state block" what))
  (extent (want-positive (format "~a inline" what) inline)
          (want-positive (format "~a block" what) block)))

(: parse-range (-> String Json Natural (Values Natural Natural)))
(define (parse-range what value limit)
  (match (want-array what value)
    [(list start-value end-value)
     (define start (want-offset what start-value))
     (define end (want-offset what end-value))
     (when (> start end)
       (fail-input "~a runs backwards" what))
     (when (> end limit)
       (fail-input "~a ends at ~a, past the ~a byte(s) of source" what end limit))
     (values start end)]
    [_ (fail-input "~a is not a pair of offsets" what)]))

(: measured-field (All (A) (-> (Option Positive-Integer) String (-> A) A)))
(define (measured-field line reason read)
  (if line
      (with-handlers ([exn:fail? (lambda ([_e : exn:fail]) (fail-input "line ~a: ~a" line reason))])
        (read))
      (read)))

(: input-size (-> JsonObject (Option Positive-Integer) extent))
(define (input-size body line)
  (define dimensions
    (measured-field line "invalid request size"
      (lambda ()
        (define size (want-object "size" (require-field body 'size)))
        (closed! "size" size '(inline block))
        size)))
  (define (read [name : Symbol] [reason : String]) : Positive-Integer
    (measured-field line reason
      (lambda () (want-positive reason (require-field dimensions name)))))
  (extent (read 'inline "invalid size inline") (read 'block "invalid size block")))

(: measured-clusters (-> JsonObject Bytes (Vectorof cluster)))
(define (measured-clusters body source)
  (define limit (bytes-length source))
  (define entries
    (for/vector : (Vectorof cluster) ([one : Json (in-list (want-array "clusters" (require-field body 'clusters)))]
                                      [index : Natural (in-naturals)])
      (parse-cluster index one limit)))
  (define end
    (for/fold ([offset : Natural 0]) ([item (in-vector entries)])
      (define last (cluster-end item))
      (unless (and (= offset (cluster-start item)) (< offset last) (utf8-boundary? source last))
        (fail-input "invalid measured range"))
      last))
  (unless (= end limit) (fail-input "incomplete source coverage"))
  entries)

(: parse-request (->* (JsonObject) ((Option Positive-Integer) (-> StyleInput Void)) paragraph))
(define (parse-request body [line #f] [check-style void])
  (validate-paragraph (paragraph-fields body line check-style #f)))

(: paragraph-fields (-> JsonObject (Option Positive-Integer) (-> StyleInput Void) Boolean paragraph))
(define (paragraph-fields body line check-style document?)
  (measured-field line "unexpected request field"
    (lambda ()
      (closed! "the request" body
               '(source size frame clusters line_extent breaks constructs tab_stops first_line_indent
                        alignment widow_minimum_clusters writing_mode style))))
  (define source
    (measured-field line "request source must be a string"
      (lambda () (string->bytes/utf-8 (want-string "source" (require-field body 'source))))))
  (define limit (bytes-length source))
  (define size (input-size body line))
  (define frame
    (measured-field line "invalid request frame"
      (lambda () (want-enum "frame" (require-field body 'frame) frames))))
  (define clusters
    (measured-field line "invalid request clusters" (lambda () (measured-clusters body source))))
  (define line-extent
    (measured-field line "invalid line_extent"
      (lambda () (want-positive "line_extent" (require-field body 'line_extent)))))
  (define breaks : (Listof brk)
    (measured-field line "invalid breaks"
      (lambda ()
        (define stated (field body 'breaks))
        (for/list : (Listof brk) ([one : Json (in-list (if (present? stated) (want-array "breaks" stated) '()))])
          (define point (parse-break one limit))
          (define offset (brk-offset point))
          (when (and line (not (and (< 0 offset limit) (utf8-boundary? source offset))))
            (fail-input "expected a break inside the source"))
          point))))
  (define constructs : (Listof construct)
    (measured-field line "invalid constructs"
      (lambda ()
        (define stated (field body 'constructs))
        (for/list : (Listof construct) ([one : Json (in-list (if (present? stated) (want-array "constructs" stated) '()))])
          (define item (parse-construct one source document?))
          (when (and line
                     (not (and (< (construct-start item) (construct-end item))
                               (utf8-boundary? source (construct-start item))
                               (utf8-boundary? source (construct-end item)))))
            (fail-input "expected a nonempty UTF-8 range"))
          item))))
  (define stops : (Listof tab-stop)
    (measured-field line "invalid tab_stops"
      (lambda ()
        (define stated (field body 'tab_stops))
        (for/list : (Listof tab-stop) ([one : Json (in-list (if (present? stated) (want-array "tab_stops" stated) '()))])
          (parse-stop one)))))
  (define indent
    (measured-field line "invalid first_line_indent"
      (lambda ()
        (define stated (field body 'first_line_indent))
        (define value (if (present? stated) (want-i32 "first_line_indent" stated) 0))
        (when (and line (not (<= 0 value (sub1 line-extent))))
          (fail-input "indent outside the measure"))
        value)))
  (define alignment : (Option Alignment)
    (measured-field line "invalid alignment"
      (lambda ()
        (define stated (field body 'alignment))
        (and (present? stated) (want-enum "alignment" stated alignments)))))
  (define widow : (Option Positive-Integer)
    (measured-field line "invalid widow_minimum_clusters"
      (lambda ()
        (define stated (field body 'widow_minimum_clusters))
        (and (present? stated) (want-count "widow_minimum_clusters" stated)))))
  (define stated-mode (field body 'writing_mode))
  (define writing-mode : WritingMode
    (measured-field line (if (string? stated-mode) "invalid writing_mode" "writing_mode must be a string")
      (lambda ()
        (if (present? stated-mode) (want-enum "writing_mode" stated-mode writing-modes) 'horizontal-tb))))
  (define style : StyleInput
    (measured-field line "invalid style"
      (lambda ()
        (define stated (field body 'style))
        (cond
          [(not (present? stated)) 'jlreq-default]
          [(or (string? stated) (json-object? stated)) (check-style stated) stated]
          [else (fail-input "style is neither a profile name nor an object")]))))
  (paragraph source size frame clusters line-extent breaks constructs stops indent alignment widow
             writing-mode style))

(: validate-annotation (-> construct Void))
(define (validate-annotation item)
  (define payload (construct-payload item))
  (define annotation
    (cond
      [(ruby-payload? payload) (ruby-payload-annotation payload)]
      [(annotation-payload? payload) (annotation-payload-annotation payload)]
      [else #f]))
  (when annotation
    (validate-clusters "the annotation"
                       (shaped-value-source annotation)
                       (shaped-value-frame annotation)
                       (shaped-value-clusters annotation)))
  (when (ruby-payload? payload) (validate-ruby-runs item payload)))

(: validate-paragraph (-> paragraph paragraph))
(define (validate-paragraph para)
  (when (or (< (paragraph-first-line-indent para) 0)
            (>= (paragraph-first-line-indent para) (paragraph-line-extent para)))
    (fail-input "input.invalid-indent: first_line_indent must be non-negative and smaller than line_extent"))
  (validate-clusters "the paragraph"
                     (paragraph-source para)
                     (paragraph-frame para)
                     (paragraph-clusters para))
  (for-each validate-annotation (paragraph-constructs para))
  (validate-construct-shapes para)
  (validate-nesting para)
  (validate-break-boundaries para)
  (validate-distinct-breaks para)
  (validate-furiwake-splits para)
  para)

(: utf8-boundary? (-> Bytes Natural Boolean))
(define (utf8-boundary? source offset)
  (with-handlers ([exn:fail? (lambda ([_raised : exn:fail]) #f)])
    (bytes->string/utf-8 (subbytes source 0 offset))
    #t))

(: splits-appendix-pair? (-> Bytes Integer Boolean))
(define (splits-appendix-pair? source offset)
  (define-values (before after)
    (let walk : (Values (Option Integer) (Option Integer))
      ([characters : (Listof Char) (string->list (bytes->string/utf-8 source))]
       [cursor : Natural 0]
       [before : (Option Integer) #f]
       [after : (Option Integer) #f])
      (cond
        [(null? characters) (values before after)]
        [else
         (define character (car characters))
         (define width (bytes-length (string->bytes/utf-8 (string character))))
         (define next (+ cursor width))
         (walk (cdr characters)
               next
               (if (= next offset) (char->integer character) before)
               (if (= cursor offset) (char->integer character) after))])))
  (and before after (hash-has-key? tables:appendix-a-keys (list before after))))

(: cluster-boundaries (-> Bytes (Vectorof cluster) (Immutable-HashTable Integer Boolean)))
(define (cluster-boundaries source clusters)
  (define found : (Immutable-HashTable Integer Boolean)
    (for/fold ([found : (Immutable-HashTable Integer Boolean)
                       (hash-set (hasheqv 0 #t) (bytes-length source) #t)])
              ([held : cluster (in-vector clusters)])
      (hash-set found (cluster-start held) #t)))
  (for/fold ([kept : (Immutable-HashTable Integer Boolean) found])
            ([offset : Integer (in-hash-keys found)])
    (if (splits-appendix-pair? source offset) (hash-remove kept offset) kept)))

(: validate-clusters (-> String Bytes Frame (Vectorof cluster) Void))
(define (validate-clusters what source default-frame clusters)
  (when (and (zero? (bytes-length source)) (positive? (vector-length clusters)))
    (fail-input "~a has clusters over an empty source" what))
  (when (and (positive? (bytes-length source)) (zero? (vector-length clusters)))
    (fail-input "~a leaves its source uncovered" what))
  (define cursor
    (for/fold ([cursor : Natural 0])
              ([held : cluster (in-vector clusters)] [index : Natural (in-naturals)])
      (unless (= (cluster-start held) cursor)
        (fail-input "~a cluster ~a starts at ~a instead of ~a" what index (cluster-start held) cursor))
      (unless (< (cluster-start held) (cluster-end held))
        (fail-input "~a cluster ~a has an empty range" what index))
      (unless (and (utf8-boundary? source (cluster-start held))
                   (utf8-boundary? source (cluster-end held)))
        (fail-input "~a cluster ~a splits a UTF-8 scalar" what index))
      (let ([key
             (map char->integer
                  (string->list (source-slice source (cluster-start held) (cluster-end held))))])
        (when (and (not (eq? (or (cluster-frame held) default-frame) 'proportional))
                   (> (length key) 1)
                   (not (and (= (length key) 2) (hash-has-key? tables:appendix-a-keys key))))
          (fail-input "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key")))
      (cluster-end held)))
  (unless (= cursor (bytes-length source))
    (fail-input "~a clusters cover ~a of ~a bytes" what cursor (bytes-length source))))

(: validate-break-boundaries (-> paragraph Void))
(define (validate-break-boundaries para)
  (define boundaries (cluster-boundaries (paragraph-source para) (paragraph-clusters para)))
  (for ([one (in-list (paragraph-breaks para))])
    (unless (hash-ref boundaries (brk-offset one) #f)
      (fail-input "input.break-splits-cluster: break offsets must be shaped-cluster boundaries"))))

(: validate-distinct-breaks (-> paragraph Void))
(define (validate-distinct-breaks para)
  (for/fold ([seen : (Immutable-HashTable Integer Boolean) (hasheqv)])
            ([one : brk (in-list (paragraph-breaks para))]
             #:unless (zero? (brk-offset one)))
    (when (hash-ref seen (brk-offset one) #f)
      (fail-input "input.duplicate-break: each byte offset may carry only one break kind"))
    (hash-set seen (brk-offset one) #t))
  (void))

(: validate-shaped-value (-> String Json shaped-value))
(define (validate-shaped-value what value)
  (define object (want-object what value))
  (closed! what object '(source size frame clusters))
  (define source (string->bytes/utf-8 (want-string (format "~a source" what) (field-or-fail object 'source what))))
  (define size (parse-size (format "~a size" what) (field-or-fail object 'size what)))
  (define frame (want-enum (format "~a frame" what) (field-or-fail object 'frame what) frames))
  (define clusters (measured-clusters object source))
  (shaped-value source size frame clusters))

(: validate-ruby-runs (-> construct ruby-payload Void))
(define (validate-ruby-runs one payload)
  (define kind (ruby-payload-kind payload))
  (define annotation (ruby-payload-annotation payload))
  (define source (shaped-value-source annotation))
  (define runs (ruby-payload-runs payload))
  (when (null? runs)
    (fail-input "input.ruby-without-runs: ruby must contain at least one base-to-annotation run"))
  (when (and (eq? kind 'group) (not (= (length runs) 1)))
    (fail-input "input.group-ruby-run-count: group ruby has exactly one run"))
  (define edges (cluster-boundaries source (shaped-value-clusters annotation)))
  (define-values (base-cursor annotation-cursor)
    (for/fold ([base-cursor : Natural (construct-start one)]
               [annotation-cursor : Natural 0])
              ([run : ruby-run-input (in-list runs)])
      (define base-start (ruby-run-input-base-start run))
      (define base-end (ruby-run-input-base-end run))
      (define annotation-start (ruby-run-input-annotation-start run))
      (define annotation-end (ruby-run-input-annotation-end run))
      (unless (and (= base-start base-cursor)
                   (< base-start base-end)
                   (<= base-end (construct-end one)))
        (fail-input "input.invalid-ruby-base-run: ruby base runs must partition the declared base in source order"))
      (unless (and (= annotation-start annotation-cursor)
                   (< annotation-start annotation-end)
                   (<= annotation-end (bytes-length source))
                   (hash-ref edges annotation-start #f)
                   (hash-ref edges annotation-end #f))
        (fail-input "input.invalid-ruby-annotation-run: ruby annotation runs must partition the shaped annotation"))
      (values base-end annotation-end)))
  (unless (and (= base-cursor (construct-end one))
               (= annotation-cursor (bytes-length source)))
    (fail-input "input.incomplete-ruby-runs: ruby runs must cover both base and annotation completely")))

(: validate-ruby-bases (-> paragraph construct (Immutable-HashTable Integer Boolean) Void))
(define (validate-ruby-bases para one edges)
  (define payload (construct-payload one))
  (unless (ruby-payload? payload)
    (fail-input "internal.invalid-ruby-payload"))
  (for ([run : ruby-run-input (in-list (ruby-payload-runs payload))])
    (define start (ruby-run-input-base-start run))
    (define end (ruby-run-input-base-end run))
    (unless (and (hash-ref edges start #f) (hash-ref edges end #f))
      (fail-input "input.ruby-run-splits-cluster: ruby base runs must end at shaped-cluster boundaries"))
    (when (and (eq? (ruby-payload-kind payload) 'mono)
               (not (for/or : Boolean ([held : cluster (in-vector (paragraph-clusters para))])
                      (and (= (cluster-start held) start) (= (cluster-end held) end)))))
      (fail-input "input.mono-ruby-run-shape: each mono-ruby run must cover exactly one shaped base cluster"))))

(: validate-construct-shapes (-> paragraph Void))
(define (validate-construct-shapes para)
  (define boundaries (cluster-boundaries (paragraph-source para) (paragraph-clusters para)))
  (for ([one (in-list (paragraph-constructs para))])
    (unless (< (construct-start one) (construct-end one))
      (fail-input "input.empty-construct: a construct range is empty"))
    (unless (and (hash-ref boundaries (construct-start one) #f)
                 (hash-ref boundaries (construct-end one) #f))
      (fail-input "input.construct-splits-cluster: construct endpoints must be shaped-cluster boundaries"))
    (case (construct-kind one)
      [(ruby) (validate-ruby-bases para one boundaries)]
      [else (void)])))

(: validate-nesting (-> paragraph Void))
(define (validate-nesting para)
  (define constructs (paragraph-constructs para))
  (for* ([one (in-list constructs)]
         [other (in-list constructs)])
    (when (< (construct-start one) (construct-start other) (construct-end one) (construct-end other))
      (fail-input "input.crossing-constructs: inline construct ranges may nest or be disjoint, but may not cross"))))

(: validate-furiwake-splits (-> paragraph Void))
(define (validate-furiwake-splits para)
  (for ([one (in-list (paragraph-constructs para))]
        #:when (eq? (construct-kind one) 'furiwake))
    (define payload (construct-payload one))
    (unless (furiwake-payload? payload)
      (fail-input "internal.invalid-furiwake-payload"))
    (define columns (furiwake-payload-columns payload))
    (define splits : Natural
      (for/sum : Natural ([each : brk (in-list (paragraph-breaks para))])
        (if (< (construct-start one) (brk-offset each) (construct-end one)) 1 0)))
    (define clusters : Natural
      (for/sum : Natural ([held : cluster (in-vector (paragraph-clusters para))]
                          #:when (and (>= (cluster-start held) (construct-start one))
                                      (<= (cluster-end held) (construct-end one))))
        1))
    (when (> columns clusters)
      (fail-input "input.furiwake-empty-subline: every furiwake subline must contain at least one shaped cluster"))
    (unless (= splits (sub1 columns))
      (fail-input "input.furiwake-split-count: furiwake needs exactly one declared split between adjacent sublines"))
    (void)))

(: require-field (-> JsonObject Symbol Json))
(define (require-field body name)
  (define found (field body name))
  (when (missing? found)
    (fail-input "the request does not state ~a" name))
  found)

(: parse-cluster (-> Natural Json Natural cluster))
(define (parse-cluster index value limit)
  (define object (want-object (format "cluster ~a" index) value))
  (closed! (format "cluster ~a" index) object '(range advance size frame role))
  (define-values (start end)
    (parse-range (format "cluster ~a range" index) (require-cluster object 'range index) limit))
  (define advance (want-non-negative (format "cluster ~a advance" index) (require-cluster object 'advance index)))
  (define size
    (let ([stated (field object 'size)])
      (and (present? stated) (parse-size (format "cluster ~a size" index) stated))))
  (define frame
    (let ([stated (field object 'frame)])
      (and (present? stated) (want-enum (format "cluster ~a frame" index) stated frames))))
  (define role
    (let ([stated (field object 'role)])
      (and (present? stated) (want-enum (format "cluster ~a role" index) stated roles))))
  (cluster start end advance size frame role))

(: require-cluster (-> JsonObject Symbol Natural Json))
(define (require-cluster object name index)
  (define found (field object name))
  (when (missing? found)
    (fail-input "cluster ~a does not state ~a" index name))
  found)

(: parse-break (-> Json Natural brk))
(define (parse-break value limit)
  (define object (want-object "a break" value))
  (closed! "a break" object '(offset kind))
  (define offset (want-offset "a break offset" (field-or-fail object 'offset "a break")))
  (when (> offset limit)
    (fail-input "a break is stated at ~a, past the ~a byte(s) of source" offset limit))
  (brk offset (want-enum "a break kind" (field-or-fail object 'kind "a break") break-kinds)))

(: field-or-fail (-> JsonObject Symbol String Json))
(define (field-or-fail object name what)
  (define found (field object name))
  (when (missing? found)
    (fail-input "~a does not state ~a" what name))
  found)

(: construct-kinds (Listof (Pairof String ConstructKind)))
(define construct-kinds
  '(("ruby" . ruby)
    ("tate-chu-yoko" . tate-chu-yoko)
    ("warichu" . warichu)
    ("formula" . formula)
    ("emphasis-dots" . emphasis-dots)
    ("furiwake" . furiwake)
    ("jidori" . jidori)
    ("reference-mark" . reference-mark)
    ("script" . script)))

(: parse-ruby-runs (-> Json Bytes Natural Natural Bytes (Listof ruby-run-input)))
(define (parse-ruby-runs value source first base-limit annotation)
  (for/list : (Listof ruby-run-input)
    ([run : Json (in-list (want-array "ruby runs" value))]
     [index : Natural (in-naturals)])
    (define object (want-object (format "ruby run ~a" index) run))
    (closed! (format "ruby run ~a" index) object '(base annotation))
    (define-values (base-start base-end)
      (parse-range (format "ruby run ~a base" index)
                   (field-or-fail object 'base "a ruby run")
                   base-limit))
    (define-values (annotation-start annotation-end)
      (parse-range (format "ruby run ~a annotation" index)
                   (field-or-fail object 'annotation "a ruby run")
                   (bytes-length annotation)))
    (unless (and (<= first base-start) (< base-start base-end) (< annotation-start annotation-end)
                 (utf8-boundary? source base-start) (utf8-boundary? source base-end)
                 (utf8-boundary? annotation annotation-start) (utf8-boundary? annotation annotation-end))
      (fail-input "invalid ruby run range"))
    (ruby-run-input base-start base-end annotation-start annotation-end)))

(: parse-construct (-> Json Bytes Boolean construct))
(define (parse-construct value source document?)
  (define limit (bytes-length source))
  (define object (want-object "a construct" value))
  (define kind (want-enum "a construct kind" (field-or-fail object 'kind "a construct") construct-kinds))
  (define-values (start end)
    (parse-range "a construct range" (field-or-fail object 'range "a construct") limit))
  (case kind
    [(tate-chu-yoko warichu formula)
     (closed! "a construct" object '(kind range))
     (construct kind start end (no-payload))]
    [(emphasis-dots)
     (closed! "a construct" object '(kind range mark))
     (construct kind
                start
                end
                (mark-payload
                 (want-scalar "mark" (field-or-fail object 'mark "an emphasis-dots construct"))))]
    [(jidori)
     (closed! "a construct" object '(kind range cells))
     (construct kind
                start
                end
                (count-payload
                 (want-count "cells" (field-or-fail object 'cells "a jidori construct"))))]
    [(furiwake)
     (closed! "a construct" object '(kind range columns line_gap))
     (construct kind
                start
                end
                (furiwake-payload
                 (want-count "columns" (field-or-fail object 'columns "a furiwake construct"))
                 (want-non-negative "line_gap" (field-or-fail object 'line_gap "a furiwake construct"))))]
    [(reference-mark script)
     (closed! "a construct" object
              (if (and document? (eq? kind 'script))
                  '(kind range annotation position)
                  '(kind range annotation)))
     (define side (hash-ref object 'position (lambda () "superscript")))
     (unless (or (equal? side "superscript") (equal? side "subscript"))
       (fail-input "invalid script position"))
     (construct kind start end
                (annotation-payload
                 (validate-shaped-value "the construct annotation"
                                        (field-or-fail object 'annotation "the construct"))
                 (equal? side "subscript")))]
    [(ruby)
     (closed! "a construct" object '(kind range ruby_kind annotation runs))
     (define ruby-kind
       (want-enum "ruby_kind" (field-or-fail object 'ruby_kind "a ruby construct") ruby-kinds))
     (define annotation
       (validate-shaped-value "the ruby annotation"
                              (field-or-fail object 'annotation "a ruby construct")))
     (construct kind
                start
                end
                (ruby-payload
                 ruby-kind
                 annotation
                 (parse-ruby-runs (field-or-fail object 'runs "a ruby construct")
                                  source start end (shaped-value-source annotation))))]
    [else (fail-input "a construct names the kind `~a`" kind)]))

(: want-scalar (-> String Json Char))
(define (want-scalar what value)
  (define text (want-string what value))
  (unless (= (string-length text) 1)
    (fail-input "~a is not one character" what))
  (string-ref text 0))

(: want-count (-> String Json Positive-Integer))
(define (want-count what value)
  (define number (want-integer what value))
  (unless (<= 1 number 65535)
    (fail-input "~a is ~a, outside [1, 65535]" what number))
  (assert number exact-positive-integer?))

(: parse-stop (-> Json tab-stop))
(define (parse-stop value)
  (define object (want-object "a tab stop" value))
  (closed! "a tab stop" object '(position alignment character))
  (define position (want-positive "a tab stop position" (field-or-fail object 'position "a tab stop")))
  (define alignment (want-enum "a tab stop alignment" (field-or-fail object 'alignment "a tab stop") tab-alignments))
  (define character (field object 'character))
  (cond
    [(eq? alignment 'character)
     (when (missing? character)
       (fail-input "a tab stop aligns on a character and states none"))
     (tab-stop position alignment (want-scalar "a tab stop character" character))]
    [else
     (unless (missing? character)
       (fail-input "a tab stop states a character and does not align on one"))
     (tab-stop position alignment #f)]))

(: source-slice (-> Bytes Natural Natural String))
(define (source-slice source start end)
  (bytes->string/utf-8 (subbytes source start end) #\uFFFD))

(: cluster-text (-> paragraph cluster String))
(define (cluster-text para one)
  (source-slice (paragraph-source para) (cluster-start one) (cluster-end one)))

(: cluster-size-of (-> paragraph cluster extent))
(define (cluster-size-of para one)
  (or (cluster-size one) (paragraph-size para)))

(: cluster-frame-of (-> paragraph cluster Frame))
(define (cluster-frame-of para one)
  (or (cluster-frame one) (paragraph-frame para)))
