load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = select.ast("qualified-rule")
    v_prev = prior(["qualified-rule", "at-rule", "declaration"])
    return r.has(v_prev).no(leading("comment")).has(r.end_line.is_(gt(r.line)), (r.line - v_prev.end_line).is_(lt(2)))

def arm1():
    r = select.ast("qualified-rule")
    v_prev = prior("declaration")
    return r.has(prior("semicolon-token").has(v_prev)).no(leading("comment")).has(r.end_line.is_(gt(r.line)), (r.line - v_prev.end_line).is_(lt(2)))

def arm2():
    r = select.ast("qualified-rule")
    b = parent("block")
    return r.has(b, prior("{-token")).no(leading("comment")).has(r.end_line.is_(gt(r.line)), (r.line - b.line).is_(ge(2)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["rule-empty-line-before"]),
)
