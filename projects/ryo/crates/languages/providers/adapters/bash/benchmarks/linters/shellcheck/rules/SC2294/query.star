load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(field("argument", "string").has(child("simple-expansion").has(child("special-variable-name", static_name = "@")))).has(c.static_name.is_("eval"))

def arm1():
    c = select.ast("command")
    return c.has(field("argument", "string").has(child("expansion").has(child("subscript").has(field("index", "word", static_name = "@"))))).has(c.static_name.is_("eval"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2294"]),
)
