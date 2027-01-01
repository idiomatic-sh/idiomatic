load("python/ruff/noqa-directives.star", "suppress")

TYPE_CHECKS = ["builtins.isinstance", "builtins.issubclass", "builtins.callable"]
NON_TYPE_ERRORS = [
    "builtins.ArithmeticError", "builtins.AssertionError", "builtins.AttributeError",
    "builtins.BufferError", "builtins.EOFError", "builtins.Exception",
    "builtins.ImportError", "builtins.LookupError", "builtins.MemoryError",
    "builtins.NameError", "builtins.ReferenceError", "builtins.RuntimeError",
    "builtins.SyntaxError", "builtins.SystemError", "builtins.ValueError",
]
SCOPE_OUT = ["function-def", "async-function-def", "class-def"]

def bad_exc(is_call):
    if is_call:
        return field("exc", "call").has(field("func", ["name", "attribute"], qualified_name = NON_TYPE_ERRORS, binding_state = "builtin"))
    return field("exc", ["name", "attribute"], qualified_name = NON_TYPE_ERRORS, binding_state = "builtin")

def tc_test(is_nested):
    if is_nested:
        return field("test", ["unary-op", "bool-op"]).has(contains("call").has(field("func", ["name", "attribute"], qualified_name = TYPE_CHECKS)))
    return field("test", "call").has(field("func", ["name", "attribute"], qualified_name = TYPE_CHECKS))

def if_body_arm(nested_tc, call_exc):
    r = field("body", "raise").has(bad_exc(call_exc)).no(after("return"))
    return select.ast("if").has(tc_test(nested_tc), r).emit(r)

def else_body_arm(nested_tc, call_exc):
    r = field("body", "raise").has(bad_exc(call_exc)).no(after("return"))
    return select.ast("if").has(
        tc_test(nested_tc),
        field("orelse", "elif-else-clause", starts_with = "else").no(after("elif-else-clause")).has(r),
    ).emit(r)

def elif_body_arm(nested_tc, call_exc):
    r = field("body", "raise").has(bad_exc(call_exc)).no(after("return"))
    tc = child(["unary-op", "bool-op"]).has(contains("call").has(field("func", ["name", "attribute"], qualified_name = TYPE_CHECKS))) if nested_tc else child("call").has(field("func", ["name", "attribute"], qualified_name = TYPE_CHECKS))
    return select.ast("elif-else-clause", starts_with = "elif").has(tc, r).emit(r)

def else_after_elif_arm(call_exc):
    prev_el = field("orelse", "elif-else-clause").has(child("call").has(field("func", ["name", "attribute"], qualified_name = TYPE_CHECKS))).first()
    r = field("body", "raise").has(bad_exc(call_exc)).no(after("return"))
    el = field("orelse", "elif-else-clause", starts_with = "else").has(r)
    return select.ast("if").has(
        tc_test(False),
        prev_el,
        el,
    ).has(prev_el.start.is_(lt(el.start))).emit(r)

def arm14():
    r = contains("raise", outside = SCOPE_OUT)
    return select.ast("if").has(field("test", not_(["call", "unary-op", "bool-op"])), r).emit(r)

def arm15():
    v_prev = field("body", not_(SCOPE_OUT))
    r = field("body", "raise")
    return select.ast("if").has(v_prev.has(contains("return", outside = SCOPE_OUT + ["lambda"])).first(), r).has(v_prev.start.is_(lt(r.start))).emit(r)

QUERY = query(
    [if_body_arm(nt, ce) for nt in [False, True] for ce in [False, True]]
    + [else_body_arm(nt, ce) for nt in [False, True] for ce in [False, True]]
    + [elif_body_arm(nt, ce) for nt in [False, True] for ce in [False, True]]
    + [else_after_elif_arm(ce) for ce in [False, True]],
    unless = [arm14(), arm15()],
    suppress = suppress(["TRY004"]),
)
