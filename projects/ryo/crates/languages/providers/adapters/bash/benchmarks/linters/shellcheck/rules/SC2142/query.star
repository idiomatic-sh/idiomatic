load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    rs = child("raw-string")
    return select.ast("command").has(field("name", "command-name").has(child("word", static_name = "alias")), field("argument", "concatenation").has(rs.has(rs.string_decoded.matches(r"\$[1-9@*]")))).emit(rs)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2142"]),
)
