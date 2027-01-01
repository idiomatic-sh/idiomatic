load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    e = parent("element")
    return a.has(e.has(e.qualified_name.matches(r"^html:"))).has(a.static_name.is_("class"), a.string_decoded.matches(r"\S\s+\S"), distinct_matches(a.string_decoded, r"\S+").is_(lt(count_matches(a.string_decoded, r"\S+"))))

QUERY = query(
    arm0(),
    suppress = suppress(["no-dup-class"]),
)
