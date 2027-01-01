load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("element", qualified_name = "html:form").no(
        contains("element", qualified_name = "html:button").no(
            field("attribute", "attribute", static_name = "type", string_decoded = ["button", "reset"])
        )
    ),
    unless = select.ast("element", qualified_name = "html:form").has(
        contains("element", qualified_name = "html:input").has(
            field("attribute", "attribute", static_name = "type", string_decoded = ["submit", "image"])
        )
    ),
    suppress = suppress(["wcag/h32"]),
)
