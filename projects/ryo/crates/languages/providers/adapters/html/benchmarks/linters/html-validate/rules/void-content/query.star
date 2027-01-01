load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("end-tag", matches = r"^</(?i)(?:area|base|basefont|bgsound|br|col|embed|frame|hr|img|input|keygen|link|meta|param|source|track|wbr)(?:\s|>)"),
    suppress = suppress(["void-content"]),
)
