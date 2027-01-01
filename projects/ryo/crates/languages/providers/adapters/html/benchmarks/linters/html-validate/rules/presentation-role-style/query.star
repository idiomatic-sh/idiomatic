load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.static_name.is_("role"), a.string_decoded.is_("presentation"))

QUERY = query(
    arm0(),
    suppress = suppress(["presentation-role-style"]),
)
