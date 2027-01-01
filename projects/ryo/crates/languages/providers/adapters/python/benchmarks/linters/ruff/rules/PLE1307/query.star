load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("left", "constant")
    t = contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))
    return select.ast("bin-op", tag = "percent").has(s.has(t), field("right", "constant").has(contains("string"))).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"), t.text.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))

def arm1(branch):
    s = field("left", "constant")
    r = field("right", "constant")
    base = select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), r).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))
    if branch == 0:
        return base.has(r.text.is_("None"))
    elif branch == 1:
        return base.has(r.text.ends_with("j"))
    else:
        return base.has(r.text.ends_with("J"))

def arm2():
    s = field("left", "constant")
    r = field("right", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), r).has(r.numeric_float.is_(1), count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[oxX]"))

def arm3():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", ["list", "dict", "set"])).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))

def arm4():
    s = field("left", "constant")
    r = field("right", "bin-op")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), r.has(field("left", "constant").has(contains("string")))).has(r.op.is_(["%", "percent"]), count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))

def arm5(branch):
    s = field("left", "constant")
    b1 = field("body", ["list", "dict", "set", "constant"])
    b2 = field("orelse", ["list", "dict", "set", "constant"])
    base = select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "if-exp").has(b1.first(), b2.first())).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))
    if branch == 0:
        return base.has(b1.text.is_(["[]", "{}", "None"]))
    else:
        return base.has(b2.text.is_(["[]", "{}", "None"]))

def arm6():
    s = field("left", "constant")
    b2 = field("orelse", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "if-exp").has(b2)).has(b2.numeric_float.is_(1), count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[oxX]"))

def arm7():
    s = field("left", "constant")
    r = field("right", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), r.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)")))).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?c"), char_len(r.string_decoded).is_(not_(1)))

def arm8():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "constant").has(contains("bytes-part"))).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?c"))

def arm9():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", ["bin-op", "if-exp"])).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?c"))

def arm10():
    s = field("left", "constant")
    e0 = field("elts", "constant")
    e1 = field("elts")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "tuple").has(e0.has(contains("string")).first(), e1)).has(e0.field_index.is_(0), e1.field_index.is_(1), s.string_decoded.matches(r"^(?:[^%]|%%)*%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[doxXeEfFgG]"))

def arm11():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "tuple").has(field("elts", ["list", "dict", "set", "tuple", "bin-op"])).count(field("elts"), 1)).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))

def arm12():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "tuple").has(field("elts", "constant").has(contains("string"))).count(field("elts"), 1)).has(count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[diouxXeEfFgGcrsa]").is_(1), s.string_decoded.matches(r"%[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))

def arm13():
    s = field("left", "constant")
    k = field("keys", "constant")
    v = field("values", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_([r"^(?i)(?:b|rb|br)", r"\x5cx"]))), field("right", "dict").has(k.has(contains("string")).first(), v.has(contains("string")).first())).has(k.field_index.is_(0), v.field_index.is_(0), s.string_decoded.matches(r"%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"), count_matches(s.string_decoded, r"%\([^)]+\)").is_(1), s.string_decoded.matches(not_(r"%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG].*%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[sra]")))

def arm14():
    s = field("left", "constant")
    k = field("keys", "constant")
    v = field("values", "constant")
    k2 = field("keys", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_([r"^(?i)(?:b|rb|br)", r"\x5cx"]))), field("right", "dict").has(k.has(contains("string")).first(), v.has(contains("string")).first(), k2.has(contains("string")))).has(k.field_index.is_(0), v.field_index.is_(0), k2.field_index.is_(1), s.string_decoded.matches(r"%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"), count_matches(s.string_decoded, r"%\([^)]+\)").is_(2), s.string_decoded.matches(not_(r"%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG].*%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[sra]")))

def arm15():
    s = field("left", "constant")
    k = field("keys", "constant")
    v = field("values", ["list", "dict", "set", "tuple"])
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_([r"^(?i)(?:b|rb|br)", r"\x5cx"]))), field("right", "dict").has(k.has(contains("string")).first(), v.first())).has(k.field_index.is_(0), v.field_index.is_(0), s.string_decoded.matches(r"%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"), count_matches(s.string_decoded, r"%\([^)]+\)").is_(1))

def arm16():
    s = field("left", "constant")
    k = field("keys", "constant")
    v = field("values", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_([r"^(?i)(?:b|rb|br)", r"\x5cx"]))), field("right", "dict").has(k.has(contains("string")).first(), v.first())).has(k.field_index.is_(0), v.field_index.is_(0), v.numeric_float.is_(1), s.string_decoded.matches(r"%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[oxX]"), count_matches(s.string_decoded, r"%\([^)]+\)").is_(1))

def arm17():
    s = field("left", "constant")
    k = field("keys", "constant")
    v = field("values", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_([r"^(?i)(?:b|rb|br)", r"\x5cx"]))), field("right", "dict").has(k.has(contains("string")).first(), v.has(contains("string")).first())).has(k.field_index.is_(0), v.field_index.is_(0), s.string_decoded.matches(r"%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[sra].*%\([^)]+\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[doxXeEfFgG]"))

QUERY = query(
    [arm0()] + [arm1(branch) for branch in range(3)] + [arm2(), arm3(), arm4()] + [arm5(branch) for branch in range(2)] + [arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12(), arm13(), arm14(), arm15(), arm16(), arm17()],
    suppress = suppress(["PLE1307"]),
)
