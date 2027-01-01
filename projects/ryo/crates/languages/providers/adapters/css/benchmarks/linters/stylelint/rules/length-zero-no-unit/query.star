load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    dim = select.ast("dimension-token")
    d = parent("declaration")
    return dim.has(d).has(d.static_name.starts_with(not_("--")), d.static_name.is_(not_(["flex", "flex-basis", "line-height", "grid-template-columns", "grid-template-rows"])), dim.numeric_value.is_(0), dim.numeric_suffix.matches(r"(?i)^(?:px|em|rem|ex|rex|cap|rcap|ch|rch|ic|ric|lh|rlh|vw|vh|vi|vb|vmin|vmax|svw|svh|svi|svb|svmin|svmax|lvw|lvh|lvi|lvb|lvmin|lvmax|dvw|dvh|dvi|dvb|dvmin|dvmax|cqw|cqh|cqi|cqb|cqmin|cqmax|cm|mm|q|in|pc|pt)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["length-zero-no-unit"]),
)
