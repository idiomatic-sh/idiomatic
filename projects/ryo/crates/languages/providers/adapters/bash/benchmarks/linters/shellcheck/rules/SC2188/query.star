load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("redirected-statement").no(field("body")),
    suppress = suppress(["SC2188"]),
)
