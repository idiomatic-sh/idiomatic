load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("func", ["name", "attribute"])
    return select.ast("call").has(a).has(a.qualified_name.is_(["builtins.IOError", "builtins.EnvironmentError", "builtins.WindowsError", "os.error", "mmap.error", "resource.error", "select.error", "socket.error"])).emit(a)

def arm1():
    a = field("exc", ["name", "attribute"])
    return select.ast("raise").has(a).has(a.qualified_name.is_(["builtins.IOError", "builtins.EnvironmentError", "builtins.WindowsError", "os.error", "mmap.error", "resource.error", "select.error", "socket.error"])).emit(a)

def arm2():
    a = field("type", ["name", "attribute"])
    return select.ast("except-handler").has(a).has(a.qualified_name.is_(["builtins.IOError", "builtins.EnvironmentError", "builtins.WindowsError", "os.error", "mmap.error", "resource.error", "select.error", "socket.error"])).emit(a)

def arm3():
    t = field("type", "tuple")
    a = contains(["name", "attribute"])
    return select.ast("except-handler").has(t.has(a)).has(a.qualified_name.is_(["builtins.IOError", "builtins.EnvironmentError", "builtins.WindowsError", "os.error", "mmap.error", "resource.error", "select.error", "socket.error"])).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["UP024"]),
)
