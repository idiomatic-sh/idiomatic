load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = select.ast("at-rule")
    return r.has(after("qualified-rule").first(), r.static_name.matches(r"(?i)^import$"))

def arm1():
    r = select.ast("at-rule")
    v_prev = after("at-rule").first()
    return r.has(
        v_prev.has(v_prev.static_name.matches(not_(r"(?i)^(?:charset|import|layer)$"))),
        r.static_name.matches(r"(?i)^import$"),
    )

def arm2():
    first_layer = child("at-rule").has(field("block", "block"))
    r = child("at-rule")
    return select.ast("stylesheet").has(
        first_layer.has(first_layer.static_name.matches(r"(?i)^layer$")).first(),
        r.has(r.static_name.matches(r"(?i)^import$")),
    ).has(r.start.is_(gt(first_layer.start))).emit(r)

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["no-invalid-position-at-import-rule"]),
)
