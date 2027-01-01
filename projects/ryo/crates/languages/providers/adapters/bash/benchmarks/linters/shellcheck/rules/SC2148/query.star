load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("program").no(child("comment", matches = r"^(#!|#\s*shellcheck\s+.*shell=)")),
    suppress = suppress(["SC2148"]),
)
