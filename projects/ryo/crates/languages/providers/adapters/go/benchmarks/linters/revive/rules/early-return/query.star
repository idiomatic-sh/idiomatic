load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast("if-statement").has(field("consequence", "block").no(child("statement-list").has(child(["return-statement", "break-statement", "continue-statement", "goto-statement"]).last())), field("alternative", "block").has(child("statement-list").has(child(["return-statement", "break-statement", "continue-statement", "goto-statement"]).last()))),
    suppress = suppress(["early-return"]),
)
