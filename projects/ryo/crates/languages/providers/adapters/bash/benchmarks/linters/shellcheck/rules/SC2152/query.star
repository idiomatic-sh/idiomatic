load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(field("argument", "number", numeric_value = gt(255))).has(c.static_name.is_("return"))

def arm1():
    c = select.ast("command")
    return c.has(field("argument", "number", numeric_value = lt(0))).has(c.static_name.is_("return"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2152"]),
)
