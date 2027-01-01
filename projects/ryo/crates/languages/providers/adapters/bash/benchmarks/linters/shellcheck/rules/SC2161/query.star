load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    t = field("condition", "test-command", static_name = ["[", "[["])
    return select.ast("while-statement").has(t.has(child("number", numeric_value = 1))).emit(t)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2161"]),
)
