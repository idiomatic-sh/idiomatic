load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = select.ast("name", qualified_name = "builtins.super")
    fn = nearest(["function-def", "async-function-def"], static_name = not_("__new__"))
    b = field("body", not_(["function-def", "async-function-def", "class-def"]))
    return s.has(
        parent("attribute").has(parent("call")),
        fn.has(ancestor("class-def"), b).no(ancestor(["function-def", "async-function-def", "lambda"], outside = "class-def")),
    ).has(s.start.is_(ge(b.start)), s.end.is_(le(b.end)))

QUERY = query(
    arm0(),
    suppress = suppress(["PLW0245"]),
)
