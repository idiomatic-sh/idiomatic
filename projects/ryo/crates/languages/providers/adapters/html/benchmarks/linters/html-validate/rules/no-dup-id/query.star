load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.static_name.is_("id"), a.binding_writes.is_(gt(1)), a.binding_id.is_(not_(a.start)))

QUERY = query(
    arm0(),
    suppress = suppress(["no-dup-id"]),
)
