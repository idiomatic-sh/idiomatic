load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("with").has(field("items", "withitem").has(field("context-expr", "call").has(f))).no(field("body").has(contains(["yield", "yield-from"])), field("body", ["async-with", "async-for"]), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains(["await", "async-with", "async-for"], outside = ["function-def", "async-function-def", "class-def", "lambda"])), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("comprehension", outside = ["function-def", "async-function-def", "class-def", "lambda"]).has(child("name-token", text = "async")))).has(f.qualified_name.is_(["asyncio.timeout", "asyncio.timeout_at", "anyio.move_on_after", "anyio.fail_after", "anyio.CancelScope", "trio.CancelScope", "trio.fail_after", "trio.fail_at", "trio.move_on_after", "trio.move_on_at"]))

def arm1():
    f = field("func", ["name", "attribute"])
    return select.ast("async-with").has(field("items", "withitem").has(field("context-expr", "call").has(f)).last()).no(field("body").has(contains(["yield", "yield-from"])), field("body", ["async-with", "async-for"]), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains(["await", "async-with", "async-for"], outside = ["function-def", "async-function-def", "class-def", "lambda"])), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("comprehension", outside = ["function-def", "async-function-def", "class-def", "lambda"]).has(child("name-token", text = "async")))).has(f.qualified_name.is_(["asyncio.timeout", "asyncio.timeout_at", "anyio.move_on_after", "anyio.fail_after", "anyio.CancelScope", "trio.CancelScope", "trio.fail_after", "trio.fail_at", "trio.move_on_after", "trio.move_on_at"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["ASYNC100"]),
)
