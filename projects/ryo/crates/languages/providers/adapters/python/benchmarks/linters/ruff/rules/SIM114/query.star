load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    v1 = field("value")
    el = field("orelse", "elif-else-clause")
    r2 = field("body", "return")
    v2 = field("value")
    return root.has(kw.first(), field("body", "return").has(v1).first(), el.has(r2.has(v2).no(before()).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), r2.field_index.is_(0), v1.expression_key.is_(v2.expression_key)).emit(kw).span(kw, r2)

def arm1():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    v1 = field("value")
    el = field("orelse", "elif-else-clause")
    s2 = field("body", "expr")
    v2 = field("value")
    return root.has(kw.first(), field("body", "expr").has(v1).first(), el.has(s2.has(v2).no(before()).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), v1.expression_key.is_(v2.expression_key)).emit(kw).span(kw, s2)

def arm2():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    el = field("orelse", "elif-else-clause")
    s2 = field("body", "pass")
    return root.has(kw.first(), field("body", "pass").first(), el.has(s2.no(before()).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0)).emit(kw).span(kw, s2)

def arm3():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    t1 = field("targets")
    v1 = field("value")
    el = field("orelse", "elif-else-clause")
    s2 = field("body", "assign")
    t2 = field("targets")
    v2 = field("value")
    return root.has(kw.first(), field("body", "assign").has(t1.first(), v1).count(field("targets"), 1).first(), el.has(s2.has(t2.first(), v2).no(before()).count(field("targets"), 1).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), t1.expression_key.is_(t2.expression_key), v1.expression_key.is_(v2.expression_key)).emit(kw).span(kw, s2)

def arm4():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    s1 = field("body", "aug-assign")
    t1 = field("target")
    v1 = field("value")
    el = field("orelse", "elif-else-clause")
    s2 = field("body", "aug-assign")
    t2 = field("target")
    v2 = field("value")
    return root.has(kw.first(), s1.has(t1, v1).first(), el.has(s2.has(t2, v2).no(before()).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), s1.op.is_(s2.op), t1.expression_key.is_(t2.expression_key), v1.expression_key.is_(v2.expression_key)).emit(kw).span(kw, s2)

def arm5():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    t1 = field("target")
    a1 = field("annotation")
    el = field("orelse", "elif-else-clause")
    s2 = field("body", "ann-assign")
    t2 = field("target")
    a2 = field("annotation")
    return root.has(kw.first(), field("body", "ann-assign").has(t1, a1).no(field("value")).first(), el.has(s2.has(t2, a2).no(field("value"), before()).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), t1.expression_key.is_(t2.expression_key), a1.expression_key.is_(a2.expression_key)).emit(kw).span(kw, s2)

def arm6():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    t1 = field("target")
    a1 = field("annotation")
    v1 = field("value")
    el = field("orelse", "elif-else-clause")
    s2 = field("body", "ann-assign")
    t2 = field("target")
    a2 = field("annotation")
    v2 = field("value")
    return root.has(kw.first(), field("body", "ann-assign").has(t1, a1, v1).first(), el.has(s2.has(t2, a2, v2).no(before()).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), t1.expression_key.is_(t2.expression_key), a1.expression_key.is_(a2.expression_key), v1.expression_key.is_(v2.expression_key)).emit(kw).span(kw, s2)

def arm7():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    s1 = field("body", ["break", "continue", "raise", "delete", "assert", "global", "nonlocal", "match", "for", "async-for", "while", "if", "with", "async-with", "try", "function-def", "async-function-def", "class-def", "import", "import-from"])
    el = field("orelse", "elif-else-clause")
    s2 = field("body", ["break", "continue", "raise", "delete", "assert", "global", "nonlocal", "match", "for", "async-for", "while", "if", "with", "async-with", "try", "function-def", "async-function-def", "class-def", "import", "import-from"])
    return root.has(kw.first(), s1.first(), el.has(s2.no(before()).first()).no(after("elif-else-clause")).first()).count(field("body"), 1).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), s1.text.is_(s2.text)).emit(kw).span(kw, s2)

def arm8():
    el1 = field("orelse", "elif-else-clause")
    s1 = field("body", "expr")
    v1 = field("value")
    el2 = field("orelse", "elif-else-clause", start = gt(el1.start))
    s2 = field("body", "expr")
    v2 = field("value")
    return select.ast("if").has(
        el1.has(s1.has(v1).no(before()).first()),
        el2.has(s2.has(v2).first()).count(field("body"), 1).first(),
    ).has(el2.field_index.is_(el1.field_index + 1), el1.text.starts_with("elif"), el2.text.starts_with("elif"), s1.field_index.is_(0), s2.field_index.is_(0), v1.expression_key.is_(v2.expression_key)).emit(el1).span(el1, s2)

def arm9():
    el1 = field("orelse", "elif-else-clause")
    s1 = field("body", "return")
    v1 = field("value")
    el2 = field("orelse", "elif-else-clause", start = gt(el1.start))
    s2 = field("body", "return")
    v2 = field("value")
    return select.ast("if").has(
        el1.has(s1.has(v1).no(before()).first()),
        el2.has(s2.has(v2).first()).count(field("body"), 1).first(),
    ).has(el2.field_index.is_(el1.field_index + 1), el1.text.starts_with("elif"), el2.text.starts_with("elif"), s1.field_index.is_(0), s2.field_index.is_(0), v1.expression_key.is_(v2.expression_key)).emit(el1).span(el1, s2)

def arm10():
    el1 = field("orelse", "elif-else-clause")
    s1 = field("body", "assign")
    t1 = field("targets")
    v1 = field("value")
    el2 = field("orelse", "elif-else-clause", start = gt(el1.start))
    s2 = field("body", "assign")
    t2 = field("targets")
    v2 = field("value")
    return select.ast("if").has(
        el1.has(s1.has(t1.first(), v1).no(before()).count(field("targets"), 1).first()),
        el2.has(s2.has(t2.first(), v2).count(field("targets"), 1).first()).count(field("body"), 1).first(),
    ).has(el2.field_index.is_(el1.field_index + 1), el1.text.starts_with("elif"), el2.text.starts_with("elif"), s1.field_index.is_(0), s2.field_index.is_(0), t1.expression_key.is_(t2.expression_key), v1.expression_key.is_(v2.expression_key)).emit(el1).span(el1, s2)

def arm11():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    c1 = child("comment", line_head = True)
    el = field("orelse", "elif-else-clause")
    s2 = field("body")
    return root.has(kw.first(), c1, el.has(s2.no(before()).first()).no(after("elif-else-clause"), child("comment", line_head = True)).first()).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), c1.start.is_(gt(root.start)), c1.end.is_(lt(el.start))).emit(kw).span(kw, s2)

def arm12():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    el = field("orelse", "elif-else-clause")
    s2 = field("body")
    return root.has(kw.first(), el.has(child("comment", line_head = True), s2.no(before()).first()).no(after("elif-else-clause")).first()).no(child("comment", line_head = True)).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0)).emit(kw).span(kw, s2)

def arm13():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    c1 = child("comment", line_head = True)
    el = field("orelse", "elif-else-clause")
    s2 = field("body")
    return root.has(kw.first(), c1, el.has(s2.no(before()).first()).no(after("elif-else-clause"), child("comment", line_head = True, text = c1.text)).first()).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), c1.start.is_(gt(root.start)), c1.end.is_(lt(el.start))).emit(kw).span(kw, s2)

def arm14():
    root = select.ast("if")
    kw = child("name-token", text = "if")
    c1a = child("comment", line_head = True)
    c1b = child("comment", line_head = True)
    el = field("orelse", "elif-else-clause")
    c2b = child("comment", line_head = True)
    s2 = field("body")
    return root.has(kw.first(), c1a.first(), c1b, el.has(c2b.first(), child("comment", line_head = True, start = gt(c2b.start), text = c1a.text), s2.no(before()).first()).no(after("elif-else-clause")).first()).has(kw.start.is_(root.start), el.text.starts_with("elif"), s2.field_index.is_(0), c1a.start.is_(gt(root.start)), c1a.end.is_(lt(el.start)), c1b.start.is_(gt(c1a.start)), c1b.end.is_(lt(el.start)), c1b.text.is_(c2b.text), c1a.text.is_(not_(c1b.text))).emit(kw).span(kw, s2)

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
    ],
    unless = [
        arm11(),
        arm12(),
        arm13(),
        arm14(),
    ],
    suppress = suppress(["SIM114"]),
)
