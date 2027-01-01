load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = select.ast("declaration")
    v_prev = after_same("static_name", "declaration")
    return d.has(v_prev).has(d.static_name.matches(r"^--"), d.static_name.is_(v_prev.static_name))

QUERY = query(
    arm0(),
    suppress = suppress(["declaration-block-no-duplicate-custom-properties"]),
)
