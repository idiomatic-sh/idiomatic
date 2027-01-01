load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.static_name.is_("role"), a.string_decoded.is_(["command", "composite", "input", "landmark", "range", "roletype", "section", "sectionhead", "select", "structure", "widget", "window"]))

QUERY = query(
    arm0(),
    suppress = suppress(["no-abstract-role"]),
)
