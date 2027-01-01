load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = child("command", static_name = "echo")
    return select.ast("command-substitution").has(c.has(field("argument", "string").has(child("simple-expansion").first(), child("simple-expansion").last()).first(), field("argument", "string").last()).first(), child("command").last()).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2116"]),
)
