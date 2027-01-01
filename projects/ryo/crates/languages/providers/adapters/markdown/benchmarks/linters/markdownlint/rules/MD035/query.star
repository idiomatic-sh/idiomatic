load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    hr = select.ast("thematic-break")
    return hr.has(hr.static_name.is_(not_(first_in_file(hr.static_name))))

QUERY = query(
    arm0(),
    suppress = suppress(["MD035", "hr-style"]),
)
