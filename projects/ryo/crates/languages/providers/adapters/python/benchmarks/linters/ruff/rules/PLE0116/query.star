load("python/ruff/noqa-directives.star", "suppress")

LOOPS = ["for", "async-for", "while"]
DEF_OUT = ["function-def", "async-function-def", "class-def"]
LOOP_DEF_OUT = LOOPS + DEF_OUT

def arm0():
    c = field("finalbody", "continue")
    return select.ast(["try", "try-star"]).has(c).emit(c)

def arm1():
    c = contains("continue", outside = LOOP_DEF_OUT)
    return select.ast(["try", "try-star"]).has(field("finalbody", not_(LOOP_DEF_OUT)).has(c)).emit(c)

def arm2():
    c = field("orelse", "continue")
    return select.ast(["try", "try-star"]).has(field("finalbody", LOOPS).has(c)).emit(c)

def arm3():
    c = contains("continue", outside = LOOP_DEF_OUT)
    return select.ast(["try", "try-star"]).has(field("finalbody", LOOPS).has(field("orelse", not_(LOOP_DEF_OUT)).has(c))).emit(c)

def arm4():
    c = field("orelse", "continue")
    return select.ast(["try", "try-star"]).has(field("finalbody").has(contains(LOOPS, outside = DEF_OUT).has(c))).emit(c)

def arm5():
    fb = field("finalbody", not_(LOOP_DEF_OUT))
    lp = ancestor(LOOPS, outside = LOOP_DEF_OUT)
    c = contains("continue", outside = DEF_OUT)
    return select.ast(["try", "try-star"]).has(fb.has(c.has(lp))).has(lp.start.is_(ge(fb.start))).emit(c)

def unless_loop_body_direct():
    c = field("body", "continue")
    return select.ast(LOOPS).has(c).emit(c)

def unless_loop_body_nested():
    c = contains("continue", outside = LOOP_DEF_OUT + ["try", "try-star"])
    return select.ast(LOOPS).has(field("body", not_(LOOP_DEF_OUT + ["try", "try-star"])).has(c)).emit(c)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5()],
    unless = [unless_loop_body_direct(), unless_loop_body_nested()],
    suppress = suppress(["PLE0116"]),
)
