load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    e = field("argument", "expansion")
    return select.ast("command").has(e.has(child("subscript").has(field("index", "word", static_name = ["@", "*"])))).emit(e)

def arm1():
    e = field("argument", "simple-expansion")
    return select.ast("command").has(e.has(child("special-variable-name", static_name = "@"))).emit(e)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2068"]),
)
