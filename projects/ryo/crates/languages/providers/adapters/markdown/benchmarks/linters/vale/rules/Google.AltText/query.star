load("markdown/vale/directives.star", "suppress")

def arm0():
    img = select.ast("image")
    return img.has(img.string_decoded.matches(r"(?i)\A(?:an? )?(?:image|photo|picture|screenshot|graphic) of\b"))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.AltText"]),
)
