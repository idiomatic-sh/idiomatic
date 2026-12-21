# file-length

## 0.4.1

Use bracketed Tastemaker directives in the file guidance and the Rust, TOML and Markdown scenarios.

## 0.4.0

Reframes both the diagnostic `message` and `help` to make unmistakably clear that `file-length` is a soft guideline rather than a hard limit:

- `message` states that the file is over the soft file-length guideline and that staying over is completely OK if the file is legitimately cohesive (by adding a top-of-file ignore explaining why instead of forcing a split).
- `help` leads with explicit guidance never to artificially split a cohesive service or drill config/collaborator parameters into free functions just to shorten a file, followed by the exact top-of-file ignore syntax for the file's comment style and the concept-split landing guidance.
- Query logic, parameters (`max-lines`), and scenarios are unchanged from `0.3.0`.
