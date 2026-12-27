# rust-perf 0.1.0

Initial release bundling all 27 general, default-on production Rust performance, static-dispatch, and memory rules:

- `no-nested-loops`
- `no-linear-scan-in-loop`
- `no-vec-shift-or-sort-in-loop`
- `no-indexed-child-in-loop`
- `no-tree-traversal-in-loop`
- `no-runtime-automaton-compile`
- `no-loop-heap-serialization`
- `no-string-alloc-in-loop`
- `no-collection-alloc-in-loop`
- `bounded-buffer-clear`
- `no-duplicate-lexer-parser-pass`
- `no-clone-in-loop`
- `no-uncapped-file-read`
- `no-self-recursion`
- `no-dynamic-dispatch`
- `no-nested-iterator-closure-scan`
- `no-std-hasher`
- `no-sort-without-unstable`
- `no-prefix-slice-copy-in-loop`
- `no-whole-collection-clone`
- `no-intermediate-collect`
- `no-mutex-lock-in-loop`
- `no-unbounded-batch-retain`
- `no-allocating-case-fold`
- `no-chars-nth-or-count`
- `no-format-outside-diagnostics`
- `no-collect-to-count-or-check`
