load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("command", static_name = ".").has(
        ancestor("program").has(
            child(
                "comment",
                matches = r"^(?:#!\s*/(?:usr/bin/env\s+|(?:usr/)?bin/)sh(?:\s|$)|#\s*shellcheck\s+(?:[^\s#]+\s+)*shell=sh(?:\s|$))",
            )
        )
    ).count(field("argument"), gt(1)),
    suppress = suppress(["SC2240"]),
)
