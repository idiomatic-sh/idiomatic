load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("left", "constant")
    k = field("keys", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict").has(k).no(contains("doublestar", outside = "dict"))).has(s.string_decoded.matches(r"%\([^)]*\)"), distinct_count(series_value(k.string_decoded)).is_(gt(distinct_matches(s.string_decoded, r"%\([^)]*\)"))))

def arm1():
    s = field("left", "constant")
    t = contains("string", matches = not_(r"^(?i)(?:b|rb|br)"), capture = r"%\(([^)]*)\)")
    k = field("keys", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(t), field("right", "dict").has(k.first()).no(contains("doublestar", outside = "dict"))).has(s.string_decoded.matches(r"%\([^)]*\)"), t.text.is_(not_(k.string_decoded)), count_matches(s.string_decoded, r"%\([^)]*\)[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]").is_(1))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F504"]),
)
