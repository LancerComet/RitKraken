use std::ops::Range;

use gpui_kit::{
    component::input::{
        EditorState, GutterDecoration, GutterDecorationCollection, OverviewRulerDecoration,
        OverviewRulerDecorationCollection, RangeDecoration, RangeDecorationCollection,
        TextDecoration, TextDecorationCollection,
    },
    *,
};

use super::ConflictReview;
use crate::app::theme::{Palette, palette};

pub(super) struct OutputHighlights {
    text: TextDecorationCollection,
    gutter: GutterDecorationCollection,
    ruler: OverviewRulerDecorationCollection,
    selection: RangeDecorationCollection,
    cached: Option<(Palette, usize, SharedString)>,
}

impl OutputHighlights {
    pub(super) fn new(output: &Entity<EditorState>, cx: &mut Context<ConflictReview>) -> Self {
        output.update(cx, |state, cx| Self {
            text: state.create_decorations_collection(Vec::new(), cx),
            gutter: state.create_gutter_decorations_collection(Vec::new(), cx),
            ruler: state.create_overview_ruler_decorations_collection(Vec::new(), cx),
            selection: state.create_range_decorations_collection(Vec::new(), cx),
            cached: None,
        })
    }
}

/// Conflict coordinates are one-based lines; editor decorations use UTF-8 bytes.
fn byte_range(starts: &[usize], lines: Range<usize>, length: usize) -> Range<usize> {
    let offset = |line: usize| {
        starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(length)
    };
    offset(lines.start)..offset(lines.end)
}

impl ConflictReview {
    pub(super) fn update_highlights(&mut self, cx: &mut Context<Self>) {
        let p = palette(cx);
        let text = self.output.read(cx).value();
        let key = (p, self.selected, text.clone());
        if self.highlights.cached.as_ref() == Some(&key) {
            return;
        }
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(ix, _)| ix + 1));
        let mut decorations = Vec::new();
        let mut gutter = Vec::new();
        let mut ruler = Vec::new();
        let mut selection = Vec::new();
        if let Some(document) = &self.document {
            for (ix, conflict) in document.conflicts().iter().enumerate() {
                let block = byte_range(&starts, conflict.lines(), text.len());
                gutter.push(GutterDecoration::new(block.clone()).with_color(rgb(p.warning).into()));
                ruler.push(
                    OverviewRulerDecoration::new(block.clone()).with_color(rgb(p.warning).into()),
                );
                if ix == self.selected {
                    selection.push(RangeDecoration::new(block).with_color(rgb(p.warning).into()));
                }
                // Non-overlapping spans keep markers and the diff3 base distinct.
                let mut cursor = conflict.lines().start;
                let mut parts = Vec::new();
                for (lines, color) in [
                    (conflict.current_lines(), p.success_bg),
                    (conflict.incoming_lines(), p.info_bg),
                ] {
                    parts.push((cursor..lines.start, p.warning_bg));
                    cursor = lines.end;
                    parts.push((lines, color));
                }
                parts.push((cursor..conflict.lines().end, p.warning_bg));
                for (lines, color) in parts {
                    let range = byte_range(&starts, lines, text.len());
                    if !range.is_empty() {
                        decorations.push(TextDecoration::new(
                            range,
                            HighlightStyle {
                                background_color: Some(rgb(color).into()),
                                ..Default::default()
                            },
                        ));
                    }
                }
            }
        }
        self.highlights.text.set(decorations, cx);
        self.highlights.gutter.set(gutter, cx);
        self.highlights.ruler.set(ruler, cx);
        self.highlights.selection.set(selection, cx);
        self.highlights.cached = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use super::byte_range;

    #[test]
    fn conflict_lines_map_to_utf8_bytes_with_crlf_and_eof() {
        let text = "<<<<<<< HEAD\r\n当前\r\n=======\r\n传入\r\n>>>>>>> branch";
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(ix, _)| ix + 1));
        assert_eq!(&text[byte_range(&starts, 2..3, text.len())], "当前\r\n");
        assert_eq!(&text[byte_range(&starts, 4..5, text.len())], "传入\r\n");
        assert_eq!(byte_range(&starts, 1..6, text.len()), 0..text.len());
        assert!(byte_range(&starts, 3..3, text.len()).is_empty());
    }
}
