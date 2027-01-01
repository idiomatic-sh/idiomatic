load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d = select.ast("declaration")
    return d.has(d.static_name.matches(r"(?i)^(?:box-align|box-direction|box-flex|box-flex-group|box-lines|box-ordinal-group|box-orient|box-pack|clip|column-gap-deprecated|grid-column-gap|grid-gap|grid-row-gap|ime-mode|page-break-after|page-break-before|page-break-inside|word-wrap)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["property-no-deprecated"]),
)
