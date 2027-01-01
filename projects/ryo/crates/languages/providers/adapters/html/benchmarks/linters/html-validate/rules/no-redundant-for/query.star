load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    f = select.ast("attribute")
    id_attr = field("attribute", "attribute", static_name = "id")
    return f.has(parent("element", qualified_name = "html:label").has(contains("element").has(id_attr))).has(f.static_name.is_("for"), f.string_decoded.is_(id_attr.string_decoded), f.string_decoded.matches(r"\S"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-redundant-for"]),
)
