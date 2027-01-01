load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    [
        select.ast("variable-assignment").has(parent("command").has(field("name"))).no(field("value")),
        select.ast("variable-assignment").has(parent("declaration-command"), before().last()).no(field("value")),
    ],
    suppress = suppress(["SC1007"]),
)
