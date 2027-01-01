load("python/ruff/noqa-directives.star", "suppress")

def fmt_func(s, str_only = False):
    part = child("string-part") if str_only else child(["string-part", "bytes-part"])
    return field("func", "attribute").has(s.has(part).first(), field("attr", "identifier", text = "format"))

def arm0():
    s = field("value", "constant")
    return select.ast("call").has(
        fmt_func(s, str_only = True),
        child("call-arguments").has(child()),
    ).no(
        child("call-arguments").has(child("starred")),
        child("call-arguments").has(child("keyword").no(field("arg"))),
        child("call-arguments").has(contains("constant").has(child(["string-part", "bytes-part"]))),
    ).has(s.string_decoded.matches(r"^(?:[^{}]|\{\{|\}\}|\{(?:[0-9]+|[a-zA-Z_][a-zA-Z0-9_]*)?(?:\.[a-zA-Z_][a-zA-Z0-9_]*|\[[^\]]+\])*(?:![rsa])?(?::[^{}]*)?\})*$"))

def arm_gettext():
    c = child("call")
    return select.ast("call").has(
        field("func", "name", static_name = ["_", "gettext", "ngettext", "pgettext", "npgettext"]),
        child("call-arguments").has(c),
    ).emit(c)

def arm1():
    arg = child()
    return select.ast("call").has(
        field("func", "attribute").has(field("value", "constant").has(child(["string-part", "bytes-part"])).first(), field("attr", "identifier", text = "format")),
        child("call-arguments").has(arg),
    ).has(arg.line.is_(lt(arg.end_line)))

def arm2():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s)).no(child("call-arguments").has(child("keyword"))).has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{[a-zA-Z_]"))

def arm3():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s)).no(child("call-arguments").count(child(not_("keyword")), gt(1))).has(s.string_decoded.matches(not_(r"\{\{")), count_matches(s.string_decoded, r"\{(?:[:!.\[]|\})").is_(gt(1)))

def arm4():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s)).no(child("call-arguments").count(child(not_("keyword")), gt(1))).has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*[1-9][0-9]*(?:[:!}]|\.[a-zA-Z_]|\[)"))

def arm5():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s)).no(child("call-arguments").count(child(not_("keyword")), gt(2))).has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*[2-9][0-9]*(?:[:!}]|\.[a-zA-Z_]|\[)"))

def arm6():
    s = field("value", "constant")
    arg = child(not_("keyword"))
    return select.ast("call").has(fmt_func(s), child("call-arguments").has(arg)).has(arg.field_index.is_(0), count_matches(s.string_decoded, r"\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)").is_(gt(1)), arg.expression_pure.is_(0))

def arm7():
    s = field("value", "constant")
    kv = field("value")
    return select.ast("call").has(fmt_func(s), child("call-arguments").has(child("keyword").has(kv.first())).count(child("keyword"), 1)).has(count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{[a-zA-Z_]").is_(gt(1)), kv.expression_pure.is_(0))

def arm8():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s), child("call-arguments").has(child("lambda").has(contains(["call", "subscript"])))).has(count_matches(s.string_decoded, r"\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)").is_(gt(1)))

def arm9():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s), child("call-arguments").has(child("subscript"))).has(count_matches(s.string_decoded, r"\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)").is_(gt(1)))

QUERY = query(
    arm0(),
    unless = [arm_gettext(), arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8(), arm9()],
    suppress = suppress(["UP032"]),
)
