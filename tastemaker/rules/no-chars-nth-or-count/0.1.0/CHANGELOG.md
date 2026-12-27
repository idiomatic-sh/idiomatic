# no-chars-nth-or-count 0.1.0

Forbid `.chars().nth(...)`, `.chars().count()`, `.chars().last()`, and `.chars().skip(...)` in production Rust to prevent O(N) UTF-8 rescanning.
