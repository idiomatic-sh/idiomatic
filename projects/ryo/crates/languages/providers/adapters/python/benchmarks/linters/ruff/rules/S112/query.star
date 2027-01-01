load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("type", ["name", "attribute"])
    return select.ast("except-handler").has(t).count(field("body", "continue"), 1).has(t.qualified_name.is_(["builtins.Exception", "builtins.BaseException"]))

def arm1():
    t = field("elts", ["name", "attribute"])
    return select.ast("except-handler").has(field("type", "tuple").has(t)).count(field("body", "continue"), 1).has(t.qualified_name.is_(["builtins.Exception", "builtins.BaseException"]))

QUERY = query(
    [
        select.ast("except-handler").no(field("type")).count(field("body", "continue"), 1),
        arm0(),
        arm1(),
    ],
    suppress = suppress(["S112"]),
)
