load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    id_attr = select.ast("attribute")
    name_attr = field("attribute", "attribute", static_name = "name")
    return id_attr.has(parent("element", qualified_name = "html:map").has(name_attr)).has(id_attr.static_name.is_("id"), id_attr.string_decoded.is_(not_(name_attr.string_decoded)))

QUERY = query(
    arm0(),
    suppress = suppress(["map-id-name"]),
)
