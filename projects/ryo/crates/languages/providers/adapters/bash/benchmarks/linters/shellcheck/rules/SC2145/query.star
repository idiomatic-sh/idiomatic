load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    [
        select.ast("string").has(child("string-content"), child("simple-expansion").has(child("special-variable-name", static_name = "@"))).no(ancestor("variable-assignment")),
        select.ast("string").has(child("string-content"), child("expansion").has(child("subscript").has(field("index", "word", static_name = "@")))).no(ancestor("variable-assignment")),
    ],
    suppress = suppress(["SC2145"]),
)
