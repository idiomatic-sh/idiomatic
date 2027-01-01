load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.has(child("arguments").count(child(), 2)).has(c.static_name.is_("cmd"), c.qualified_name.is_("System.cmd"))

def arm1():
    c = select.ast("call")
    return c.has(child("arguments").has(child("list").no(before(), child("keywords").has(child("pair", static_name = "env")))).count(child(), 3)).has(c.static_name.is_("cmd"), c.qualified_name.is_("System.cmd"))

def arm2():
    c = select.ast("call")
    return c.has(child("arguments").has(child("keywords").no(before(), child("pair", static_name = "env"))).count(child(), 3)).has(c.static_name.is_("cmd"), c.qualified_name.is_("System.cmd"))

def arm3():
    c = select.ast("call")
    return c.has(child("arguments").has(child("list").no(before(), child("keywords").has(child("pair", static_name = "env")))).count(child(), 2)).has(c.static_name.is_("open_port"), c.qualified_name.is_(":erlang.open_port"))

def arm4():
    c = select.ast("call")
    return c.has(child("arguments").has(child("keywords").no(before(), child("pair", static_name = "env"))).count(child(), 2)).has(c.static_name.is_("open_port"), c.qualified_name.is_(":erlang.open_port"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["Credo.Check.Warning.LeakyEnvironment"]),
)
