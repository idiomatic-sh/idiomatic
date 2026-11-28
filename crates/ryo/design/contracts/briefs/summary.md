# Brief: one-page summary per crate, for the owner (28 Nov)
The owner cannot follow sheet.md/api.txt ("the files are just massive how would i intepreet any of that"). He asked for each crate: the public API as a code block, what the contract is, and how it's enforced. The agreed template is /workspaces/ryo-poc-evidence/next/build/ports/stage2/contracts/application/execute/summary.md: copy its headings, order and tone exactly.
For each crate in your prompt, read its sheet.md and api.txt (the current, revised ones) and write summary.md beside them. Rules:
- One page: at most about 90 lines. Plain words; assume the reader has no context. No row numbers, no bead ids, no review codes (B4, ADV, SYS), no revision tags. Name a measured gain by what it is and its number, not by "row 37".
- "What it does": two lines. "Where that code is today": the tip's real files and size, in one short paragraph.
- "The public API": ONE ```rust block, simplified from api.txt (drop module paths, tags and long field lists with `..`), with a one-line `///` comment per call saying when it's called (once per run, worker, file, set). Then one line on any type parameter, if it matters.
- "The contract: what it promises": 3 to 6 numbered promises a caller can rely on, each one sentence.
- "How it's enforced": the same 5-row table as execute's (compiler and Cargo.toml with the exact allowed crates from the sheet's IMPORTS line; the listing check; Tastemaker `crate-<name>` and `nu-hex-<name>` plus any rule the sheet names; the contract tests the sheet names, with counts; the gate against build 139). Only claim tests or rules the sheet names.
- "Your decisions": the sheet's open decisions (section 10, plus any added by the reviews) rewritten in plain words, each one or two lines, the recommendation in bold. Drop decisions already settled.
- Last line: the full sheet and listing sizes, "You don't need them to decide."
Write only the summary.md files named; no other edits. Final message: one line per crate, its line count.

## Added 28 Nov (owner): no Option, then the summary
Owner: "every time that you find an optional tease it apart fo more specific methods. optional should not be a configuration ocnern like that" / "optional is moronic". Before writing summary.md:
1. Find every `Option<` in your crate's api.txt public lines (strip the trailing `  [..]` tag first) and in the summary's code block.
2. For each, read the code (git at TIP 2a207464c) to learn what the two cases really are, and tease them apart:
   - a call that sometimes has nothing to give: two methods named for each case, or the caller is handed a port that is simply not called;
   - a field that is sometimes absent: split the type into two named types, or an enum whose variants say what each case is (`FileLanguage { Claimed(..), Unclaimed }`);
   - a "maybe configure this" argument: two constructors or two methods, never an optional setting;
   - a return of "found or not" from a lookup is the one acceptable shape ONLY if it is a plain lookup on a map; prefer `contains` + `get` that cannot fail, or name it (`find -> Found | Missing`).
   Worked example (done): execute's `carried: Option<Carried<S>>` became `CrossFilePort { rows, none, notes, manifest }`; see application/execute/api.txt.
3. Edit api.txt (tag changed lines `[changed: OWNER 28 Nov no Option: was ..]`) and sheet.md section 5 for each. Edit ONLY your own crate's files. If a caller on another sheet must change, list it in summary.md's last section "Callers to update" (crate, line, what) for the reconcile pass; do not edit their files.
4. Then write summary.md (same sections as execute's: What it does; Where that code is today; The public API; The contract: what it promises; How it's enforced; Your decisions; the closing line), with no Option left in its code block.
Before finishing run checks/check-types.py and checks/check-quotes.py; fix failures your edits caused. Final message, at most 5 lines: Options removed (count, each one's replacement in a few words), summary line count, callers to update.
