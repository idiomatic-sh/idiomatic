load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)")))).has(s.string_decoded.matches(r"^(?:[^%]|%%|%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*%\([^)]*\)[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]"), s.string_decoded.matches(r"^(?:[^%]|%%|%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]"))

QUERY = query(
    arm0(),
    suppress = suppress(["F506"]),
)
