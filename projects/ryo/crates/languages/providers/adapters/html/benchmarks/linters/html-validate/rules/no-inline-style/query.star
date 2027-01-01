load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.static_name.is_("style"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-inline-style"]),
)
