load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("attribute").has(after_same("static_name")),
    suppress = suppress(["no-dup-attr"]),
)
