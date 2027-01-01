load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "tuple").no(field("elts"))).has(s.string_decoded.matches(r"^(?:[^%]|%%)*$"))

def arm1():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", ["tuple", "constant", "name", "attribute", "call", "subscript", "bin-op", "joined-str"])).has(s.string_decoded.matches(r"^(?:[^%]|%%|%(?:\([^)]*\))?[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]*)?[hlL]?[eEfFgGxXosra])*$"), count_matches(s.string_decoded, r"%(?:\([^)]*\))?[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]*)?[hlL]?[eEfFgGxXosra]").is_(ge(1)), s.string_decoded.matches(not_(r"%(?:\([^)]*\))?[#0 +\x2d]+[sra]")), s.string_decoded.matches(not_(r"%(?:\([^)]*\))?[0-9]+[sra]")), s.string_decoded.matches(not_(r"%(?:\([^)]*\))?(?:\.[0-9]*)?[sra]")), s.string_decoded.matches(not_(r"%\(\)")))

def arm2():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", ["tuple", "constant", "name", "attribute", "call", "subscript", "bin-op", "joined-str"])).has(s.string_decoded.matches(r"^(?:[^%]|%%|%(?:\([^)]*\))?[sra]|%(?:\([^)]*\))?[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]*)?[hlL]?[eEfFgGxXo])*$"), count_matches(s.string_decoded, r"%(?:\([^)]*\))?[sra]").is_(ge(1)), s.string_decoded.matches(not_(r"%\(\)")))

def arm3():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict").no(field("keys", not_("constant")))).has(s.string_decoded.matches(r"^(?:[^%]|%%|%\([\p{L}_][\p{L}\p{N}_]*\)[sra]|%\([\p{L}_][\p{L}\p{N}_]*\)[#0 +\x2d]*(?:[0-9]+)?(?:\.[0-9]+)?[hlL]?[eEfFgGxXo])*$"), count_matches(s.string_decoded, r"%\([\p{L}_][\p{L}\p{N}_]*\)").is_(ge(1)), s.string_decoded.matches(not_(r"%\((?:False|None|True|and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\)")))

def arm4():
    k1 = field("keys", "constant")
    k2 = field("keys", "constant")
    return select.ast("bin-op", tag = "percent").has(field("left", "constant").has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict").has(k1.has(contains("string")), k2.has(contains("string")))).has(k1.start.is_(lt(k2.start)), k1.string_decoded.is_(k2.string_decoded))

def arm5():
    s = field("left", "constant")
    k1 = field("keys", "constant")
    k2 = field("keys", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict").has(k1.has(contains("string")), k2.has(contains("string")))).has(k1.start.is_(lt(k2.start)), k1.string_decoded.is_(k2.string_decoded), s.string_decoded.matches(r"%\(")).emit(s)

def arm6():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict")).has(s.string_decoded.matches(r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]")).emit(s)

def arm7():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), field("right", "dict")).has(s.string_decoded.matches(r"%\((?:|[0-9][^)]*|False|None|True|and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\)[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]")).emit(s)

def arm8(branch):
    s = field("left", "constant")
    base = select.ast("bin-op", tag = "percent").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)")))).has(s.string_decoded.matches(not_(r"^(?:[^%]|%%)*%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[^%#0 +\x2d*0-9.hlLdiouxXeEfFgGcrsa(]")))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]*))?[hlL]?[diuc]")).emit(s)
    elif branch == 1:
        return base.has(s.string_decoded.matches(r"%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?\.\*[hlL]?[diouxXeEfFgGcrsa]")).emit(s)
    elif branch == 2:
        return base.has(s.string_decoded.matches(r"%(?:\([^)]*\))?[#0 +\x2d]*\*(?:\.(?:\*|[0-9]*))?[hlL]?[diouxXeEfFgGcrsa]")).emit(s)
    elif branch == 3:
        return base.has(s.string_decoded.matches(r"%(?:\([^)]*\))?[#0 +\x2d]+[sra]")).emit(s)
    elif branch == 4:
        return base.has(s.string_decoded.matches(r"%(?:\([^)]*\))?[0-9]+(?:\.[0-9]*)?[sra]")).emit(s)
    elif branch == 5:
        return base.has(s.string_decoded.matches(r"%(?:\([^)]*\))?\.[0-9]*[sra]")).emit(s)
    else:
        return base.has(s.string_decoded.matches(r"%\(\)[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]*))?[hlL]?[diouxXeEfFgGcrsa]")).emit(s)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm5(), arm6(), arm7()] + [arm8(branch) for branch in range(7)],
    unless = arm4(),
    suppress = suppress(["UP031"]),
)
