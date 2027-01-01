load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).has(f.qualified_name.is_("datetime.datetime.strptime"))

def arm1():
    f = field("func", ["name", "attribute"])
    a0 = parent("attribute")
    return select.ast("call").has(f, a0).has(f.qualified_name.is_("datetime.datetime.strptime"), a0.static_name.is_("astimezone"))

def arm2():
    f = field("func", ["name", "attribute"])
    r1 = parent("attribute")
    a1 = parent("attribute")
    return select.ast("call").has(f, r1.has(parent("call").has(a1))).has(f.qualified_name.is_("datetime.datetime.strptime"), r1.static_name.is_("replace"), a1.static_name.is_("astimezone"))

def arm3():
    f = field("func", ["name", "attribute"])
    r1 = parent("attribute")
    r2 = parent("attribute")
    a2 = parent("attribute")
    return select.ast("call").has(f, r1.has(parent("call").has(r2.has(parent("call").has(a2))))).has(f.qualified_name.is_("datetime.datetime.strptime"), r1.static_name.is_("replace"), r2.static_name.is_("replace"), a2.static_name.is_("astimezone"))

def arm4():
    kw = select.ast("keyword")
    r = field("func", "attribute")
    c = field("value", "call")
    f = field("func", ["name", "attribute"])
    v = field("value")
    return kw.has(parent("call-arguments").has(parent("call").has(r.has(c.has(f).first()))), field("arg", "identifier"), v.first()).has(f.qualified_name.is_("datetime.datetime.strptime"), r.static_name.is_("replace"), kw.static_name.is_("tzinfo"), v.text.is_(not_("None"))).emit(c)

def arm5():
    fmt = select.ast("constant")
    c = parent("call")
    f = field("func", ["name", "attribute"])
    return fmt.has(parent("call-arguments").has(c.has(f))).no(after("keyword")).count(after(), 1).has(f.qualified_name.is_("datetime.datetime.strptime"), fmt.string_decoded.matches(r"(?s)%z")).emit(c)

def arm6():
    c = parent("call")
    f = field("func", ["name", "attribute"])
    return select.ast("joined-str").has(parent("call-arguments").has(c.has(f)), contains(["fstring-middle", "string"], outside = "formatted-value", matches = r"(?s)%z")).no(after("keyword")).count(after(), 1).has(f.qualified_name.is_("datetime.datetime.strptime")).emit(c)

def arm7():
    kw = select.ast("keyword")
    c = parent("call")
    f = field("func", ["name", "attribute"])
    return kw.has(parent("call-arguments").has(c.has(f)), field("arg", "identifier"), field("value", "joined-str").has(contains(["fstring-middle", "string"], outside = "formatted-value", matches = r"(?s)%z")).first()).has(f.qualified_name.is_("datetime.datetime.strptime"), kw.static_name.is_("format")).emit(c)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
    ],
    suppress = suppress(["DTZ007"]),
)
