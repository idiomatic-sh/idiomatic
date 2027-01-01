load("markdown/vale/directives.star", "suppress")

def arm0():
    img = select.ast("image")
    return img.has(char_len(img.string_decoded).is_(gt(155)))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.AltTextLength"]),
)
