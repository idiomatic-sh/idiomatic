load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    p = field("body", "pass")
    t = field("test", ["name", "attribute"])
    base = select.ast("if").has(p, t).no(field("orelse")).count(field("body"), 1)
    if branch == 0:
        return base.has(t.qualified_name.is_(["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"])).emit(p)
    else:
        return base.has(t.static_name.is_("TYPE_CHECKING")).emit(p)

QUERY = query(
    [arm0(branch) for branch in range(2)],
    suppress = suppress(["TC005"]),
)
