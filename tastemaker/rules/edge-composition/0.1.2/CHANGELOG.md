## 0.1.2

Match SDK entry operation contracts on `<Verb>Client` instead of `<Verb>EntryServicePort` while preserving `<Verb>CommandServicePort` for CLI commands.

## 0.1.1

Require a single build function that forwards each caller-supplied input directly to the adjacent factory in declaration order. Reject secondary builders and helpers.

## 0.1.0

Keep CLI and SDK builders internal and pass the component constructor through compose.
