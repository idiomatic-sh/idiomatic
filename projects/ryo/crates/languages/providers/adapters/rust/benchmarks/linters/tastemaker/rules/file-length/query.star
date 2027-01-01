def arm0():
    f = select.contents()
    return f.has(f.file_lines.is_(gt(350)))

QUERY = query(arm0())
