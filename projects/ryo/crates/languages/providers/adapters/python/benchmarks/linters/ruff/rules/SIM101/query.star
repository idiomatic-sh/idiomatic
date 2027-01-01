load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    b = select.ast("bool-op")
    c1 = field("values", "call")
    f1 = field("func", ["name", "attribute"])
    x1 = child(not_("keyword"))
    c2 = field("values", "call", start = gt(c1.start))
    f2 = field("func")
    x2 = child(not_("keyword"))
    return b.has(
        child("name-token", text = "or"),
        c1.has(
            f1,
            child("call-arguments").has(x1.first()).no(child("keyword")).count(child(not_("keyword")), 2).first(),
        ),
        c2.has(
            f2,
            child("call-arguments").has(x2.first()).no(child("keyword")).count(child(not_("keyword")), 2).first(),
        ).first(),
    ).has(
        c2.field_index.is_(c1.field_index + 1),
        f1.qualified_name.is_("builtins.isinstance"),
        f2.qualified_name.is_("builtins.isinstance"),
        x1.expression_key.is_(x2.expression_key),
    ).keyed(c1)

def arm1():
    b = select.ast("bool-op")
    c0 = field("values", "call")
    f0 = field("func", ["name", "attribute"])
    x0 = child(not_("keyword"))
    c1 = field("values", "call", start = gt(c0.start))
    f1 = field("func")
    x1 = child(not_("keyword"))
    return b.has(
        child("name-token", text = "or"),
        c0.has(
            f0,
            child("call-arguments").has(x0.first()).no(child("keyword")).count(child(not_("keyword")), 2).first(),
        ),
        c1.has(
            f1,
            child("call-arguments").has(x1.first()).no(child("keyword")).count(child(not_("keyword")), 2).first(),
        ).first(),
    ).has(
        c1.field_index.is_(c0.field_index + 1),
        f0.qualified_name.is_("builtins.isinstance"),
        f1.qualified_name.is_("builtins.isinstance"),
        x0.expression_key.is_(x1.expression_key),
    ).keyed(c1)

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["SIM101"]),
)
