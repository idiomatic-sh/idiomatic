# Brief: revise sheets after the review (bead ryo-fmx3.1.13.23.4.49, revision round)
Read COMMON.md (all of it) and build/ports/stage2/contracts/review.md (all of it). Then revise ONLY the sheets your prompt names (their sheet.md and api.txt), applying the review's resolutions that touch them:
- Section A (B1-B10) and section B: apply each resolution exactly as the review states it. Where the review asks the OWNER to decide (B6's measurement, B9's three failing tests, B10's same-layer imports, the typed-cells question tied to the table spike), do not decide: record it under "Decisions for the owner" with the review's recommendation, and make the draft consistent with that recommendation.
- Any type your sheets must now define (review B1): add its api.txt line with a tag and explain it in section 5.
- If your sheet was written before perf-gains.tsv existed (the review names them), re-check section 7 against perf-gains.tsv row by row.
- Add at the top of each revised sheet, under STATUS, one line: "Revised after review.md (28 Nov): <what changed, in one sentence>".
- Do not edit sheets outside your list; if a resolution needs another sheet changed, note it under "Not checked" as "needs <sheet>: <change>".
Re-run `python3 build/ports/stage2/contracts/checks/check-quotes.py build/ports/stage2/contracts` and check-types.py before you finish. Final message at most 10 lines: per sheet, what changed; anything you could not resolve.
