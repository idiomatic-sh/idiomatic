load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    c = select.ast("fenced-code-block")
    return c.has(c.op.is_(not_(first_in_file(c.op))))

QUERY = query(
    arm0(),
    suppress = suppress(["MD048", "code-fence-style"]),
)
