load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    w = select.ast("word")
    return w.has(parent(["command", "case-item"])).has(w.static_name.is_(["{", "}"]))

QUERY = query(
    arm0(),
    suppress = suppress(["SC1083"]),
)
