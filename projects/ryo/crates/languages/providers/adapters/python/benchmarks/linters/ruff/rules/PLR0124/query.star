load("python/ruff/noqa-directives.star", "suppress")

PURE_FNS = ["builtins.id", "builtins.len", "builtins.type", "builtins.int", "builtins.bool", "builtins.str", "builtins.repr", "builtins.bytes"]

def arm0():
    a = field("left", "name")
    b = field("comparators", "name")
    return select.ast("compare").has(a, b).has(b.field_index.is_(0), a.static_name.is_(b.static_name)).emit(a)

def arm1():
    a = field("comparators", "name")
    b = field("comparators", "name", start = gt(a.start))
    return select.ast("compare").has(a, b.first()).has(b.field_index.is_(a.field_index + 1), a.static_name.is_(b.static_name)).emit(a)

def arm2():
    a = field("left", "call")
    f1 = field("func", ["name", "attribute"])
    arg1 = child("name")
    b = field("comparators", "call")
    f2 = field("func", ["name", "attribute"])
    arg2 = child("name")
    return select.ast("compare").has(
        a.has(f1, child("call-arguments").has(arg1.no(after(), before()).first()).first()),
        b.has(f2, child("call-arguments").has(arg2.no(after(), before()).first()).first()),
    ).has(b.field_index.is_(0), f1.qualified_name.is_(PURE_FNS), f1.qualified_name.is_(f2.qualified_name), arg1.static_name.is_(arg2.static_name)).emit(a)

def arm3():
    a = field("comparators", "call")
    f1 = field("func", ["name", "attribute"])
    arg1 = child("name")
    b = field("comparators", "call", start = gt(a.start))
    f2 = field("func")
    arg2 = child("name")
    arg2_last = child()
    return select.ast("compare").has(
        a.has(f1, child("call-arguments").has(arg1.no(after(), before()).first()).first()),
        b.has(f2, child("call-arguments").has(arg2.first(), arg2_last.last()).first()).first(),
    ).has(
        b.field_index.is_(a.field_index + 1),
        arg2.start.is_(arg2_last.start),
        f1.qualified_name.is_(PURE_FNS),
        f1.qualified_name.is_(f2.qualified_name),
        arg1.static_name.is_(arg2.static_name),
    ).emit(a)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    suppress = suppress(["PLR0124"]),
)
