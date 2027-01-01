load("css/stylelint/stylelint-directives.star", "suppress")

QUERY = query(
    select.ast(["number-token", "dimension-token", "percentage-token"], matches = r"\.[0-9]{5,}"),
    suppress = suppress(["number-max-precision"]),
)
