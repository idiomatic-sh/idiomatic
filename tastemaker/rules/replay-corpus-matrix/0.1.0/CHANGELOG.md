# replay-corpus-matrix

## 0.1.0

New. Parameterized by `corpora: list<table>` (`[{ corpus = "..." }, ...]`, or `[]` to opt out), verifies that every replay subject directory (`<subject>/<corpus>/case.toml`) containing at least one declared corpus provides a `case.toml` for every corpus in `corpora`. Unrelated fixture directories that do not use any declared corpus name are ignored.
