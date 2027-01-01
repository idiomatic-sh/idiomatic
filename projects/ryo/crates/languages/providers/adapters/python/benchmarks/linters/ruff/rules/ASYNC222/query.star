load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f, nearest(["async-function-def", "function-def", "class-def", "lambda"]).has(child("name-token", text = "async"))).has(f.qualified_name.is_(["os.wait", "os.wait3", "os.wait4", "os.waitid", "os.waitpid"])).emit(f)

QUERY = query(
    arm0(),
    suppress = suppress(["ASYNC222"]),
)
