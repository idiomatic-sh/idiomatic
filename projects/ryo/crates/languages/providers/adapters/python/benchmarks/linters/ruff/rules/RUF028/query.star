load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*on|yapf:[ \x09\x0c]*enable)[ \x09\x0c]*$")
    stmt = field("body")
    base = c.has(parent(["module", "function-def", "async-function-def", "class-def", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "except-handler", "match-case"]).has(stmt)).has(c.start.is_(ge(stmt.start)))
    if branch == 0:
        return base.has(c.line.is_(stmt.end_line))
    else:
        return base.has(c.line.is_(stmt.line))

def arm1():
    c = select.ast("comment", matches = r"(?:^|#)[ \x09\x0c]*(?:fmt:[ \x09\x0c]*(?:off|on|skip)|yapf:[ \x09\x0c]*(?:disable|enable))[ \x09\x0c]*(?:$|#)")
    e = parent(["list", "dict", "set", "tuple", "subscript", "list-comp", "set-comp", "dict-comp", "generator-exp", "bin-op", "arguments", "match-sequence", "match-mapping", "match-class"])
    return c.has(e).has(c.start.is_(gt(e.start)), c.end.is_(lt(e.end)))

def arm2():
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*(?:off|on)|yapf:[ \x09\x0c]*(?:disable|enable))[ \x09\x0c]*$", line_head = True)
    dec = field("decorator-list", "decorator")
    dn = field("name", "identifier")
    return c.has(parent(["function-def", "async-function-def", "class-def"]).has(dec, dn)).has(c.start.is_(gt(dec.end)), c.end.is_(lt(dn.start)), c.column.is_(le(dec.column)))

def arm3():
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*(?:off|on)|yapf:[ \x09\x0c]*(?:disable|enable))[ \x09\x0c]*$", line_head = True)
    dec = field("decorator-list", "decorator")
    dn = field("name", "identifier")
    c0 = child("comment", line_head = True)
    return c.has(parent(["function-def", "async-function-def", "class-def"]).has(dec.first(), dn, c0)).has(c0.start.is_(gt(dec.end)), c0.end.is_(lt(c.start)), c.end.is_(lt(dn.start)), c0.column.is_(le(dec.column)))

def arm4():
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*off|yapf:[ \x09\x0c]*disable)[ \x09\x0c]*$", line_head = True)
    stmt = parent(["for", "async-for", "while"])
    b0 = field("body")
    o0 = field("orelse")
    return c.has(stmt.has(b0.first(), o0.last())).has(c.start.is_(gt(b0.end)), c.end.is_(lt(o0.start)), c.column.is_(le(stmt.column)))

def arm5():
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*off|yapf:[ \x09\x0c]*disable)[ \x09\x0c]*$", line_head = True)
    stmt = parent(["for", "async-for", "while"])
    b0 = field("body")
    o0 = field("orelse")
    c0 = child("comment", line_head = True)
    return c.has(stmt.has(b0.first(), o0.last(), c0)).has(c0.start.is_(gt(b0.end)), c0.end.is_(lt(c.start)), c.end.is_(lt(o0.start)), c0.column.is_(le(stmt.column)))

def arm6():
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*off|yapf:[ \x09\x0c]*disable)[ \x09\x0c]*$", line_head = True)
    stmt = parent("if")
    b0 = field("body")
    o0 = field("orelse", "elif-else-clause")
    return c.has(stmt.has(b0.first(), o0.no(after("elif-else-clause")).first())).has(c.start.is_(gt(b0.end)), c.end.is_(lt(o0.start)), c.column.is_(le(stmt.column)))

def arm7():
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*off|yapf:[ \x09\x0c]*disable)[ \x09\x0c]*$", line_head = True)
    stmt = parent(["try", "try-star"])
    b0 = field("body")
    h0 = field("handlers", "except-handler")
    return c.has(stmt.has(b0.first(), h0.first())).has(h0.field_index.is_(0), c.start.is_(gt(b0.end)), c.end.is_(lt(h0.start)), c.column.is_(le(stmt.column)))

def arm8():
    c = select.ast("comment", matches = r"^#[ \x09\x0c]*(?:fmt:[ \x09\x0c]*off|yapf:[ \x09\x0c]*disable)[ \x09\x0c]*$", line_head = True)
    stmt = parent(["try", "try-star"])
    b0 = field("body")
    f0 = field("finalbody")
    return c.has(stmt.has(b0.first(), f0.last())).has(c.start.is_(gt(b0.end)), c.end.is_(lt(f0.start)), c.column.is_(le(stmt.column)))

QUERY = query(
    [select.ast("comment", matches = r"(?:^|#)[ \x09\x0c]*fmt:[ \x09\x0c]*skip[ \x09\x0c]*(?:$|#)", line_head = True)] + [arm0(branch) for branch in range(2)] + [arm1(), select.ast("comment", matches = r"(?:^|#)[ \x09\x0c]*(?:fmt:[ \x09\x0c]*(?:off|on|skip)|yapf:[ \x09\x0c]*(?:disable|enable))[ \x09\x0c]*(?:$|#)").has(parent("call-arguments")), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8()],
    suppress = suppress(["RUF028"]),
)
