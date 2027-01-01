load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    r = child("regex")
    return select.ast("expansion").has(child(["hash", "double-hash", "percent", "double-percent", "slash", "double-slash", "exp-op"], text = ["#", "##", "%", "%%", "/", "//", "/#", "/%"]), r.has(child("regex-lex", matches = r"\$[A-Za-z_{]"))).emit(r)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2295"]),
)
