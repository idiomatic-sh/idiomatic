load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    a = field("argument", "word")
    return select.ast("command").has(field("name", "command-name").has(child("word", static_name = "find")), a.first()).has(a.static_name.matches(r"^-[a-zA-Z]"), a.static_name.is_(not_(["-H", "-L", "-P", "-D", "-O"])))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2185"]),
)
