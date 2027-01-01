load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    v = field("name", "variable-name", binding_reads = 0, binding_kind = not_("export"))
    return select.ast("variable-assignment").has(v.has(child("variable-name-lex", matches = not_(r"^_")))).emit(v)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2034"]),
)
