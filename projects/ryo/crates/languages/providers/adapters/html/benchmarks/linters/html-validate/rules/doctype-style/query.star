load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("doctype-token", matches = not_(r"^<!DOCTYPE\s")),
    suppress = suppress(["doctype-style"]),
)
