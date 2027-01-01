load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    s = select.ast("constant")
    f = field("func", ["name", "attribute"])
    base = s.has(child("string-part"), parent("call-arguments").has(parent("call").has(f))).count(after(not_("keyword")), 1).has(f.qualified_name.is_("builtins.open"))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"[^rwaxUbt+]"))
    elif branch == 1:
        return base.has(s.string_decoded.matches(r"r.*r|w.*w|a.*a|x.*x|U.*U|b.*b|t.*t|\+.*\+|r.*w|w.*r|r.*a|a.*r|r.*x|x.*r|w.*a|a.*w|w.*x|x.*w|a.*x|x.*a|U.*[wax]|[wax].*U|b.*t|t.*b"))
    else:
        return base.has(s.string_decoded.matches(r"^[bt+]*$"))

def arm1(branch):
    a = field("arg", "identifier")
    s = field("value", "constant")
    f = field("func", ["name", "attribute"])
    base = select.ast("keyword").has(a, s.has(child("string-part")).first(), parent("call-arguments").has(parent("call").has(f))).has(f.qualified_name.is_("builtins.open"), a.text.is_("mode"))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"[^rwaxUbt+]")).emit(s)
    elif branch == 1:
        return base.has(s.string_decoded.matches(r"r.*r|w.*w|a.*a|x.*x|U.*U|b.*b|t.*t|\+.*\+|r.*w|w.*r|r.*a|a.*r|r.*x|x.*r|w.*a|a.*w|w.*x|x.*w|a.*x|x.*a|U.*[wax]|[wax].*U|b.*t|t.*b")).emit(s)
    else:
        return base.has(s.string_decoded.matches(r"^[bt+]*$")).emit(s)

def arm2(branch):
    s = select.ast("constant")
    op = field("func", "attribute")
    pf = field("func", ["name", "attribute"])
    base = s.has(child("string-part"), parent("call-arguments").has(parent("call").has(op.has(field("value", "call").has(pf).first())))).no(after(not_("keyword"))).has(op.static_name.is_("open"), pf.qualified_name.is_("pathlib.Path"))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"[^rwaxUbt+]"))
    elif branch == 1:
        return base.has(s.string_decoded.matches(r"r.*r|w.*w|a.*a|x.*x|U.*U|b.*b|t.*t|\+.*\+|r.*w|w.*r|r.*a|a.*r|r.*x|x.*r|w.*a|a.*w|w.*x|x.*w|a.*x|x.*a|U.*[wax]|[wax].*U|b.*t|t.*b"))
    else:
        return base.has(s.string_decoded.matches(r"^[bt+]*$"))

def arm3(branch):
    a = field("arg", "identifier")
    s = field("value", "constant")
    op = field("func", "attribute")
    pf = field("func", ["name", "attribute"])
    base = select.ast("keyword").has(a, s.has(child("string-part")).first(), parent("call-arguments").has(parent("call").has(op.has(field("value", "call").has(pf).first())))).has(op.static_name.is_("open"), pf.qualified_name.is_("pathlib.Path"), a.text.is_("mode"))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"[^rwaxUbt+]")).emit(s)
    elif branch == 1:
        return base.has(s.string_decoded.matches(r"r.*r|w.*w|a.*a|x.*x|U.*U|b.*b|t.*t|\+.*\+|r.*w|w.*r|r.*a|a.*r|r.*x|x.*r|w.*a|a.*w|w.*x|x.*w|a.*x|x.*a|U.*[wax]|[wax].*U|b.*t|t.*b")).emit(s)
    else:
        return base.has(s.string_decoded.matches(r"^[bt+]*$")).emit(s)

QUERY = query(
    [arm0(branch) for branch in range(3)] + [arm1(branch) for branch in range(3)] + [arm2(branch) for branch in range(3)] + [arm3(branch) for branch in range(3)],
    suppress = suppress(["PLW1501"]),
)
