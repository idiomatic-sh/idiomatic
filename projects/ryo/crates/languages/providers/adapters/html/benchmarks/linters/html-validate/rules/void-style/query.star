load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("start-tag", ends_with = "/>").has(parent("element", qualified_name = ["html:area", "html:base", "html:basefont", "html:bgsound", "html:br", "html:col", "html:embed", "html:frame", "html:hr", "html:img", "html:input", "html:keygen", "html:link", "html:meta", "html:param", "html:source", "html:track", "html:wbr"])),
    suppress = suppress(["void-style"]),
)
