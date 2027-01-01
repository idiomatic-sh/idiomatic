load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    p = select.ast(["literal", "template-literal"])
    n = parent("member-expression")
    p2 = field("property", ["literal", "template-literal"])
    return p.has(n.has(p2)).has(p.start.is_(p2.start), p.string_decoded.is_("__iterator__")).emit(n)

QUERY = query(
    [
        select.ast("member-expression").has(field("property", "identifier", text = "__iterator__")).no(child("punctuator", text = "[")),
        arm0(),
    ],
    suppress = suppress(["no-iterator"]),
)
