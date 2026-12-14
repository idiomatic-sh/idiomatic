# idiomatic-sh-ryo-language

This crate defines how language providers recognize files and report syntax and project data to Ryo. The walk takes its recognition policy from a provider so each language can decide which paths to read before opening a file.

## Usage example

```rust
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::{Recognition, SourcePath};

struct SourceFiles;

impl LanguageServicePort for SourceFiles {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref().ends_with(".src") {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
}

assert_eq!(SourceFiles.recognizes(SourcePath::from("main.src")), Recognition::Reads);
assert_eq!(SourceFiles.recognizes(SourcePath::from("README.md")), Recognition::Declines);
```
