load("html/html-validate/html-validate-directives.star", "suppress")

OCC_PAIRS = [
    ("html:fieldset", "html:legend"),
    ("html:figure", "html:figcaption"),
    ("html:head", ["html:base", "html:title"]),
    ("html:html", ["html:head", "html:body"]),
    ("html:select", "html:button"),
    ("html:table", ["html:caption", "html:thead", "html:tfoot"]),
]
HEADINGS = ["html:h1", "html:h2", "html:h3", "html:h4", "html:h5", "html:h6"]

QUERY = query(
    [
        select.ast("element", qualified_name = child_q).has(
            parent("element", qualified_name = parent_q),
            after_same("qualified_name", "element").first(),
        )
        for (parent_q, child_q) in OCC_PAIRS
    ] + [
        select.ast("element", qualified_name = HEADINGS).has(
            parent("element", qualified_name = "html:hgroup"),
            after("element", qualified_name = HEADINGS).first(),
        )
    ],
    suppress = suppress(["element-permitted-occurrences"]),
)
