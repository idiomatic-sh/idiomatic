load("html/html-validate/html-validate-directives.star", "suppress")

def arm0(branch):
    e = select.ast("element", qualified_name = ["html:nav", "html:aside", "html:main"])
    st = child("start-tag")
    base = e.has(st).no(field("attribute", "attribute", static_name = "role"))
    if branch == 0:
        return base.has(
            (first_in_file(e.start) + count_matches(st.text, r"(?i)\saria-label(?:ledby)?\s*=")).is_(first_in_file(e.start)),
            count_in_file(e.static_name).is_(gt(1)),
        )
    else:
        return base.has(
            (first_in_file(e.start) + count_matches(st.text, r"(?i)\saria-label\s*=\s*(?:\x22\s*\x22|'\s*')")).is_(first_in_file(e.start) + 1),
            count_in_file(e.static_name).is_(gt(1)),
        )

def arm1(branch):
    e = select.ast("element", qualified_name = ["html:header", "html:footer"])
    st = child("start-tag")
    base = e.has(st).no(
        field("attribute", "attribute", static_name = "role"),
        ancestor("element", qualified_name = ["html:article", "html:aside", "html:main", "html:nav", "html:section"]),
    )
    if branch == 0:
        return base.has(
            (first_in_file(e.start) + count_matches(st.text, r"(?i)\saria-label(?:ledby)?\s*=")).is_(first_in_file(e.start)),
            count_in_file(e.static_name).is_(gt(1)),
        )
    else:
        return base.has(
            (first_in_file(e.start) + count_matches(st.text, r"(?i)\saria-label\s*=\s*(?:\x22\s*\x22|'\s*')")).is_(first_in_file(e.start) + 1),
            count_in_file(e.static_name).is_(gt(1)),
        )

def arm2(branch):
    e = select.ast("element")
    st = child("start-tag")
    r = field(
        "attribute",
        "attribute",
        static_name = "role",
        string_decoded = ["navigation", "complementary", "main", "banner", "contentinfo", "form", "region"],
    )
    base = e.has(st.first(), r).has(e.qualified_name.starts_with("html:"))
    if branch == 0:
        return base.has(
            (first_in_file(e.start) + count_matches(st.text, r"(?i)\saria-label(?:ledby)?\s*=")).is_(first_in_file(e.start)),
            count_in_file(r.string_decoded).is_(gt(1)),
        )
    else:
        return base.has(
            (first_in_file(e.start) + count_matches(st.text, r"(?i)\saria-label\s*=\s*(?:\x22\s*\x22|'\s*')")).is_(first_in_file(e.start) + 1),
            count_in_file(r.string_decoded).is_(gt(1)),
        )

def arm3():
    e = select.ast("element", qualified_name = ["html:nav", "html:aside", "html:main", "html:header", "html:footer", "html:form", "html:section"])
    lbl = field("attribute", "attribute", static_name = "aria-label")
    return e.has(lbl).has(
        lbl.string_decoded.matches(r"\S"),
        count_in_file(concat(e.static_name, "@", lbl.string_decoded)).is_(gt(1)),
    ).emit(lbl)

QUERY = query(
    [arm0(b) for b in range(2)] + [arm1(b) for b in range(2)] + [arm2(b) for b in range(2)] + [arm3()],
    suppress = suppress(["unique-landmark"]),
)
