load("markdown/vale/directives.star", "suppress")

def arm0():
    t = select.ast("text-span", capture = r"((?:\b(?:Note|Caution|Warning|Success))?:\s[A-Z]\w+)")
    return t.has(t.text.matches(not_(r"^(?:Note|Caution|Warning|Success):")))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.Colons"]),
)
