use std::ops::Range;

use similar::{DiffTag, TextDiff};

/// Changed source lines on each side, in one-based, half-open coordinates.
/// Empty ranges retain insertion/deletion boundaries without coloring equal lines.
pub fn source_changed_lines(current: &str, incoming: &str) -> [Vec<Range<usize>>; 2] {
    let mut sides = [Vec::new(), Vec::new()];
    for op in TextDiff::from_lines(current, incoming).ops() {
        if op.tag() == DiffTag::Equal {
            continue;
        }
        for (side, range) in [op.old_range(), op.new_range()].into_iter().enumerate() {
            sides[side].push(range.start + 1..range.end + 1);
        }
    }
    sides
}
