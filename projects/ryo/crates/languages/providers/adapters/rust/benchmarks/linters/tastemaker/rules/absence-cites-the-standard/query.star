QUERY = query(
    select.glob(["**/contract.rs", "contract.rs"]).ast("fn").has(contains("ident", text = ["NoSuchConstruct", "NoManifests"])),
    unless = select.glob(["**/contract.rs", "contract.rs"]).ast("fn").has(contains("comment", matches = r"standard:")),
)
