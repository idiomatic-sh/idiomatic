load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.static_name.is_("id"), a.string_decoded.matches(not_(r"^\p{L}[\p{L}\p{N}_-]*$")))

QUERY = query(
    arm0(),
    suppress = suppress(["valid-id"]),
)
