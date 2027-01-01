load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    [
        select.ast("simple-expansion").has(parent("concatenation"), next("word").has(child("word-lex", starts_with = "["))),
        select.ast("simple-expansion").has(parent("string"), next("string-content").has(child("string-content-lex", starts_with = "["))),
    ],
    suppress = suppress(["SC1087"]),
)
