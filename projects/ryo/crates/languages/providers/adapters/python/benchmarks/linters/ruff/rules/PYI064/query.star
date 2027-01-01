load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    fin = field("value", ["name", "attribute"])
    lit = field("value", ["name", "attribute"])
    return select.ast("ann-assign").has(field("annotation", "subscript").has(fin.first(), field("slice", "subscript").has(lit.first(), field("slice", "constant")))).has(fin.qualified_name.is_(["typing.Final", "typing_extensions.Final"]), lit.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]))

QUERY = query(
    arm0(),
    suppress = suppress(["PYI064"]),
)
