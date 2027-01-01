load("python/ruff/noqa-directives.star", "suppress")

PRINT_QN = "builtins.print"

def arm0():
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "sep"))).no(child("starred")),
    )

def arm1():
    a2 = child(not_("keyword"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "sep"), field("value", not_("constant")).first()).first(), a2).first(),
    ).has(a2.field_index.is_(1))

def arm2():
    a2 = child(not_("keyword"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "sep"), field("value", "constant", string_decoded = not_("")).first()).first(), a2).first(),
    ).has(a2.field_index.is_(1))

def arm3():
    a2 = child(not_("keyword"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "sep")).first(), a2).no(
            child("constant", string_decoded = ""),
            child("joined-str").no(field("values")),
        ).first(),
    ).has(a2.field_index.is_(1))

def arm4():
    a2 = child(not_("keyword"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(child("keyword").no(field("arg")), a2),
    ).has(a2.field_index.is_(1))

def arm5():
    arg = child("constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(arg.no(before(not_("keyword")))).no(child("starred")),
    ).has(arg.field_index.is_(0), arg.string_decoded.is_(""))

def arm6():
    arg = child("joined-str")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(arg.no(field("values"), before(not_("keyword")))).no(child("starred")),
    ).has(arg.field_index.is_(0))

def arm7():
    sv = field("value", "constant")
    arg2 = child(not_("keyword"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(
            child("keyword").has(field("arg", "identifier", text = "sep"), sv.first()).first(),
            child("constant", string_decoded = "").first(),
            arg2,
        ).no(child("keyword").no(field("arg"))),
    ).has(sv.string_decoded.is_(""), arg2.field_index.is_(1))

def arm8():
    sv = field("value", "constant")
    arg2 = child(not_("keyword"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = PRINT_QN),
        child("call-arguments").has(
            child("keyword").has(field("arg", "identifier", text = "sep"), sv.first()).first(),
            child("joined-str").no(field("values")).first(),
            arg2,
        ).no(child("keyword").no(field("arg"))),
    ).has(sv.string_decoded.is_(""), arg2.field_index.is_(1))

QUERY = query(
    [arm0(), arm5(), arm6(), arm7(), arm8()],
    unless = [arm1(), arm2(), arm3(), arm4()],
    suppress = suppress(["FURB105"]),
)
