load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    id = select.ast("ident-token")
    r = parent("at-rule")
    return id.has(parent("prelude").has(r)).has(r.static_name.matches(r"(?i)^(?:-[a-z]+-)?keyframes$"), id.static_name.matches(not_(r"^([a-z][a-z0-9]*)(-[a-z0-9]+)*$")))

QUERY = query(
    arm0(),
    suppress = suppress(["keyframes-name-pattern"]),
)
