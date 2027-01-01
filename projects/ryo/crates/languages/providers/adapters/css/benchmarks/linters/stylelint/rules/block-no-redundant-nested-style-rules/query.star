load("css/stylelint/stylelint-directives.star", "suppress")

QUERY = query(
    select.ast("qualified-rule").has(parent("block"), field("prelude", "prelude").no(child(), child(not_(["delim-token", "whitespace-token", "comment"]))).count(child("delim-token", text = "&"), 1).count(child("delim-token"), 1)),
    suppress = suppress(["block-no-redundant-nested-style-rules"]),
)
