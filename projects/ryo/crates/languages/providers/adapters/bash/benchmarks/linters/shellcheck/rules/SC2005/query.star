load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(field("argument", "string").has(child("command-substitution").first(), child("command-substitution").last()).first(), field("argument", "string").last()).has(c.static_name.is_("echo"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2005"]),
)
