load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(field("attribute", "attribute", static_name = "type", string_decoded = "password")).no(field("attribute", "attribute", static_name = "autocomplete")).has(e.static_name.is_("input"))

def arm1():
    a = select.ast("attribute")
    return a.has(parent("element", static_name = "input").has(field("attribute", "attribute", static_name = "type", string_decoded = "password"))).has(a.static_name.is_("autocomplete"), a.string_decoded.matches(r"^(?i)off$"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["autocomplete-password"]),
)
