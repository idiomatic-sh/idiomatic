load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    a = select.ast("variable-assignment", op = "=")
    v_prev = declaration("variable-assignment")
    return a.has(field("name", "variable-name").has(v_prev.has(field("value", "array"))), field("value", ["word", "string", "raw-string"])).has(a.start.is_(gt(v_prev.start)))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2178"]),
)
