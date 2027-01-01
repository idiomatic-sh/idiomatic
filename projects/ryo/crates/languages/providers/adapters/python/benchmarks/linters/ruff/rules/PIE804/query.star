load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    k = field("keys", "constant")
    return select.ast("keyword").has(parent("call-arguments").has(parent("call")), field("value", "dict").has(k.has(child("string-part")))).no(field("arg")).has(k.string_decoded.matches(not_(r"^[_\p{XID_Start}][_\p{XID_Continue}]*$")))

def arm1():
    k = field("keys", "constant")
    return select.ast("keyword").has(parent("call-arguments").has(parent("call")), field("value", "dict").has(k.has(child("string-part")))).no(field("arg")).has(k.string_decoded.is_(["False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield"]))

QUERY = query(
    [
        select.ast("keyword").has(parent("call-arguments").has(parent("call")), field("value", "dict").no(child("doublestar"), field("keys", not_("constant")), field("keys", "constant").no(child("string-part")))).no(field("arg")),
        select.ast("keyword").has(parent("call-arguments").has(parent("call")), field("value", "dict").no(field("keys")).count(field("values"), 1)).no(field("arg")),
    ],
    unless = [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PIE804"]),
)
