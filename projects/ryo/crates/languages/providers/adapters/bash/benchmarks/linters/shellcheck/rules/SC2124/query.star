load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    [
        select.ast("variable-assignment").has(field("value", "string").has(child("simple-expansion").has(child("special-variable-name", static_name = "@")))),
        select.ast("variable-assignment").has(field("value", "string").has(child("expansion").has(child("subscript").has(field("index", "word", static_name = "@"))))),
    ],
    suppress = suppress(["SC2124"]),
)
