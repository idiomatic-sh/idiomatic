load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    tok = child(["code-fence", "code-line"])
    return select.ast(["fenced-code-block", "indented-code-block"]).has(tok).no(child(["code-fence", "code-line"], start = lt(tok.start))).has(first_in_file(count_matches(tok.text, r"^[`~]{3}")).is_(not_(count_matches(tok.text, r"^[`~]{3}"))))

QUERY = query(
    arm0(),
    suppress = suppress(["MD046", "code-block-style"]),
)
