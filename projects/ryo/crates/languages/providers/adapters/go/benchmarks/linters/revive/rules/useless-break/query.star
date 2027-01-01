load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast("break-statement").has(parent("statement-list").has(parent(["expression-case", "type-case", "default-case", "communication-case"]))).no(child("label-name")),
    suppress = suppress(["useless-break"]),
)
