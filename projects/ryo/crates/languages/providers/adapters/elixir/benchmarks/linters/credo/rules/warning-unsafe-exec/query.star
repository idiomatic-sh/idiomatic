load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.has(child("arguments").count(child(), 1)).has(c.static_name.is_("cmd"), c.qualified_name.is_(":os.cmd"))

def arm1():
    c = select.ast("call")
    return c.has(child("arguments").count(child(), 2)).has(c.static_name.is_("cmd"), c.qualified_name.is_(":os.cmd"))

def arm2():
    c = select.ast("call")
    return c.has(child("arguments").has(child("tuple").has(child("atom", static_name = "spawn").no(prior())).no(prior())).count(child(), 2)).has(c.static_name.is_("open_port"), c.qualified_name.is_(":erlang.open_port"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["Credo.Check.Warning.UnsafeExec"]),
)
