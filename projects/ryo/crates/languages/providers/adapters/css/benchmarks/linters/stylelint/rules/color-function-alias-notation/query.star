load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = select.ast("function")
    return f.has(f.static_name.matches(r"(?i)^(?:rgba|hsla)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["color-function-alias-notation"]),
)
