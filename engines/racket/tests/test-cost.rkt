#lang typed/racket/base
;; SPDX-FileCopyrightText: 2026 jlreq contributors
;;
;; SPDX-License-Identifier: MIT OR Apache-2.0

;;; docs/decisions/line-break-cost.md's own figures, each checked against `cost.rkt`.

(require typed/rackunit "../arith.rkt" "../cost.rkt")

(module+ test
  (check-equal? parts-per-em 720 "a shortfall is counted in 720 parts to the em")
  (check-equal? largest-shortfall-ems 1000 "a shortfall past a thousand ems counts a thousand")
  (check-equal? (list non-last-weight even-texture-weight last-weight) '(100 200 1)
                "a non-last square weighs 100, or 200 under even-texture, and the last 1")
  (check-equal? discretionary-charge 5184000)
  (check-equal? warichu-charge-per-cluster 51840000)
  (check-equal? formula-operator-charge 5184000000)
  (check-equal? formula-other-charge 10368000000)
  (check-equal? widow-charge-per-cluster 51840000000)

  (check-equal? (line-badness 227 #f #f) 5152900 "227 parts short cost 5,152,900")
  (check-equal? (line-badness 228 #f #f) 5198400 "228 parts short cost 5,198,400")
  (check-true (< (line-badness 227 #f #f) discretionary-charge (line-badness 228 #f #f))
              "a discretionary break costs what a non-last line about 0.316 em short does")
  (check-equal? (line-badness parts-per-em #f #f) warichu-charge-per-cluster
                "a cluster of warichu imbalance costs what a non-last line one em short does")
  (check-equal? (line-badness (* 10 parts-per-em) #f #f) formula-operator-charge
                "a break before a math operator costs what a line ten ems short does")
  (check-equal? (* non-last-weight 200 parts-per-em parts-per-em) formula-other-charge
                "a break before neither class costs what a line √200 ems short does")
  (check-equal? (* non-last-weight 1000 parts-per-em parts-per-em) widow-charge-per-cluster
                "a cluster short of the widow minimum costs what a line √1,000 ems short does")

  (check-equal? (line-overrun 719 720) 0)
  (check-equal? (line-overrun 720 720) 0 "a line that fits exactly runs nothing past")
  (check-equal? (line-overrun 1339 720) 619 "the overrun is the width past the measure, exactly")
  (check-equal? (line-overrun #f 720) cost-ceiling "a line that cannot be measured runs the ceiling past")
  (check-equal? (line-overrun (* 3 2147483647) 1000) (- (* 3 2147483647) 1000)
                "an overrun is not capped below the ceiling")

  (check-equal? (shortfall-parts 718 720 720) 2 "at 720 to the em a part is a unit")
  (check-equal? (shortfall-parts 2 720 720) 718)
  (check-equal? (shortfall-parts 720 720 720) 0)
  (check-equal? (shortfall-parts 1339 720 720) 0 "a line past the measure is short by nothing")
  (check-equal? (shortfall-parts #f 720 720) 0 "a line that cannot be measured states no shortfall")
  (check-equal? (shortfall-parts 17950 18000 18000) 2 "fifty units at 18,000 to the em are the two parts two are at 720")
  (check-equal? (shortfall-parts 11900 12000 1000) 72 "100 units at 1,000 to the em are 72 parts exactly")
  (check-equal? (shortfall-parts 11901 12000 1000) 71 "99 units are 71.28 parts, counted 71")
  (check-equal? (shortfall-parts 501 12000 1000) 8279 "11,499 units are 8,279.28 parts, counted 8,279")
  (check-equal? (shortfall-parts 500 12000 1000) 8280 "11,500 units are 8,280 parts exactly")
  (check-equal? (shortfall-parts 1439 1440 1440) 1 "half a part is rounded up")
  (check-equal? (shortfall-parts 1437 1440 1440) 2 "a part and a half is rounded up")
  (check-equal? (shortfall-parts 0 2000000000 1000) 720000 "a thousand ems short is the most counted")
  (check-equal? (shortfall-parts 0 2000000000 2147483647) 671
                "the cap is in the paragraph's em, so a huge em leaves the shortfall uncapped")

  (check-equal? (line-badness 2 #f #f) 400)
  (check-equal? (line-badness 2 #f #t) 800 "even-texture doubles a non-last square")
  (check-equal? (line-badness 718 #f #f) 51552400)
  (check-equal? (line-badness 718 #f #t) 103104800)
  (check-equal? (line-badness 99 #t #f) 9801 "the last line's square counts once")
  (check-equal? (line-badness 101 #t #t) 10201 "even-texture never doubles the last line")
  (check-equal? (line-badness 0 #f #t) 0)
  (check-equal? (line-badness 720000 #f #t) 103680000000000 "the largest badness is below 2^47")

  (check-equal? (+ (line-badness 72 #f #f) (line-badness 8279 #t #f)) 69060241
                "the least-adjustment pair breaks after the first cluster at 69,060,241")
  (check-equal? (+ (line-badness 71 #f #f) (line-badness 8280 #t #f)) 69062500)
  (check-equal? (+ (line-badness 72 #f #t) (line-badness 8279 #t #t)) 69578641)
  (check-equal? (+ (line-badness 71 #f #t) (line-badness 8280 #t #t)) 69566600
                "the even-texture pair breaks after the second cluster at 69,566,600")

  (check-equal? (warichu-charge 3 1) 103680000 "two clusters of imbalance cost two ems of shortfall")
  (check-equal? (warichu-charge 1 3) 103680000 "the imbalance is the same either way round")
  (check-equal? (warichu-charge 2 2) 0)

  (check-equal? (formula-charge 17) 0 "a break before a math symbol is the first priority")
  (check-equal? (formula-charge 18) formula-operator-charge "a break before a math operator is the next")
  (check-equal? (formula-charge #f) formula-other-charge "a break before neither costs the most")

  (check-equal? (widow-charge 2 1) widow-charge-per-cluster)
  (check-equal? (widow-charge 3 1) (* 2 widow-charge-per-cluster) "the widow charge is proportional")
  (check-equal? (widow-charge 2 2) 0)
  (check-equal? (widow-charge 2 5) 0)
  (check-equal? (widow-charge 65535 0) 3397334400000000 "the largest widow charge is below 2^52")

  (check-true (cost<? (cost 0 cost-ceiling) (cost 1 0)) "no rest makes up for a larger overrun")
  (check-true (cost<? (cost 5 10) (cost 5 11)) "equal overruns compare by the rest")
  (check-false (cost<? (cost 5 10) (cost 5 10)) "a cost is not less than itself")
  (check-equal? (cost-add zero-cost (cost 3 4)) (cost 3 4))
  (check-equal? (cost-add (cost cost-ceiling 1) (cost 1 cost-ceiling)) (cost cost-ceiling cost-ceiling)
                "an arrangement's sums stop at the ceiling")
  (check-false (cost<? (cost-add (cost 0 400) (cost 0 9801)) (cost 0 10201))
               "the worked example's two ways to reach the end tie at (0, 10,201)")
  (check-true (cost<? (cost 0 10201) (cost 619 0))
              "the worked example's one-line arrangement loses on its overrun alone")

  (check-equal? (line-overrun 1400 1000) 400
                "with its bracket at the origin the paragraph 「亜以宇 under pattern-3 is 1,400 wide on one line")
  (check-equal? (shortfall-parts 200 1000 1000) 576 "the first line 「亜 is 200 wide and 576 parts short")
  (check-equal? (line-badness 576 #f #f) 33177600 "the line 「亜 costs (0, 33,177,600)")
  (check-equal? (line-overrun 1100 1000) 100 "the line 以 alone runs 100 past the measure")
  (check-equal? (shortfall-parts 100 1000 1000) 648)
  (check-equal? (line-badness 648 #t #f) 419904 "the last line 宇, 100 wide, costs (0, 419,904)")
  (check-equal? (cost-add (cost-add (cost 0 33177600) (cost 100 0)) (cost 0 419904)) (cost 100 33597504)
                "the arrangement 「亜 | 以 | 宇 costs (100, 33,597,504) in all")
  (check-equal? (line-overrun 1200 1000) 200 "the line 以宇 runs 200 past the measure")
  (check-true (cost<? (cost 100 33597504) (cost 200 33177600))
              "「亜 | 以宇 loses on the overrun of 以宇 alone")
  (check-true (cost<? (cost 100 33597504) (cost 300 419904))
              "「亜以 | 宇 loses on the overrun of 「亜以, 1,300 wide")
  (check-true (cost<? (cost 100 33597504) (cost 400 0))
              "the one line of 1,400 loses on its overrun"))
