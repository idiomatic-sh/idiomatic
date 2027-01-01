load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = select.ast("constant")
    outer = parent("call")
    a = field("func", "attribute")
    bf = field("func", ["name", "attribute"])
    return s.has(child("string-part"), parent("call-arguments").has(outer.has(a.has(field("value", "call").has(bf))))).no(after(), before()).has(a.static_name.is_("count"), bf.qualified_name.is_("builtins.bin"), s.string_decoded.is_("1")).emit(outer)

def arm1():
    bf = field("func", ["name", "attribute"])
    ba = child("call-arguments")
    a = parent("attribute")
    outer = parent("call")
    return select.ast("call").has(bf, ba, a.has(outer)).has(a.static_name.is_("count"), bf.qualified_name.is_("builtins.bin"), ba.text.is_("()")).emit(outer)

def arm2():
    bf = field("func", ["name", "attribute"])
    a = parent("attribute")
    outer = parent("call")
    return select.ast("call").has(bf, child("call-arguments").count(child(), gt(1)), a.has(outer)).has(a.static_name.is_("count"), bf.qualified_name.is_("builtins.bin")).emit(outer)

def arm3():
    bf = field("func", ["name", "attribute"])
    a = parent("attribute")
    outer = parent("call")
    return select.ast(["starred", "keyword"]).has(parent("call-arguments").has(parent("call").has(bf, a.has(outer)))).has(a.static_name.is_("count"), bf.qualified_name.is_("builtins.bin")).emit(outer)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["FURB161"]),
)
