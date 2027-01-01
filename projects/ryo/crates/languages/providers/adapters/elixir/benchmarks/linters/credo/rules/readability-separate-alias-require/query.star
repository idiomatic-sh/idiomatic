load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call", static_name = ["alias", "require"])
    pt = field("target", "identifier")
    return c.has(
        parent("do-block").has(parent("call").has(field("target", "identifier", static_name = "defmodule"))),
        prior("call").has(pt),
        after_same("static_name", "call").first(),
    ).has(pt.static_name.is_(not_(c.static_name)))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.SeparateAliasRequire"]),
)
