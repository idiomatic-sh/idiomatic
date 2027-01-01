load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(c.static_name.is_("fgrep"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2197"]),
)
