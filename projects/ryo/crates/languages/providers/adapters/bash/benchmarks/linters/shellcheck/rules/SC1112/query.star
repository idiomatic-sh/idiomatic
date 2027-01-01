load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("raw-string").has(child("raw-string-lex", matches = r"[\u2018\u2019]")),
    suppress = suppress(["SC1112"]),
)
