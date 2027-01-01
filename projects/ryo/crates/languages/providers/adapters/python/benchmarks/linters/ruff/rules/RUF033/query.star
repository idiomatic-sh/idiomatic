load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    fn = field("body", ["function-def", "async-function-def"])
    defval = child(not_("arg"))
    return select.ast("class-def").has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = "dataclasses.dataclass")).first(),
        fn.has(
            field("args", "arguments").has(
                child("parameter-with-default").has(child("arg").first(), defval.last()),
            ),
        ),
    ).has(fn.static_name.is_("__post_init__")).emit(defval)

def arm1():
    fn = field("body", ["function-def", "async-function-def"])
    defval = child(not_("arg"))
    return select.ast("class-def").has(
        field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = "dataclasses.dataclass"))).first(),
        fn.has(
            field("args", "arguments").has(
                child("parameter-with-default").has(child("arg").first(), defval.last()),
            ),
        ),
    ).has(fn.static_name.is_("__post_init__")).emit(defval)

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["RUF033"]),
)
