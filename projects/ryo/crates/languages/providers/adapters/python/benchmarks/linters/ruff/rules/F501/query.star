load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)")))).has(s.string_decoded.matches(not_(r"^(?:[^%]|%%|%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$")), s.string_decoded.matches(not_(r"^(?:[^%]|%%|%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[^%#0 +\x2d*0-9.hlLdiouxXeEfFgGcrsa(]")))

def arm1():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)")))).has(s.string_decoded.matches(r"%(?:\([^)]*\))?[#0 +\x2d]*(?:[0-9]{10,}|(?:\*|[0-9]+)?\.[0-9]{10,})"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F501"]),
)
