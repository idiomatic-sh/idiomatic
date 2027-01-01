load("css/stylelint/stylelint-directives.star", "suppress")

QUERY = query(
    select.ast("block").no(child(), child(not_(["whitespace-token", "{-token", "}-token"]))),
    suppress = suppress(["block-no-empty"]),
)
