use ritkraken_diff::source_changed_lines;

#[test]
fn replacements_and_insertions_keep_each_sources_coordinates() {
    assert_eq!(
        source_changed_lines("same\nold\ntail\n", "same\nnew\nextra\ntail\n"),
        [vec![2..3], vec![2..4]],
    );
    assert_eq!(
        source_changed_lines("same\ntail\n", "same\ninsert\ntail\n"),
        [vec![2..2], vec![2..3]],
    );
}

#[test]
fn deleted_files_unicode_crlf_and_identical_sources() {
    assert_eq!(
        source_changed_lines("当前\r\n末尾", ""),
        [vec![1..3], vec![1..1]]
    );
    assert_eq!(source_changed_lines("", "新增"), [vec![1..1], vec![1..2]]);
    assert!(
        source_changed_lines("相同\r\n", "相同\r\n")
            .iter()
            .all(Vec::is_empty)
    );
}
