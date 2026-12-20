# idiomatic-sh-ryo-language

Use this crate to register a language's parser and project reader with Ryo. The caller selects project inputs and a worker constructor at registration. Call `project()` before transferring the worker policy with `into_worker()`. The `link!` example in `tests/ui/pass_linked_with_a_walk.rs` shows the complete registration. The numbered visit shares validated source bytes with the parser and requests tokens only when a rule needs them.

## Usage example

```rust
use instrumentation::Off;
use ryo_language::author::concepts::{decoded, files, project_context};
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as _;
use ryo_language::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use ryo_language::author::concepts::files::interface::FilesServicePort as _;
use ryo_language::author::types::{
    ManifestName, PrimaryFileRole, ProjectDependencies, SourcePath,
};
use ryo_language::project::interface::ProjectServicePort as _;

let registration = ryo_language::factory::new(
    Off,
    || ProjectDependencies {
        files: files::factory::new(Off),
        context: project_context::factory::new(Off),
    },
    decoded::factory::new,
);
let inputs = registration.project();
let names = [ManifestName::from("manifest.cfg")];
let role = inputs.files.primary_role_from_manifests(
    SourcePath::from("pkg/manifest.cfg"), names.into_iter(),
);
assert_eq!(role, PrimaryFileRole::Configuration);

let selected = registration.into_worker();
let decoder = (selected.worker)(selected.instruments);
let mut buffer = FloatBuffer::default();
let text = decoder.binary64_text(FloatBits::from(1.5_f64.to_bits()), &mut buffer);
assert_eq!(<&str>::from(text), "1.5");
```
