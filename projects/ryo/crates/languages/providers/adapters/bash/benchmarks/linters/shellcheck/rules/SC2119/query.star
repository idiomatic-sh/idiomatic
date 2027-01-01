load("bash/shellcheck/shellcheck-directives.star", "suppress")

POS_PARAMS = [
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "@",
    "*",
]

QUERY = query(
    select.ast("command").has(field("name", "command-name").has(child("word").has(declaration("function-definition").has(contains("simple-expansion").has(child(static_name = POS_PARAMS)))))).no(field("argument")),
    suppress = suppress(["SC2119"]),
)
