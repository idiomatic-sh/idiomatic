load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    s = field("argument", "string")
    return c.has(s.has(child(["simple-expansion", "expansion", "command-substitution"])).first()).has(c.static_name.is_("trap")).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2064"]),
)
