load("python/ruff/noqa-directives.star", "suppress")

NT_QNS = ["typing.NamedTuple", "typing_extensions.NamedTuple"]
KEYWORDS = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break",
    "class", "continue", "def", "del", "elif", "else", "except", "finally",
    "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal",
    "not", "or", "pass", "raise", "return", "try", "while", "with", "yield",
]

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("assign").has(
        field("targets", "name"),
        field("value", "call").has(
            f,
            child("call-arguments").has(child(not_("keyword")).no(after(), before(not_("keyword")))).no(child("keyword").no(field("arg"))),
        ),
    ).count(field("targets"), 1).has(f.qualified_name.is_(NT_QNS))

def arm1():
    f = field("func", ["name", "attribute"])
    return select.ast("assign").has(
        field("targets", "name"),
        field("value", "call").has(
            f,
            child("call-arguments").has(
                child("list").no(
                    after("keyword"),
                    before(),
                    field("elts", not_("tuple")),
                    field("elts", "tuple").count(field("elts"), 0),
                    field("elts", "tuple").count(field("elts"), 1),
                    field("elts", "tuple").count(field("elts"), gt(2)),
                    field("elts", "tuple").has(field("elts", not_("constant")).no(after())),
                    field("elts", "tuple").has(field("elts", "constant").no(after(), child("string-part"))),
                    field("elts", "tuple").has(field("elts", "starred").no(before())),
                ).count(after(), 1),
            ),
        ),
    ).count(field("targets"), 1).has(f.qualified_name.is_(NT_QNS))

def arm2(branch):
    f = field("func", ["name", "attribute"])
    e1 = field("elts", "constant")
    base = select.ast("assign").has(
        field("value", "call").has(
            f,
            child("call-arguments").has(child("list").has(field("elts", "tuple").has(e1.has(child("string-part")).no(after()))).no(before()).count(after(), 1)),
        ),
    ).has(f.qualified_name.is_(NT_QNS))
    if branch == 0:
        return base.has(e1.string_decoded.matches(not_(r"^[_\p{XID_Start}][_\p{XID_Continue}]*$")))
    elif branch == 1:
        return base.has(e1.string_decoded.is_(KEYWORDS))
    return base.has(e1.string_decoded.matches(r"^__"), e1.string_decoded.matches(r"__$"))

QUERY = query(
    [arm0(), arm1()],
    unless = [arm2(0), arm2(1), arm2(2)],
    suppress = suppress(["UP014"]),
)
