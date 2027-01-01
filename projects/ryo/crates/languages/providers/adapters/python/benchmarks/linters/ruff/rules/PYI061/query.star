load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    lf = field("value", ["name", "attribute"])
    n = field("slice", "constant")
    return select.ast("subscript").has(lf.first(), n).has(lf.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), n.text.is_("None")).emit(n)

def arm1():
    lf = field("value", ["name", "attribute"])
    n = field("elts", "constant")
    return select.ast("subscript").has(lf.first(), field("slice", "tuple").has(n)).has(lf.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), n.text.is_("None")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PYI061"]),
)
