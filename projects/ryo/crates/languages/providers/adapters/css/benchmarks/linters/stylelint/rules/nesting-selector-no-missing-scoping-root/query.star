load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    a = parent("at-rule")
    return select.ast("delim-token", text = "&").has(ancestor("prelude").has(a.no(ancestor("qualified-rule"), ancestor("at-rule", static_name = ["scope", "SCOPE", "Scope"])))).has(a.static_name.matches(r"(?i)^scope$"))

QUERY = query(
    [
        select.ast("delim-token", text = "&").has(ancestor("prelude").has(parent("qualified-rule").no(ancestor("qualified-rule"), ancestor("at-rule", static_name = ["scope", "SCOPE", "Scope"])))),
        arm0(),
    ],
    suppress = suppress(["nesting-selector-no-missing-scoping-root"]),
)
