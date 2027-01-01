load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    s = child("constant")
    return select.ast("call").has(parent("expr"), f, child("call-arguments").has(s.has(child("string-part")).no(after("starred"), after("keyword")).count(after(), 1).count(before(not_("keyword")), 1))).has(f.qualified_name.is_("builtins.setattr"), s.string_decoded.is_(not_("__debug__")), s.string_decoded.matches(r"^[_\p{XID_Start}][_\p{XID_Continue}]*$"), s.string_decoded.is_(not_(["False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield"])))

def arm1():
    f = field("func", ["name", "attribute"])
    s = child("constant")
    return select.ast("call").has(parent("expr"), f, child("call-arguments").has(s.has(child("string-part")).count(after(), 1).count(before(not_("keyword")), 1))).has(f.qualified_name.is_("builtins.setattr"), s.string_decoded.matches(r"^__"), s.string_decoded.matches(not_(r"__$")))

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["B010"]),
)
