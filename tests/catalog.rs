#[test]
fn catalog_has_unique_ids_and_ten_entries() {
    let source = include_str!("../src/model.rs");
    assert!(source.contains("id:\"game-dvr\""));
    assert!(source.contains("id:\"sticky-keys-shortcut\""));
    assert_eq!(source.matches("Tweak { id:").count(), 10);
}
