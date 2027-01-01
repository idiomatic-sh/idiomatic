load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    [
        select.ast("simple-expansion").has(child("variable-name", binding_access = "read").has(declaration("variable-assignment").has(field("value", "array")))),
        select.ast("expansion").has(child("variable-name", binding_access = "read").has(declaration("variable-assignment").has(field("value", "array")))).no(child("subscript")),
    ],
    suppress = suppress(["SC2128"]),
)
