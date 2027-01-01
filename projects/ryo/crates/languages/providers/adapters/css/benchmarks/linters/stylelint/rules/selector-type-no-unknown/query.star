load("css/stylelint/known-html-mathml-tags.star", "KNOWN_HTML_MATHML_TAGS")
load("css/stylelint/known-svg-tags.star", "KNOWN_SVG_TAGS")
load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    tag = select.ast("ident-token")
    a = parent("at-rule")
    return tag.has(parent("prelude").has(parent("qualified-rule").no(parent("block").has(a.has(a.static_name.matches(r"(?i)^(?:-[a-z]+-)?keyframes$")))))).no(prev("delim-token", text = [".", "|"]), prev("colon-token")).has(lower(tag.static_name).is_(not_(KNOWN_HTML_MATHML_TAGS)), tag.static_name.is_(not_(KNOWN_SVG_TAGS)), tag.static_name.matches(not_(r"^[a-z][a-z0-9._-]*-[a-z0-9._-]*$")))

def arm1():
    tag = select.ast("ident-token")
    f = parent("function")
    a = parent("at-rule")
    return tag.has(f.has(ancestor("prelude").has(parent("qualified-rule").no(parent("block").has(a.has(a.static_name.matches(r"(?i)^(?:-[a-z]+-)?keyframes$"))))))).no(prev("delim-token", text = [".", "|"]), prev("colon-token")).has(lower(f.static_name).is_(["is", "where", "not", "has", "matches", "any", "host", "host-context", "slotted"]), lower(tag.static_name).is_(not_(KNOWN_HTML_MATHML_TAGS)), tag.static_name.is_(not_(KNOWN_SVG_TAGS)), tag.static_name.matches(not_(r"^[a-z][a-z0-9._-]*-[a-z0-9._-]*$")))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["selector-type-no-unknown"]),
)
