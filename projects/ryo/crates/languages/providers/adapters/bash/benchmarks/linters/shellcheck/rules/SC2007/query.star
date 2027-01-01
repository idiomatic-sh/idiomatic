load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    a = select.ast("arithmetic-expansion")
    return a.has(a.static_name.is_("$["))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2007"]),
)
