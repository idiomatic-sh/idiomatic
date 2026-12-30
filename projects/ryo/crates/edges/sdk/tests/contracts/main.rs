//! External contract suite proving caller-selected single and batch provider registration.

use ryo::query::{ProviderDescriptor, ProviderName, ProviderRegistry, RunError};

#[test]
fn registers_individual_and_grouped_provider_connections() {
    let blank = ProviderRegistry::empty().with_provider(ProviderDescriptor {
        name: ProviderName(String::from("  ")),
    });
    assert_eq!(blank, Err(RunError::InvalidSpec));

    let single = ProviderRegistry::empty()
        .with_provider(ProviderDescriptor {
            name: ProviderName(String::from("first")),
        })
        .expect("register single provider");
    let dup_single = single.clone().with_provider(ProviderDescriptor {
        name: ProviderName(String::from("first")),
    });
    assert_eq!(dup_single, Err(RunError::InvalidSpec));

    let dup_batch = single.clone().with_connections(|| {
        Ok(vec![
            ProviderDescriptor {
                name: ProviderName(String::from("second")),
            },
            ProviderDescriptor {
                name: ProviderName(String::from("second")),
            },
        ])
    });
    assert_eq!(dup_batch, Err(RunError::InvalidSpec));

    let registered = single
        .with_connections(|| {
            Ok(vec![
                ProviderDescriptor {
                    name: ProviderName(String::from("second")),
                },
                ProviderDescriptor {
                    name: ProviderName(String::from("third")),
                },
            ])
        })
        .expect("register grouped providers");
    assert_eq!(registered.providers.len(), 3_usize);
    assert_eq!(registered.providers[0].name.0, "first");
    assert_eq!(registered.providers[1].name.0, "second");
    assert_eq!(registered.providers[2].name.0, "third");
}
