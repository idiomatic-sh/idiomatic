load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("value", "attribute")
    s = field("slice", "constant")
    return select.ast("subscript").has(a, s.has(child("string-part"))).has(a.static_name.is_("__dict__"), s.string_decoded.is_("__annotations__"))

def arm1():
    s = select.ast("constant")
    c = parent("call")
    g = field("func", "attribute")
    d = field("value", "attribute")
    return s.has(child("string-part"), parent("call-arguments").has(c.has(g.has(d)))).no(after(), before("keyword")).count(before(), 0).has(g.static_name.is_("get"), d.static_name.is_("__dict__"), s.string_decoded.is_("__annotations__")).emit(c)

def arm2():
    s = select.ast("constant")
    c = parent("call")
    g = field("func", "attribute")
    d = field("value", "attribute")
    return s.has(child("string-part"), parent("call-arguments").has(c.has(g.has(d)))).no(after(), before("keyword")).count(before(), 1).has(g.static_name.is_("get"), d.static_name.is_("__dict__"), s.string_decoded.is_("__annotations__")).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["RUF063"]),
)
