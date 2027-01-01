load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    src = field("argument", ["word", "string", "raw-string"])
    other = field("argument", start = not_(src.start))
    return select.ast("command").has(field("name", "command-name").has(child("word", static_name = "mv")), src.has(src.static_name.matches(not_(r"^-")))).no(other.has(other.static_name.matches(not_(r"^-"))))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2224"]),
)
