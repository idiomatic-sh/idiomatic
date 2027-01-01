load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.no(ancestor(["list", "if-statement", "while-statement", "negated-command", "pipeline"])).has(c.static_name.is_(["cd", "pushd", "popd"]))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2164"]),
)
