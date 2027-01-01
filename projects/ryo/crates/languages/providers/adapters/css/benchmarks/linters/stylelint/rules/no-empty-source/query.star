load("css/stylelint/stylelint-directives.star", "suppress")

QUERY = query(
    select.contents(matches = r"^\s*$"),
    suppress = suppress(["no-empty-source"]),
)
