load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    arg = field("argument", "word", static_name = "a-z")
    return c.has(arg).has(c.static_name.is_("tr")).emit(arg)

def arm1():
    c = select.ast("command")
    arg = field("argument", ["string", "raw-string"], string_decoded = "a-z")
    return c.has(arg).has(c.static_name.is_("tr")).emit(arg)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2018"]),
)
