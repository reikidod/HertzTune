#[test]
fn catalog_contains_existing_and_imported_registry_tweaks() {
    let source = include_str!("../src/model.rs");
    assert!(source.contains("reg(\"game-dvr\""));
    assert!(source.contains("reg(\"sticky-keys-shortcut\""));
    assert!(source.contains("reg(\"network-throttling-off\""));
    assert!(source.contains("reg(\"transparency-off\""));
    assert!(source.contains("RegistryHive::LocalMachine"));
    assert!(source.matches("reg(\"").count() >= 50);
}
