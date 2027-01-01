load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = select.ast("at-rule")
    p = field("prelude", "prelude")
    v_prev = after("at-rule")
    pp = field("prelude", "prelude")
    return r.has(p, v_prev.has(pp)).has(r.static_name.matches(r"(?i)^import$"), v_prev.static_name.matches(r"(?i)^import$"), p.expression_key.is_(pp.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["no-duplicate-at-import-rules"]),
)
