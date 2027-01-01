load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    [
        select.ast("block").has(parent(["if-statement", "statement-list"])).no(child("statement-list")),
        select.ast("block").has(parent("for-statement").no(child("range-clause"))).no(child("statement-list")),
        select.ast(["expression-switch-statement", "type-switch-statement"]).no(child(["expression-case", "type-case", "default-case"])),
    ],
    suppress = suppress(["empty-block"]),
)
