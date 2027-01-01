load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = select.glob("**", path_matches = r"\.pyi$").ast("comment", matches = r"^#\s*type:\s*([^#]+)(\s*#.*?)?$")
    return c.has(c.text.matches(not_(r"^#\s*type:\s*ignore([^#]+)?(\s*#.*?)?$")))

QUERY = query(
    arm0(),
    suppress = suppress(["PYI033"]),
)
