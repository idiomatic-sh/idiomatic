load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    [
        select.ast("if-statement").has(field("consequence", "block").has(child("statement-list").has(child("return-statement").has(child("expression-list").has(child("true")).count(child(), 1))).count(child(), 1)), field("alternative", "block").has(child("statement-list").has(child("return-statement").has(child("expression-list").has(child("false")).count(child(), 1))).count(child(), 1))).no(field("initializer")),
        select.ast("if-statement").has(field("consequence", "block").has(child("statement-list").has(child("return-statement").has(child("expression-list").has(child("false")).count(child(), 1))).count(child(), 1)), field("alternative", "block").has(child("statement-list").has(child("return-statement").has(child("expression-list").has(child("true")).count(child(), 1))).count(child(), 1))).no(field("initializer")),
    ],
    suppress = suppress(["unnecessary-if"]),
)
