load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = select.ast("function")
    return f.has(child("comma-token")).has(f.static_name.matches(r"(?i)^(?:rgb|rgba|hsl|hsla)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["color-function-notation"]),
)
