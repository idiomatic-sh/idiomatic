load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.has(ancestor("unary-operator", op = "@")).has(c.static_name.is_(["fetch_env", "fetch_env!", "get_all_env", "get_env"]), c.qualified_name.is_(["Application.fetch_env", "Application.fetch_env!", "Application.get_all_env", "Application.get_env"]))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.ApplicationConfigInModuleAttribute"]),
)
