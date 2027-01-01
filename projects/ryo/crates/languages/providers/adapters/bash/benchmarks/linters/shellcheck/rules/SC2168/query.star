load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    kw = child("kw-local")
    return select.ast("declaration-command").has(kw).no(ancestor("function-definition")).emit(kw)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2168"]),
)
