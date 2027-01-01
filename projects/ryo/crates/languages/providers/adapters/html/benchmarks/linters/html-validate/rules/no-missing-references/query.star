load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.binding_access.is_("read"), a.binding_state.is_("unbound"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-missing-references"]),
)
