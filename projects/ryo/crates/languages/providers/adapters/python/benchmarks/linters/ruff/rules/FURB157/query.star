load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    s = child("constant")
    base = select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "decimal.Decimal"),
        child("call-arguments").has(s.has(child("string-part")).no(after())).no(child("keyword").has(field("arg", "identifier", text = "value"))),
    ).has(s.string_decoded.matches(not_(r"^(?:[^0-9]*[0-9]){641}")))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"^[ \t\x0c]*_*[+]?_*[0-9](?:_*[0-9])*_*[ \t\x0c]*$")).emit(s)
    return base.has(s.string_decoded.matches(r"^[ \t\x0c]*_*-_*[0-9_]*[1-9][0-9_]*_*[ \t\x0c]*$")).emit(s)

def arm1(branch):
    s = field("value", "constant")
    base = select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "decimal.Decimal"),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "value"), s.has(child("string-part")))),
    ).has(s.string_decoded.matches(not_(r"^(?:[^0-9]*[0-9]){641}")))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"^[ \t\x0c]*_*[+]?_*[0-9](?:_*[0-9])*_*[ \t\x0c]*$")).emit(s)
    return base.has(s.string_decoded.matches(r"^[ \t\x0c]*_*-_*[0-9_]*[1-9][0-9_]*_*[ \t\x0c]*$")).emit(s)

def arm2():
    fc = child("call")
    s = child("constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "decimal.Decimal"),
        child("call-arguments").has(
            fc.has(
                field("func", ["name", "attribute"], qualified_name = "builtins.float"),
                child("call-arguments").has(s.has(child("string-part")).no(after(), before())),
            ).no(after()),
        ).no(child("keyword").has(field("arg", "identifier", text = "value"))),
    ).has(s.string_decoded.matches(r"(?i)^\s*[+-]?(?:inf|infinity|nan)\s*$")).emit(fc)

def arm3():
    fc = field("value", "call")
    s = child("constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "decimal.Decimal"),
        child("call-arguments").has(
            child("keyword").has(
                field("arg", "identifier", text = "value"),
                fc.has(
                    field("func", ["name", "attribute"], qualified_name = "builtins.float"),
                    child("call-arguments").has(s.has(child("string-part")).no(after(), before())),
                ),
            ),
        ),
    ).has(s.string_decoded.matches(r"(?i)^\s*[+-]?(?:inf|infinity|nan)\s*$")).emit(fc)

QUERY = query(
    [arm0(0), arm0(1), arm1(0), arm1(1), arm2(), arm3()],
    suppress = suppress(["FURB157"]),
)
