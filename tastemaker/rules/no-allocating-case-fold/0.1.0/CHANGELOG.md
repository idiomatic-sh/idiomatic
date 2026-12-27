# no-allocating-case-fold 0.1.0

Forbid heap-allocating `.to_lowercase()`, `.to_uppercase()`, `.to_ascii_lowercase()`, and `.to_ascii_uppercase()` calls on strings and byte slices in production Rust while allowing zero-allocation scalar `u8`/`char` folding.
