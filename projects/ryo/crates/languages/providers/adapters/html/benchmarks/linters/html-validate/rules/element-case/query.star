load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = parent("element")
    return select.ast("start-tag", matches = r"^<[a-z0-9:-]*[A-Z]").has(e).has(e.qualified_name.starts_with("html:"))

QUERY = query(
    arm0(),
    suppress = suppress(["element-case"]),
)
