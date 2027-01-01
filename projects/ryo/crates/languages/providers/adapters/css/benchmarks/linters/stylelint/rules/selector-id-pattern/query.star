load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    id = select.ast("hash-token")
    return id.has(ancestor("prelude").has(parent("qualified-rule"))).has(id.static_name.matches(not_(r"^([a-z][a-z0-9]*)(-[a-z0-9]+)*$")))

QUERY = query(
    arm0(),
    suppress = suppress(["selector-id-pattern"]),
)
