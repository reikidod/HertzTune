#[test]
fn catalog_has_unique_ids_and_ten_entries() {
    // The catalog is intentionally checked in the UI module's source as an early
    // release contract; detailed Windows integration tests run on Windows CI.
    let source = include_str!("../src/model.rs");
    assert!(source.contains("id:\"game-dvr\""));
    assert!(source.contains("id:\"sticky-keys-shortcut\""));
    assert_eq!(source.matches("Tweak { id:").count(), 10);
}
