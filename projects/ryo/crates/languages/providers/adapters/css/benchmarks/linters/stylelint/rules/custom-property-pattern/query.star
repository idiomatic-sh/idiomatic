load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = select.ast("declaration")
    return d.has(d.static_name.matches(r"^--"), d.static_name.matches(not_(r"^--([a-z][a-z0-9]*)(-[a-z0-9]+)*$")))

def arm1():
    id = select.ast("ident-token")
    f = parent("function")
    return id.has(f, prior("function-token")).has(f.static_name.matches(r"(?i)^var$"), id.static_name.matches(r"^--"), id.static_name.matches(not_(r"^--([a-z][a-z0-9]*)(-[a-z0-9]+)*$")))

def arm2():
    id = select.ast("ident-token")
    a = parent("at-rule")
    return id.has(parent("prelude").has(a)).has(a.static_name.matches(r"(?i)^property$"), id.static_name.matches(r"^--"), id.static_name.matches(not_(r"^--([a-z][a-z0-9]*)(-[a-z0-9]+)*$")))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["custom-property-pattern"]),
)
