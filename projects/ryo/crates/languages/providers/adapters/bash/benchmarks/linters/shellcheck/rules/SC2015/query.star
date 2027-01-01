load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    outer = select.ast("list")
    mid = child("command", static_name = not_("echo"))
    return outer.has(child("list", static_name = "&&").has(mid.has(mid.static_name.is_(not_("printf")), mid.static_name.is_(not_("true")), mid.static_name.is_(not_("return")), mid.static_name.is_(not_("exit")), mid.static_name.is_(not_("cd"))))).has(outer.static_name.is_("||"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2015"]),
)
