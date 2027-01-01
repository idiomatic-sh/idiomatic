load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    outer = select.ast("for-statement")
    inner = contains("for-statement")
    return outer.has(field("body", "do-group").has(inner)).has(outer.static_name.is_(inner.static_name)).emit(inner)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2165"]),
)
