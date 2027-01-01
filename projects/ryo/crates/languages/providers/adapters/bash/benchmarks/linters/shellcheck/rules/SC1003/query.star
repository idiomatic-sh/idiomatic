load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("raw-string").has(child("raw-string-lex", matches = r"\\'$")),
    suppress = suppress(["SC1003"]),
)
