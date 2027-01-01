load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict").no(contains("doublestar", outside = "dict")).count(field("keys"), 0)).has(s.string_decoded.matches(r"%\([^)]*\)[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]"))

def arm1():
    s = field("left", "constant")
    t = contains("string", matches = not_(r"^(?i)(?:b|rb|br)"), capture = r"%\(([^)]*)\)")
    k = field("keys", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(t), field("right", "dict").has(k.first()).no(contains("doublestar", outside = "dict")).count(field("keys"), 1)).has(s.string_decoded.matches(r"%\([^)]*\)[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]"), t.text.is_(not_(k.string_decoded)))

def arm2():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict").no(contains("doublestar", outside = "dict")).count(field("keys"), 1)).has(s.string_decoded.matches(r"%\([^)]*\)"), count_matches(s.string_decoded, r"%\([^)]*\)[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]").is_(gt(1)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["F505"]),
)
