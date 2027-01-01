load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    b = select.ast("binary-expression")
    rhs = field("right", ["string", "raw-string"])
    return b.has(rhs).has(b.static_name.is_("=~")).emit(rhs)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2076"]),
)
