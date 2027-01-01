load("css/stylelint/known-css-properties.star", "KNOWN_CSS_PROPERTIES")
load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    n = field("name", "ident-token")
    a = parent("at-rule")
    return select.ast("declaration").has(n).no(parent("block").has(a.has(a.static_name.matches(r"(?i)^(?:counter-style|font-face|font-palette-values|font-feature-values|page|position-try|property|view-transition|color-profile|annotation|character-variant|historical-forms|ornaments|styleset|stylistic|swash|top-left-corner|top-left|top-center|top-right|top-right-corner|bottom-left-corner|bottom-left|bottom-center|bottom-right|bottom-right-corner|left-top|left-middle|left-bottom|right-top|right-middle|right-bottom)$")))).has(n.static_name.starts_with(not_("-")), lower(n.static_name).is_(not_(KNOWN_CSS_PROPERTIES))).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["property-no-unknown"]),
)
