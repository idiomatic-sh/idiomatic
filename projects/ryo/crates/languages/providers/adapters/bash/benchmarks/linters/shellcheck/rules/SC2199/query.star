load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    t = select.ast("test-command")
    e = contains("expansion")
    return t.has(e.has(child("subscript").has(field("index", "word", static_name = "@")))).has(t.static_name.is_("[[")).emit(e)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2199"]),
)
