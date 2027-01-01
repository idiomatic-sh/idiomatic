load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = select.ast("at-rule")
    v_prev = prior(["qualified-rule", "at-rule", "declaration"])
    return r.has(field("block", "block"), v_prev).no(leading("comment")).has((r.line - v_prev.end_line).is_(lt(2)))

def arm1():
    r = select.ast("at-rule")
    v_prev = prior("declaration")
    return r.has(field("block", "block"), prior("semicolon-token").has(v_prev)).no(leading("comment")).has((r.line - v_prev.end_line).is_(lt(2)))

def arm2():
    r = select.ast("at-rule")
    v_prev = prior(["qualified-rule", "declaration"])
    return r.has(v_prev).no(field("block", "block"), leading("comment")).has((r.line - v_prev.end_line).is_(lt(2)))

def arm3():
    r = select.ast("at-rule")
    v_prev = prior("at-rule")
    return r.has(v_prev.has(field("block", "block"))).no(field("block", "block"), leading("comment")).has((r.line - v_prev.end_line).is_(lt(2)))

def arm4():
    r = select.ast("at-rule")
    v_prev = prior("at-rule")
    return r.has(v_prev.no(field("block", "block"))).no(field("block", "block"), leading("comment")).has(r.static_name.is_(not_(v_prev.static_name)), (r.line - v_prev.end_line).is_(lt(2)))

def arm5():
    r = select.ast("at-rule")
    v_prev = prior("at-rule")
    return r.has(v_prev.no(field("block", "block"))).no(field("block", "block"), leading("comment")).has(r.static_name.is_(v_prev.static_name), (r.line - v_prev.end_line).is_(ge(2)))

def arm6():
    r = select.ast("at-rule")
    b = parent("block")
    return r.has(b, prior("{-token")).no(leading("comment")).has((r.line - b.line).is_(ge(2)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
    ],
    suppress = suppress(["at-rule-empty-line-before"]),
)
