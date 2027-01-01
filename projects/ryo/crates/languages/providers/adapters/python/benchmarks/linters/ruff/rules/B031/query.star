load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    it = field("iter", "call")
    g = field("elts", "name")
    s = child(not_(["module", "call", "tuple"]))
    r2 = contains("name", outside = ["function-def", "async-function-def", "lambda"])
    return select.ast("for").has(it.has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), s.has(r2, contains("name", outside = ["function-def", "async-function-def", "lambda"], binding_id = g.binding_id, binding_access = "read", start = lt(r2.start)).no(parent("assign").has(field("value", "name")), parent("call-arguments").has(parent("call").has(field("func", "name", qualified_name = ["builtins.print", "builtins.repr", "builtins.id", "builtins.type", "builtins.bool", "builtins.isinstance", "builtins.iter", "builtins.next"], binding_state = "builtin")))))).has(g.field_index.is_(1), s.start.is_(gt(it.end)), r2.binding_id.is_(g.binding_id), r2.binding_access.is_("read")).emit(r2)

def arm1():
    it = field("iter", "call")
    g = field("elts", "name")
    s = child(["function-def", "async-function-def"])
    r2 = contains("name", outside = ["function-def", "async-function-def"])
    return select.ast("for").has(it.has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), s.has(r2, contains("name", outside = ["function-def", "async-function-def", "lambda"], binding_id = g.binding_id, binding_access = "read", start = lt(r2.start)).no(parent("assign").has(field("value", "name")), parent("call-arguments").has(parent("call").has(field("func", "name", qualified_name = ["builtins.print", "builtins.repr", "builtins.id", "builtins.type", "builtins.bool", "builtins.isinstance", "builtins.iter", "builtins.next"], binding_state = "builtin")))))).has(g.field_index.is_(1), s.start.is_(gt(it.end)), r2.binding_id.is_(g.binding_id), r2.binding_access.is_("read")).emit(r2)

def arm2():
    it = field("iter", "call")
    g = field("elts", "name")
    s2 = child(not_(["module", "call", "tuple"]))
    r2 = contains("name", outside = ["function-def", "async-function-def", "lambda", "generator-exp"])
    return select.ast("for").has(it.has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), s2.has(r2), field("body", start = lt(s2.start)).has(contains("name", outside = ["function-def", "async-function-def", "lambda", "generator-exp"], binding_id = g.binding_id, binding_access = "read").no(parent("assign").has(field("value", "name")), ancestor("if").has(field("body", ["continue", "break", "return"])), ancestor("elif-else-clause").has(field("body", ["continue", "break", "return"])), parent("call-arguments").has(parent("call").has(field("func", "name", qualified_name = ["builtins.print", "builtins.repr", "builtins.id", "builtins.type", "builtins.bool", "builtins.isinstance", "builtins.iter", "builtins.next"], binding_state = "builtin")))))).has(g.field_index.is_(1), s2.start.is_(gt(it.end)), r2.binding_id.is_(g.binding_id), r2.binding_access.is_("read")).emit(r2)

def arm3():
    it = field("iter", "call")
    g = field("elts", "name")
    s2 = child(["function-def", "async-function-def"])
    r2 = contains("name", outside = ["function-def", "async-function-def"])
    return select.ast("for").has(it.has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), s2.has(r2), field("body", start = lt(s2.start)).has(contains("name", outside = ["function-def", "async-function-def", "lambda", "generator-exp"], binding_id = g.binding_id, binding_access = "read").no(parent("assign").has(field("value", "name")), ancestor("if").has(field("body", ["continue", "break", "return"])), ancestor("elif-else-clause").has(field("body", ["continue", "break", "return"])), parent("call-arguments").has(parent("call").has(field("func", "name", qualified_name = ["builtins.print", "builtins.repr", "builtins.id", "builtins.type", "builtins.bool", "builtins.isinstance", "builtins.iter", "builtins.next"], binding_state = "builtin")))))).has(g.field_index.is_(1), s2.start.is_(gt(it.end)), r2.binding_id.is_(g.binding_id), r2.binding_access.is_("read")).emit(r2)

def arm4():
    it = field("iter", "call")
    g = field("elts", "name")
    s2 = child(not_(["module", "call", "tuple"]))
    r2 = contains("name", outside = ["function-def", "async-function-def", "lambda", "generator-exp"])
    return select.ast("for").has(it.has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), s2.has(r2), field("body", "if", start = lt(s2.start)).has(field("orelse", "elif-else-clause").has(field("body").has(contains("name", outside = ["function-def", "async-function-def", "lambda", "generator-exp"], binding_id = g.binding_id, binding_access = "read").no(parent("assign").has(field("value", "name")), parent("call-arguments").has(parent("call").has(field("func", "name", qualified_name = ["builtins.print", "builtins.repr", "builtins.id", "builtins.type", "builtins.bool", "builtins.isinstance", "builtins.iter", "builtins.next"], binding_state = "builtin")))))).no(field("body", ["continue", "break", "return"])))).has(g.field_index.is_(1), s2.start.is_(gt(it.end)), r2.binding_id.is_(g.binding_id), r2.binding_access.is_("read")).emit(r2)

def arm5():
    g = field("elts", "name")
    r = contains("name", outside = ["function-def", "async-function-def", "lambda", "comprehension"])
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body").has(contains(["list-comp", "set-comp", "dict-comp", "generator-exp"], outside = ["function-def", "async-function-def", "lambda"]).has(field("generators", "comprehension").no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts"))), r))).has(g.field_index.is_(1), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm6():
    g = field("elts", "name")
    g1 = field("generators", "comprehension")
    g2 = field("generators", "comprehension")
    r = field("iter", "name")
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body").has(contains(["list-comp", "set-comp", "dict-comp", "generator-exp"], outside = ["function-def", "async-function-def", "lambda"]).has(g1.no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts"))).first(), g2.has(r)))).has(g.field_index.is_(1), g1.start.is_(lt(g2.start)), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm7():
    g = field("elts", "name")
    g1 = field("generators", "comprehension")
    g2 = field("generators", "comprehension")
    r = contains("name", outside = ["function-def", "async-function-def", "lambda"])
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body").has(contains(["list-comp", "set-comp", "dict-comp", "generator-exp"], outside = ["function-def", "async-function-def", "lambda"]).has(g1.no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts"))).first(), g2.has(field("iter").has(r))))).has(g.field_index.is_(1), g1.start.is_(lt(g2.start)), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm8():
    g = field("elts", "name")
    g1 = field("generators", "comprehension")
    g2 = field("generators", "comprehension")
    r = contains("name", outside = ["function-def", "async-function-def", "lambda"])
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body").has(contains(["list-comp", "set-comp", "dict-comp", "generator-exp"], outside = ["function-def", "async-function-def", "lambda"]).has(g1.no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts"))).first(), g2.has(field("ifs").has(r))))).has(g.field_index.is_(1), g1.start.is_(le(g2.start)), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm9():
    g = field("elts", "name")
    r = field("body", "name")
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body").has(contains(["for", "while"], outside = ["function-def", "async-function-def", "lambda"]).has(r).no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts"))))).has(g.field_index.is_(1), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm10():
    g = field("elts", "name")
    r = contains("name", outside = ["function-def", "async-function-def", "lambda"])
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body").has(contains(["for", "while"], outside = ["function-def", "async-function-def", "lambda"]).has(field("body", not_(["function-def", "async-function-def", "lambda"])).has(r)).no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts"))))).has(g.field_index.is_(1), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm11():
    g = field("elts", "name")
    r = field("body", "name")
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body", ["for", "while"]).has(r).no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts")))).has(g.field_index.is_(1), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm12():
    g = field("elts", "name")
    r = contains("name", outside = ["function-def", "async-function-def", "lambda"])
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("target", "tuple").has(g.last()).count(field("elts"), 2), field("body", ["for", "while"]).has(field("body", not_(["function-def", "async-function-def", "lambda"])).has(r)).no(field("iter", ["list", "tuple"]).count(field("elts"), 1), field("iter", ["list", "tuple"]).no(field("elts")))).has(g.field_index.is_(1), r.binding_id.is_(g.binding_id), r.binding_access.is_("read")).emit(r)

def arm13():
    r2 = contains("name")
    return select.ast("if-exp").has(field("orelse").has(r2), field("body").has(contains("name", binding_id = r2.binding_id))).emit(r2)

def arm14():
    st_if = field("body", "if")
    r2 = contains("name")
    return select.ast(["for", "async-for", "if", "match-case", "while", "with", "async-with", "try", "except-handler", "function-def", "async-function-def"]).has(st_if.has(field("orelse", "elif-else-clause").has(field("body").has(r2).first()).no(contains("name", binding_id = r2.binding_id, start = lt(r2.start))), field("body").has(contains("name", binding_access = "read", binding_id = r2.binding_id)))).no(field("body", start = lt(st_if.start)).has(contains("name", binding_id = r2.binding_id))).emit(r2)

def arm15():
    st_m = field("body", "match")
    mc2 = field("cases", "match-case")
    r2 = contains("name")
    return select.ast(["for", "async-for", "if", "match-case", "while", "with", "async-with", "try", "except-handler", "function-def", "async-function-def"]).has(st_m.has(mc2.has(field("body").has(r2).first()).no(contains("name", binding_id = r2.binding_id, start = lt(r2.start))), field("cases", "match-case", start = lt(mc2.start)).has(contains("name", binding_access = "read", binding_id = r2.binding_id)))).no(field("body", start = lt(st_m.start)).has(contains("name", binding_id = r2.binding_id))).emit(r2)

def arm16():
    st_m = field("body", "match")
    mc2 = field("cases", "match-case")
    r2 = contains("name")
    return select.ast("if").has(field("orelse", "elif-else-clause").has(st_m.has(mc2.has(field("body").has(r2).first()).no(contains("name", binding_id = r2.binding_id, start = lt(r2.start))), field("cases", "match-case", start = lt(mc2.start)).has(contains("name", binding_access = "read", binding_id = r2.binding_id)))).no(field("body", start = lt(st_m.start)).has(contains("name", binding_id = r2.binding_id)))).emit(r2)

def arm17():
    gw = field("targets", "name")
    r2 = contains("name")
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("body", "assign").has(gw), field("body").has(r2)).has(gw.binding_id.is_(r2.binding_id), gw.start.is_(lt(r2.start))).emit(r2)

def arm18():
    gw = field("target", "name")
    r2 = contains("name")
    return select.ast("for").has(field("iter", "call").has(field("func", ["name", "attribute"], qualified_name = "itertools.groupby")), field("body", "expr").has(field("value", "named-expr").has(gw)), field("body").has(r2)).has(gw.binding_id.is_(r2.binding_id), gw.start.is_(lt(r2.start))).emit(r2)

def arm19():
    gw = field("targets", "name")
    r2 = contains("name")
    return select.ast("if").has(field("body", "assign").has(gw), field("body").has(r2)).has(gw.binding_id.is_(r2.binding_id), gw.start.is_(lt(r2.start))).emit(r2)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
    ],
    unless = [
        select.ast("name").has(parent("call-arguments").has(parent("call").has(field("func", "name", qualified_name = ["builtins.print", "builtins.repr", "builtins.id", "builtins.type", "builtins.bool", "builtins.isinstance", "builtins.iter", "builtins.next"], binding_state = "builtin")))),
        select.ast("name").has(parent("keyword").has(parent("call-arguments").has(parent("call").has(field("func", "name", qualified_name = ["builtins.print", "builtins.repr", "builtins.id", "builtins.type", "builtins.bool", "builtins.isinstance", "builtins.iter", "builtins.next"], binding_state = "builtin"))))),
        select.ast("name").has(parent("assign").has(field("value", "name"))),
        arm13(),
        arm14(),
        arm15(),
        arm16(),
        arm17(),
        arm18(),
        arm19(),
    ],
    suppress = suppress(["B031"]),
)
