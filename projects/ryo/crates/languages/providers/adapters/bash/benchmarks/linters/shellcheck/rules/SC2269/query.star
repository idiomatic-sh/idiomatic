load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    a = select.ast("variable-assignment")
    e = field("value", "simple-expansion")
    return a.has(e).has(a.static_name.is_(e.static_name))

def arm1():
    a = select.ast("variable-assignment")
    e = child("simple-expansion")
    return a.has(field("value", "string").has(e.first(), child("simple-expansion").last())).has(a.static_name.is_(e.static_name))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2269"]),
)
