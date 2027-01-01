load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    lbl = select.ast("element")
    al = field("attribute", "attribute", static_name = "aria-label")
    t = child("text")
    return lbl.has(field("attribute", "attribute", static_name = "for").has(declaration("element").has(al.first())).first(), t).has(lbl.qualified_name.is_("html:label"), t.string_decoded.is_(al.string_decoded)).emit(al)

QUERY = query(
    arm0(),
    suppress = suppress(["no-redundant-aria-label"]),
)
