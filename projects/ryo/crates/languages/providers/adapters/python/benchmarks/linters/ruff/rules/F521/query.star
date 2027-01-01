load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("value", "constant")
    return select.ast("call").has(field("func", "attribute").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("attr", "identifier", text = "format"))).has(s.string_decoded.matches(not_(r"^(?:[^{}]|\{\{|\}\}|\{[^{}]*(?:\{[^{}]*\}[^{}]*)*\})*$")))

def arm1():
    s = field("value", "constant")
    return select.ast("call").has(field("func", "attribute").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("attr", "identifier", text = "format"))).has(s.string_decoded.matches(r"\{[^{}:!]*(?:\.\.|\.(?:[:!}]|$))"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F521"]),
)
