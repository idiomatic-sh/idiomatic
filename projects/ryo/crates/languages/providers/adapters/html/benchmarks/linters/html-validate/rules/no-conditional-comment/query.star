load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("comment-token", capture = r"(<!--\[if[^>]*>|<!\[endif\]-->)"),
    suppress = suppress(["no-conditional-comment"]),
)
