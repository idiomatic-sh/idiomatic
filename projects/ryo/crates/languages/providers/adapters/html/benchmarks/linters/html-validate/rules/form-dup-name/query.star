load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    c = select.ast("element")
    f = nearest("element", qualified_name = "html:form")
    a = field("attribute", "attribute", static_name = "name")
    t = field("attribute", "attribute", static_name = "type")
    return c.has(f, a).no(t.has(t.string_decoded.matches(r"(?i)^radio$"))).has(c.qualified_name.is_(["html:input", "html:select", "html:textarea", "html:fieldset", "html:object", "html:output"]), a.string_decoded.is_(not_("")), a.string_decoded.matches(not_(r"\[\]$")), prior_count_in_file(tuple_(f.start, a.string_decoded)).is_(gt(0))).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["form-dup-name"]),
)
