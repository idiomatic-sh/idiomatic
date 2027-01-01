load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "tuple").no(field("elts", "starred")).count(field("elts"), 0)).has(s.string_decoded.matches(not_(r"%\([^)]*\)")), ((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*")).is_(not_(0)))

def arm1():
    s = field("left", "constant")
    last = field("elts")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "tuple").has(last.no(before())).no(field("elts", "starred"))).has(s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), ((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*")).is_(not_((last.field_index + 1))))

def arm2():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", ["constant", "list", "set", "dict", "dict-comp", "list-comp", "set-comp", "generator-exp", "lambda", "joined-str", "unary-op", "bool-op", "compare"])).has(s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), ((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*")).is_(not_(1)))

def arm3():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "if-exp").has(field("body", "constant"), field("orelse", "constant"))).has(s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), ((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*")).is_(not_(1)))

def arm4():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "bin-op").has(field("left", "constant"), field("right", "constant"))).has(s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), ((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*")).is_(not_(1)))

def arm5():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", not_("tuple"))).has(s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%)*$"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["F507"]),
)
