load("python/ruff/noqa-directives.star", "suppress")

SPAWN_QNS = ["os.spawnl", "os.spawnle", "os.spawnlp", "os.spawnlpe", "os.spawnv", "os.spawnve", "os.spawnvp", "os.spawnvpe"]
BLOCKING_QNS = ["os.system", "os.posix_spawn", "os.posix_spawnp", "subprocess.run", "subprocess.call", "subprocess.check_call", "subprocess.check_output", "subprocess.getoutput", "subprocess.getstatusoutput"]
ASYNC_ANC = ["function-def", "class-def", "lambda"]

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f, ancestor("async-function-def", outside = ASYNC_ANC)).has(f.qualified_name.is_(BLOCKING_QNS)).emit(f)

def arm1():
    f = field("func", ["name", "attribute"])
    mode = child(["name", "attribute"])
    return select.ast("call").has(
        f,
        ancestor("async-function-def", outside = ASYNC_ANC),
        child("call-arguments").has(mode),
    ).has(mode.field_index.is_(0), f.qualified_name.is_(SPAWN_QNS), mode.qualified_name.is_("os.P_WAIT")).emit(f)

def arm2():
    f = field("func", ["name", "attribute"])
    mode = field("value", ["name", "attribute"])
    return select.ast("call").has(
        f,
        ancestor("async-function-def", outside = ASYNC_ANC),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "mode"), mode)),
    ).has(f.qualified_name.is_(SPAWN_QNS), mode.qualified_name.is_("os.P_WAIT")).emit(f)

def arm3():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(
        f,
        ancestor("async-function-def", outside = ASYNC_ANC),
    ).no(
        child("call-arguments").has(child(not_("keyword"))),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "mode"))),
    ).has(f.qualified_name.is_(SPAWN_QNS)).emit(f)

def arm4(branch):
    c = select.ast("call")
    f = field("func", ["name", "attribute"])
    mode = child("name")
    lhs = declaration("name")
    a = parent("assign")
    base = c.has(
        f,
        ancestor("async-function-def", outside = ASYNC_ANC),
        child("call-arguments").has(mode.has(lhs.has(a.has(field("value", "attribute", qualified_name = "os.P_WAIT"))))),
    ).has(mode.field_index.is_(0), f.qualified_name.is_(SPAWN_QNS), a.start.is_(lt(c.start)))
    if branch == 0:
        return base.has(lhs.binding_writes.is_(0)).emit(f)
    return base.has(lhs.binding_access.is_("write")).emit(f)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(0), arm4(1)],
    suppress = suppress(["ASYNC221"]),
)
