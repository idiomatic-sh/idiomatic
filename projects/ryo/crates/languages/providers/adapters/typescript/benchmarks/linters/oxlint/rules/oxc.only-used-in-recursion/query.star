load("typescript/oxlint/eslint-directives.star", "suppress")

FN_VAL = ["arrow-function-expression", "function-expression"]

def arm0():
    c0 = select.ast("call-expression")
    g0 = field("callee", "identifier", binding_reads = gt(0), binding_writes = 0)
    fn = declaration("function-declaration", start = le(c0.start), end = ge(c0.end))
    f = field("id", "identifier", binding_reads = gt(0), binding_writes = 0)
    x = field("params", "identifier", binding_declaration = "primary", binding_kind = "parameter", binding_reads = gt(0))
    idtok = child("identifier-token")
    g = field("callee", "identifier", text = f.text, binding_id = f.binding_id)
    a = field("arguments", "identifier", binding_id = x.binding_id)
    return c0.has(
        g0.has(
            fn.has(
                f,
                x.has(
                    idtok.first(),
                    parent("function-declaration").has(
                        field("body", "block-statement").has(
                            contains("call-expression").has(g, a),
                        ),
                    ),
                ),
            ),
        ),
    ).has(
        x.field_index.is_(a.field_index),
        distinct_count(series_start(a)).is_(x.binding_reads),
    ).emit(idtok)

def arm1():
    c0 = select.ast("call-expression")
    g0 = field("callee", "identifier", binding_reads = gt(0), binding_writes = 0)
    vd = declaration("variable-declarator", start = le(c0.start), end = ge(c0.end))
    f = field("id", "identifier", binding_reads = gt(0), binding_writes = 0)
    x = field("params", "identifier", binding_declaration = "primary", binding_kind = "parameter", binding_access = "declaration", binding_reads = gt(0))
    idtok = child("identifier-token")
    g = field("callee", "identifier", text = f.text, binding_id = f.binding_id)
    a = field("arguments", "identifier", binding_id = x.binding_id)
    return c0.has(
        g0.has(
            vd.has(
                f,
                field("init", FN_VAL).has(
                    x.has(
                        idtok.first(),
                        parent(FN_VAL).has(
                            contains("call-expression").has(g, a),
                        ),
                    ),
                ),
            ),
        ),
    ).has(
        x.field_index.is_(a.field_index),
        distinct_count(series_start(a)).is_(x.binding_reads),
    ).emit(idtok)

def arm2():
    c0 = select.ast("call-expression")
    g0 = field("callee", "identifier", binding_reads = gt(0), binding_writes = 0)
    fn = declaration("function-declaration", start = le(c0.start), end = ge(c0.end))
    f = field("id", "identifier", binding_reads = gt(0), binding_writes = 0)
    d = field("params", "assignment-pattern")
    n = field("left", "identifier", binding_reads = gt(0))
    idtok = child("identifier-token")
    g = field("callee", "identifier", text = f.text, binding_id = f.binding_id)
    a = field("arguments", "identifier", binding_id = n.binding_id)
    return c0.has(
        g0.has(
            fn.has(
                f,
                d.has(
                    n.has(idtok.first()),
                    parent("function-declaration").has(
                        field("body", "block-statement").has(
                            contains("call-expression").has(g, a),
                        ),
                    ),
                ),
            ),
        ),
    ).has(
        d.field_index.is_(a.field_index),
        distinct_count(series_start(a)).is_(n.binding_reads),
    ).emit(idtok)

def arm3():
    c0 = select.ast("call-expression")
    g0 = field("callee", "identifier", binding_reads = gt(0), binding_writes = 0)
    vd = declaration("variable-declarator", start = le(c0.start), end = ge(c0.end))
    f = field("id", "identifier", binding_reads = gt(0), binding_writes = 0)
    d = field("params", "assignment-pattern")
    n = field("left", "identifier", binding_reads = gt(0))
    idtok = child("identifier-token")
    g = field("callee", "identifier", text = f.text, binding_id = f.binding_id)
    a = field("arguments", "identifier", binding_id = n.binding_id)
    return c0.has(
        g0.has(
            vd.has(
                f,
                field("init", FN_VAL).has(
                    d.has(
                        n.has(idtok.first()),
                        parent(FN_VAL).has(
                            contains("call-expression").has(g, a),
                        ),
                    ),
                ),
            ),
        ),
    ).has(
        d.field_index.is_(a.field_index),
        distinct_count(series_start(a)).is_(n.binding_reads),
    ).emit(idtok)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["only-used-in-recursion"]),
)
