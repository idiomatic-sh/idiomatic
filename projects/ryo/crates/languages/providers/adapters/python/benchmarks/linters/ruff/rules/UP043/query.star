load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("value", ["name", "attribute"])
    last = field("elts", "constant")
    return select.ast("subscript").has(v.first(), field("slice", "tuple").has(last.no(before())).count(field("elts"), 2)).has(v.qualified_name.is_(["typing.Generator", "typing_extensions.Generator", "collections.abc.Generator", "typing.AsyncGenerator", "typing_extensions.AsyncGenerator", "collections.abc.AsyncGenerator"]), last.text.is_("None"))

def arm1():
    v = field("value", ["name", "attribute"])
    last = field("elts", "constant")
    return select.ast("subscript").has(v.first(), field("slice", "tuple").has(last.no(before())).count(field("elts"), 3)).has(v.qualified_name.is_(["typing.Generator", "typing_extensions.Generator", "collections.abc.Generator"]), last.text.is_("None"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["UP043"]),
)
