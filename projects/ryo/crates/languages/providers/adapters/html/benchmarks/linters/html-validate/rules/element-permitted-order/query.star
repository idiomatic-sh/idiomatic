load("html/html-validate/html-validate-directives.star", "suppress")

ORDER_RULES = [
    ("html:html", "html:head", "html:body"),
    ("html:details", "html:summary", not_("html:summary")),
    ("html:fieldset", "html:legend", not_("html:legend")),
    ("html:picture", "html:source", "html:img"),
    ("html:object", "html:param", not_("html:param")),
    (["html:audio", "html:video"], "html:source", not_("html:source")),
    (["html:audio", "html:video"], "html:track", not_(["html:source", "html:track"])),
    ("html:table", "html:caption", ["html:colgroup", "html:thead", "html:tbody", "html:tr", "html:tfoot"]),
    ("html:table", "html:colgroup", ["html:thead", "html:tbody", "html:tr", "html:tfoot"]),
    ("html:table", "html:thead", ["html:tbody", "html:tr", "html:tfoot"]),
    ("html:table", ["html:tbody", "html:tr"], "html:tfoot"),
]

QUERY = query(
    [
        select.ast("element", qualified_name = target_q).has(
            parent("element", qualified_name = parent_q),
            after("element", qualified_name = prev_q).first(),
        )
        for (parent_q, target_q, prev_q) in ORDER_RULES
    ],
    suppress = suppress(["element-permitted-order"]),
)
