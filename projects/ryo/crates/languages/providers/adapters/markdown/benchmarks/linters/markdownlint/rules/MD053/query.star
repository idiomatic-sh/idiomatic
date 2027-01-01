load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    d = select.ast("link-definition")
    return d.has(d.binding_reads.is_(0), d.static_name.is_(not_("//")))

QUERY = query(
    arm0(),
    suppress = suppress(["MD053", "link-image-reference-definitions"]),
)
