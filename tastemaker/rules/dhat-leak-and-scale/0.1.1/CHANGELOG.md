## 0.1.1

- Replace RyoQL `in [...]` list membership with `glob_any` for published tm 0.1.4 compatibility.

# dhat-leak-and-scale 0.1.0

- Require every Rust test file calling `dhat::HeapStats::get` (directly, via import/alias/glob `use dhat::*;`, inside macro arguments, or through 1-hop local helpers such as `blocks()` / `live_bytes()`) to check both retained memory (`curr_bytes` or `curr_blocks`) and total allocations (`total_blocks` or `total_bytes`).
- Reject decoy print/format macros (`println!`, `eprintln!`, `dbg!`, `format!`), discarded `let _ = ...` / expression statements, `let`-bound readings only used in print macros, and renamed record-pattern bindings (`Decoy { a: curr_bytes }`).
