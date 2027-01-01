load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    cn = field("name", "command-name")
    return select.ast("command").has(cn.has(child("word").has(child("word-lex", starts_with = "-")))).emit(cn)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2215"]),
)
