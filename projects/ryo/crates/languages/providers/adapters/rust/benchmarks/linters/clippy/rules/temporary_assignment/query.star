def arm0():
    f = child("name-ref")
    key = field("name-ref", "name-ref")
    return select.ast("bin-expr", tag = "eq").has(field("lhs", "field-expr", through = ("paren-expr", "expr")).has(field("expr", "record-expr", through = ("paren-expr", "expr")).has(child("record-expr-field-list").has(child("record-expr-field").has(f))), key)).has(f.text.is_(key.text))

def arm1():
    f = child("name-ref")
    key = field("name-ref", "name-ref")
    return select.ast("bin-expr", tag = "eq").has(field("lhs", ["field-expr", "index-expr"], through = ("paren-expr", "expr")).has(child("field-expr", through = ("paren-expr", "expr")).has(field("expr", "record-expr", through = ("paren-expr", "expr")).has(child("record-expr-field-list").has(child("record-expr-field").has(f))), key))).has(f.text.is_(key.text))

def arm2():
    f = child("path-expr")
    key = field("name-ref", "name-ref")
    return select.ast("bin-expr", tag = "eq").has(field("lhs", "field-expr", through = ("paren-expr", "expr")).has(field("expr", "record-expr", through = ("paren-expr", "expr")).has(child("record-expr-field-list").has(child("record-expr-field").has(f).no(child("colon")))), key)).has(f.text.is_(key.text))

def arm3():
    f = child("path-expr")
    key = field("name-ref", "name-ref")
    return select.ast("bin-expr", tag = "eq").has(field("lhs", ["field-expr", "index-expr"], through = ("paren-expr", "expr")).has(child("field-expr", through = ("paren-expr", "expr")).has(field("expr", "record-expr", through = ("paren-expr", "expr")).has(child("record-expr-field-list").has(child("record-expr-field").has(f).no(child("colon")))), key))).has(f.text.is_(key.text))

QUERY = query(
    [
        select.ast("bin-expr", tag = "eq").has(field("lhs", "field-expr", through = ("paren-expr", "expr")).has(field("expr", "tuple-expr", through = ("paren-expr", "expr")))),
        arm0(),
        select.ast("bin-expr", tag = "eq").has(field("lhs", ["field-expr", "index-expr"], through = ("paren-expr", "expr")).has(child("field-expr", through = ("paren-expr", "expr")).has(field("expr", "tuple-expr", through = ("paren-expr", "expr"))))),
        arm1(),
        select.ast("bin-expr", tag = "eq").has(field("lhs", "field-expr", through = ("paren-expr", "expr")).has(field("expr", "record-expr", through = ("paren-expr", "expr")).has(child("record-expr-field-list").has(child("dot2"))))),
        arm2(),
        arm3(),
    ],
    suppress = suppress_scoped("clippy::temporary_assignment,clippy::complexity,clippy::all"),
)
