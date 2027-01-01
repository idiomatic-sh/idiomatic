load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f, ancestor("async-function-def", outside = ["function-def", "class-def", "lambda"])).has(f.qualified_name.is_(["subprocess.Popen", "os.popen"])).emit(f)

def arm1():
    f = field("func", ["name", "attribute"])
    mode = contains(not_("keyword"), outside = "call")
    return select.ast("call").has(f, ancestor("async-function-def", outside = ["function-def", "class-def", "lambda"]), mode.has(parent("call-arguments"))).has(mode.field_index.is_(0), f.qualified_name.is_(["os.spawnl", "os.spawnle", "os.spawnlp", "os.spawnlpe", "os.spawnv", "os.spawnve", "os.spawnvp", "os.spawnvpe"])).emit(f)

def arm2():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f, ancestor("async-function-def", outside = ["function-def", "class-def", "lambda"]), contains("keyword", outside = "call").has(field("arg", "identifier", text = "mode"), parent("call-arguments"))).has(f.qualified_name.is_(["os.spawnl", "os.spawnle", "os.spawnlp", "os.spawnlpe", "os.spawnv", "os.spawnve", "os.spawnvp", "os.spawnvpe"])).emit(f)

def arm3():
    f = field("func", ["name", "attribute"])
    mode = contains(["name", "attribute"], outside = "call")
    return select.ast("call").has(f, mode.has(parent("call-arguments"))).has(mode.field_index.is_(0), mode.qualified_name.is_("os.P_WAIT")).emit(f)

def arm4():
    f = field("func", ["name", "attribute"])
    mode = field("value", ["name", "attribute"])
    return select.ast("call").has(f, contains("keyword", outside = "call").has(field("arg", "identifier", text = "mode"), mode, parent("call-arguments"))).has(mode.qualified_name.is_("os.P_WAIT")).emit(f)

def arm5(branch):
    c = select.ast("call")
    f = field("func", ["name", "attribute"])
    mode = contains("name", outside = "call")
    lhs = declaration("name")
    a = parent("assign")
    base = c.has(f, mode.has(parent("call-arguments"), lhs.has(a.has(field("value", "attribute", qualified_name = "os.P_WAIT"))))).has(mode.field_index.is_(0), a.start.is_(lt(c.start)))
    if branch == 0:
        return base.has(lhs.binding_writes.is_(0)).emit(f)
    else:
        return base.has(lhs.binding_access.is_("write")).emit(f)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    unless = [arm3(), arm4()] + [arm5(branch) for branch in range(2)],
    suppress = suppress(["ASYNC220"]),
)
