load("python/ruff/noqa-directives.star", "suppress")

UTF8_RE = r"(?i)^(?:utf-8|utf8|utf_8|u8|utf|cp65001)$"

def arm0():
    a = field("func", "attribute")
    r = field("value", "constant")
    return select.ast("call").has(a.has(r.has(child("string-part")))).no(
        child("call-arguments").count(child(), gt(1)),
        child("call-arguments").has(child(not_(["constant", "keyword"]))),
        child("call-arguments").has(child("constant").no(child("string-part"))),
        child("call-arguments").has(child("keyword").no(field("arg"))),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = not_("encoding")))),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier"), field("value", not_("constant")))),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier"), field("value", "constant").no(child("string-part")))),
    ).has(a.static_name.is_("encode"), r.string_decoded.matches(r"^[[:ascii:]]*$"))

def arm1():
    a = field("func", "attribute")
    s = child("constant")
    return select.ast("call").has(a, child("call-arguments").has(s.has(child("string-part")))).has(a.static_name.is_("encode"), s.string_decoded.matches(not_(UTF8_RE)))

def arm2():
    a = field("func", "attribute")
    s = field("value", "constant")
    return select.ast("call").has(a, child("call-arguments").has(child("keyword").has(field("arg", "identifier"), s.has(child("string-part"))))).has(a.static_name.is_("encode"), s.string_decoded.matches(not_(UTF8_RE)))

def arm3():
    a = field("func", "attribute")
    s = child("constant")
    return select.ast("call").has(a.has(field("value", "constant").has(child("string-part"))), child("call-arguments").has(s.has(child("string-part")).no(after(), before()))).has(a.static_name.is_("encode"), s.string_decoded.matches(UTF8_RE))

def arm4():
    a = field("func", "attribute")
    s = child("constant")
    return select.ast("call").has(a.has(field("value", "joined-str")), child("call-arguments").has(s.has(child("string-part")).no(after(), before()))).has(a.static_name.is_("encode"), s.string_decoded.matches(UTF8_RE))

def arm5():
    a = field("func", "attribute")
    s = field("value", "constant")
    return select.ast("call").has(a.has(field("value", "constant").has(child("string-part"))), child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "encoding"), s.has(child("string-part"))).no(after(), before()))).has(a.static_name.is_("encode"), s.string_decoded.matches(UTF8_RE))

def arm6():
    a = field("func", "attribute")
    s = field("value", "constant")
    return select.ast("call").has(a.has(field("value", "joined-str")), child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "encoding"), s.has(child("string-part"))).no(after(), before()))).has(a.static_name.is_("encode"), s.string_decoded.matches(UTF8_RE))

QUERY = query(
    [arm0(), arm3(), arm4(), arm5(), arm6()],
    unless = [arm1(), arm2()],
    suppress = suppress(["UP012"]),
)
