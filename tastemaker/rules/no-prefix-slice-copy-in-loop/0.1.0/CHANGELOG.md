# no-prefix-slice-copy-in-loop 0.1.0

Forbid `.to_vec()` and `.into_boxed_slice()` inside loops and iterator combinator closures in production Rust to prevent per-element slice/prefix copies.
