load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = select.ast("declaration")
    v_prev = after_same("static_name", "declaration")
    return d.has(v_prev).has(d.static_name.starts_with(not_("--")), d.static_name.is_(v_prev.static_name), d.expression_key.is_(v_prev.expression_key))

def arm1():
    d = select.ast("declaration")
    v_prev = after_same("static_name", "declaration")
    p = prior("declaration")
    return d.has(v_prev, prior("semicolon-token").has(p)).has(d.static_name.starts_with(not_("--")), d.static_name.is_(v_prev.static_name), p.static_name.is_(not_(d.static_name)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["declaration-block-no-duplicate-properties"]),
)
