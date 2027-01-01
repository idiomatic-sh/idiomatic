load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast("fallthrough-statement").has(parent("statement-list").has(parent("expression-case").has(before("expression-case").first()))).no(after(), before()),
    suppress = suppress(["useless-fallthrough"]),
)
