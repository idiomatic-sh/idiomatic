load("markdown/vale/directives.star", "suppress")

HEADING_EXCEPTIONS = [
    "Azure",
    "CLI",
    "Cosmos",
    "Docker",
    "Emmet",
    "gRPC",
    "I",
    "Kubernetes",
    "Linux",
    "macOS",
    "Marketplace",
    "MongoDB",
    "REPL",
    "Studio",
    "TypeScript",
    "URLs",
    "Visual",
    "VS",
    "Windows",
    "JSON",
]

def arm0():
    t = select.ast("text-span", capture = r"\s+([A-Z][a-z]+)")
    h = ancestor("heading")
    return t.has(h).has(t.text.is_(not_(HEADING_EXCEPTIONS)), prior_count_in_file(h.start).is_(0)).emit(h)

QUERY = query(
    arm0(),
    suppress = suppress(["Google.Headings"]),
)
