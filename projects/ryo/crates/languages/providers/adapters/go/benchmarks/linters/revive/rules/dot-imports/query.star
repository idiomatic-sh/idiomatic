load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast("import-spec").has(field("name", "dot")),
    suppress = suppress(["dot-imports"]),
)
