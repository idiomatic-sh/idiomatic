load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = select.ast("declaration")
    b = parent("block")
    return d.has(b, prior("{-token")).no(leading("comment")).has(d.static_name.starts_with(not_("--")), b.end_line.is_(gt(b.line)), (d.line - b.line).is_(ge(2)))

def arm1():
    d = select.ast("declaration")
    b = parent("block")
    v_prev = prior("declaration")
    return d.has(b, prior("semicolon-token").has(v_prev)).no(leading("comment")).has(d.static_name.starts_with(not_("--")), v_prev.static_name.starts_with(not_("--")), b.end_line.is_(gt(b.line)), (d.line - v_prev.end_line).is_(ge(2)))

def arm2():
    d = select.ast("declaration")
    b = parent("block")
    v_prev = prior("declaration")
    return d.has(b, prior("semicolon-token").has(v_prev)).no(leading("comment")).has(d.static_name.starts_with(not_("--")), v_prev.static_name.starts_with("--"), b.end_line.is_(gt(b.line)), (d.line - v_prev.end_line).is_(lt(2)))

def arm3():
    d = select.ast("declaration")
    b = parent("block")
    v_prev = prior(["qualified-rule", "at-rule"])
    return d.has(b, v_prev).no(leading("comment")).has(d.static_name.starts_with(not_("--")), b.end_line.is_(gt(b.line)), (d.line - v_prev.end_line).is_(lt(2)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["declaration-empty-line-before"]),
)
