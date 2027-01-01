load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    a = select.ast("at-rule")
    d = child("declaration")
    s = field("value", "string-token")
    return a.has(field("block", "block").has(d.has(s))).has(lower(a.static_name).is_("property"), lower(d.static_name).is_("syntax"), s.string_decoded.matches(not_(r"^\s*(?:\*|(?:<(?:angle|color|custom-ident|image|integer|length|length-percentage|number|percentage|resolution|string|time|url|transform-function)>[+#]?|<transform-list>|(?:--|-?[a-zA-Z_])[a-zA-Z0-9_-]*[+#]?)(?:\s*\|\s*(?:<(?:angle|color|custom-ident|image|integer|length|length-percentage|number|percentage|resolution|string|time|url|transform-function)>[+#]?|<transform-list>|(?:--|-?[a-zA-Z_])[a-zA-Z0-9_-]*[+#]?))*)\s*$"))).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["syntax-string-no-invalid"]),
)
