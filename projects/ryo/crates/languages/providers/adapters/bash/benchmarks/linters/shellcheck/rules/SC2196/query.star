load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(c.static_name.is_("egrep"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2196"]),
)
