load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast("struct-type").has(parent("field-declaration").has(parent("field-declaration-list").has(parent("struct-type")))),
    suppress = suppress(["nested-structs"]),
)
