use super::{LINE, LN, MARK, ROW_GROUP};
use crate::syntax::Spans;
use git::{Kind, Line};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

fn colors(kind: Kind) -> (Option<Token>, Token, &'static str) {
    match kind {
        Kind::Hunk => (Some(FILL_1), TEXT_4, ""),
        Kind::Add => (Some(DIFF_ADD_BG), SUCCESS_TEXT, "+"),
        Kind::Del => (Some(DIFF_DEL_BG), FAILED_TEXT, "-"),
        Kind::Context => (None, TEXT_4, ""),
    }
}

/// How a picked line sits in its column's run of picked lines, which rounds its outer corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Picked {
    pub(super) first: bool,
    pub(super) last: bool,
}

/// How far the picked tint reaches into the sign column, so the text keeps its place and still gets air.
const INSET: f32 = 6.;
const PICK_RADIUS: f32 = 7.;

/// Opaque, even over a glass pane, so the row's green or red doesn't show under it.
fn pick_fill() -> Hsla {
    let pane = crate::panels::pane_fill();
    let base = if pane.a < 1. { WINDOW_SOLID.into() } else { pane };
    base.blend(Hsla::from(INDIGO).opacity(if is_dark() { 0.26 } else { 0.17 }))
}

/// `INDIGO` as text: at its own lightness it's too faint for a line number.
fn pick_ink() -> Hsla {
    let c = Hsla::from(INDIGO);
    Hsla { l: if is_dark() { c.l.max(0.84) } else { c.l.min(0.52) }, ..c }
}

fn number(n: Option<usize>, picked: bool) -> Div {
    div()
        .w(px(LN))
        .flex_none()
        .pr(px(8.))
        .flex()
        .justify_end()
        .map(|d| if picked { d.text_color(pick_ink()) } else { d.text_color(TEXT_5).group_hover(ROW_GROUP, |s| s.text_color(TEXT_2)) })
        .child(n.map(|n| n.to_string()).unwrap_or_default())
}

/// Lines hidden before hunk `i`.
fn hidden_before(lines: &[Line], i: usize) -> usize {
    let before = lines[..i].iter().rev().find_map(|l| l.new).unwrap_or(0);
    git::hunk_start(&lines[i].text, '+').saturating_sub(before + 1)
}

/// Hunk `i`'s header as git printed it, its range then the code context.
pub(crate) fn hunk(lines: &[Line], i: usize) -> Div {
    let hidden = hidden_before(lines, i);
    let strip = div()
        .min_h(px(LINE))
        .pl(px(16.))
        .flex()
        .items_center()
        .gap(px(10.))
        .bg(FILL_1)
        .text_color(TEXT_4)
        .whitespace_nowrap()
        .overflow_hidden()
        .child(icon("unfold", 11., TEXT_4))
        .when(hidden > 0, |d| d.child(div().flex_none().font_family(ui_font()).text_size(px(12.5)).child(format!("{hidden} unchanged lines"))))
        .child(div().truncate().child(lines[i].text.trim().to_string()));
    // A list row doesn't measure its own margin, so the gap is padding on a bare wrapper.
    div().py(px(6.)).child(strip)
}

/// The first new-side line folded away above hunk `i`, the key `git::diff_texts` opens it by.
pub(super) fn fold_start(lines: &[Line], i: usize) -> Option<usize> {
    let hidden = hidden_before(lines, i);
    (hidden > 0).then(|| git::hunk_start(&lines[i].text, '+') - hidden)
}

/// A line of the diff. Picked, its text reads as selected and the line's green or red stays around it.
pub(crate) fn code(l: &Line, hl: Option<&Spans>, numbers: Vec<Option<usize>>, picked: Option<Picked>) -> Div {
    let (bg, fg, sign) = colors(l.kind);
    let spans = hl.cloned().unwrap_or_default();
    let mark = if picked.is_some() { MARK - INSET } else { MARK };
    let gutter = div()
        .flex()
        .flex_none()
        .children(numbers.into_iter().map(|n| number(n, picked.is_some())))
        .child(div().w(px(mark)).flex_none().text_color(fg).child(sign));
    let text = |spans: Spans| div().flex_1().min_w_0().child(StyledText::new(SharedString::from(l.text.clone())).with_highlights(spans));
    let row = div().min_h(px(LINE)).flex().items_start().when_some(bg, |d, bg| d.bg(bg)).child(gutter);
    match picked {
        None => row.child(text(spans).pr(px(16.)).text_color(TEXT_BODY)),
        Some(Picked { first, last }) => {
            let plain = spans.into_iter().map(|(r, s)| (r, HighlightStyle { background_color: None, ..s })).collect();
            row.child(
                text(plain)
                    .self_stretch()
                    .pl(px(INSET))
                    .pr(px(INSET))
                    .mr(px(16. - INSET))
                    .bg(pick_fill())
                    .text_color(TEXT)
                    .when(first, |d| d.rounded_t(px(PICK_RADIUS)))
                    .when(last, |d| d.rounded_b(px(PICK_RADIUS))),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fold_start, hidden_before};
    use git::parse;

    #[test]
    fn counts_lines_hidden_before_a_hunk() {
        let l = parse("@@ -40,2 +45,2 @@ export function f() {\n a\n b\n@@ -60,1 +65,1 @@\n c\n");
        assert_eq!((hidden_before(&l, 0), hidden_before(&l, 3)), (44, 18));
    }

    #[test]
    fn finds_the_first_folded_line() {
        let l = parse("@@ -40,2 +45,2 @@ export function f() {\n a\n b\n@@ -60,1 +65,1 @@\n c\n");
        assert_eq!(fold_start(&l, 0), Some(1));
        assert_eq!(fold_start(&l, 3), Some(47));
        assert_eq!(fold_start(&parse("@@ -1,1 +1,1 @@\n a\n"), 0), None);
    }
}
