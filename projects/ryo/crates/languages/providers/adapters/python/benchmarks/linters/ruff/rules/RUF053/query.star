load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = child("subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.Generic", "typing_extensions.Generic"]))
    return select.ast("class-def").has(
        field("type-params", "type-params"),
        child("call-arguments").has(s.first()).first(),
    ).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["RUF053"]),
)
