load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    a = field("argument", ["word", "string", "raw-string"])
    return c.has(a).has(c.static_name.is_("tr"), a.string_decoded.matches(r"^\[[^\]:]+-[^\]:]+\]$")).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2021"]),
)
