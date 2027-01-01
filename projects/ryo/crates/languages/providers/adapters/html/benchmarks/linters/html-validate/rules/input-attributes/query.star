load("html/html-validate/html-validate-directives.star", "suppress")
load("html/html-validate/input-allowed-attr-types.star", "INPUT_ALLOWED_ATTR_TYPES")
load("html/html-validate/input-restricted-attrs.star", "INPUT_RESTRICTED_ATTRS")

def arm0():
    e = select.ast("element")
    t = field("attribute", "attribute", static_name = "type")
    a = field("attribute", "attribute", static_name = INPUT_RESTRICTED_ATTRS)
    return e.has(t.first(), a).has(e.qualified_name.is_("html:input"), t.string_decoded.is_(not_("")), tuple_(a.static_name, t.string_decoded).is_(not_(INPUT_ALLOWED_ATTR_TYPES))).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["input-attributes"]),
)
