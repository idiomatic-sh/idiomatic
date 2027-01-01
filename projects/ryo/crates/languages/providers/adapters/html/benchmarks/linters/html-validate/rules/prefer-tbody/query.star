load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    tb = select.ast("element")
    tr = child("element", qualified_name = "html:tr")
    return tb.has(parent("element", qualified_name = "html:table"), tr.first()).has(tb.qualified_name.is_("html:tbody"), tb.start.is_(tb.end)).emit(tr)

QUERY = query(
    arm0(),
    suppress = suppress(["prefer-tbody"]),
)
