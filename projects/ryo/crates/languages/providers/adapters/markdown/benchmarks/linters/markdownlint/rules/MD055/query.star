load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    r = select.ast(["table-row-span", "table-delimiter-row"], capture = r"^(\s*\|?.)")
    return r.has(first_in_file(count_matches(r.text, r"^\s*\|")).is_(not_(count_matches(r.text, r"^\s*\|"))))

def arm1():
    r = select.ast(["table-row-span", "table-delimiter-row"], capture = r"(.\|?\s*)$")
    return r.has(first_in_file(count_matches(r.text, r"(?:^|[^\\])(?:\\\\)*\|\s*$")).is_(not_(count_matches(r.text, r"(?:^|[^\\])(?:\\\\)*\|\s*$"))))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD055", "table-pipe-style"]),
)
