use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const GAP: Pixels = px(8.);
const MARGIN: Pixels = px(16.);
const BOX_WIDTH: Pixels = px(480.);
const RADIUS: f32 = 18.;
const PILL_IN: Duration = Duration::from_millis(160);
const GROW: Duration = Duration::from_millis(220);
const SETTLE: f32 = 4.;

/// What moves the float, timed from when it began so that a redraw or a scroll never plays it again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Motion {
    #[default]
    Still,
    PillIn(Instant),
    Grow {
        since: Instant,
        from: Bounds<Pixels>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    opacity: f32,
    content: f32,
    drop: f32,
    grown: f32,
    pub(super) moving: bool,
}

const REST: Frame = Frame { opacity: 1., content: 1., drop: 0., grown: 1., moving: false };

impl Motion {
    pub(super) fn frame(self, now: Instant, reduce_motion: bool) -> Frame {
        let (since, lasts) = match self {
            Motion::Still => return REST,
            Motion::PillIn(since) => (since, PILL_IN),
            Motion::Grow { since, .. } => (since, GROW),
        };
        let elapsed = now.saturating_duration_since(since);
        if elapsed >= lasts {
            return REST;
        }
        let t = ui::ease::cubic_bezier(0.23, 1., 0.32, 1.)(elapsed.as_secs_f32() / lasts.as_secs_f32());
        match self {
            _ if reduce_motion => Frame { opacity: t, moving: true, ..REST },
            Motion::Grow { .. } => Frame { content: t, grown: t, moving: true, ..REST },
            _ => Frame { opacity: t, drop: SETTLE * (1. - t), moving: true, ..REST },
        }
    }

    fn from(self) -> Option<Bounds<Pixels>> {
        if let Motion::Grow { from, .. } = self { Some(from) } else { None }
    }
}

/// The top and bottom of the picked rows, given those of the first and last as far as the list has measured them.
fn extent(top: Option<Pixels>, bottom: Option<Pixels>, pane: Bounds<Pixels>) -> Option<(Pixels, Pixels)> {
    match (top, bottom) {
        (None, None) => None,
        (top, bottom) => Some((top.unwrap_or(pane.top()).min(bottom.unwrap_or(pane.bottom())), bottom.unwrap_or(pane.bottom()))),
    }
}

/// Where a float `size` big goes in `pane`: under the picked rows, else over them, else at the pane's bottom. It starts `x` from the pane's left, and leaves with the rows once they scroll out.
fn place(pane: Bounds<Pixels>, (top, bottom): (Pixels, Pixels), size: Size<Pixels>, x: Pixels) -> Point<Pixels> {
    let left = (pane.left() + x).min(pane.right() - MARGIN - size.width).max(pane.left() + MARGIN);
    let (below, above) = (bottom + GAP, top - GAP - size.height);
    let top = if below + size.height + GAP <= pane.bottom() {
        below
    } else if above >= pane.top() {
        above
    } else {
        (pane.bottom() - GAP - size.height).max(pane.top())
    };
    point(left, top)
}

fn between(a: Bounds<Pixels>, b: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let mix = |a: Pixels, b: Pixels| a + (b - a) * t;
    Bounds {
        origin: point(mix(a.origin.x, b.origin.x), mix(a.origin.y, b.origin.y)),
        size: size(mix(a.size.width, b.size.width), mix(a.size.height, b.size.height)),
    }
}

fn row_top(list: &ListState, ix: usize) -> Option<Pixels> {
    if let Some(row) = list.bounds_for_item(ix) {
        return Some(row.top());
    }
    // The list gives no bounds to a row above the one it's scrolled to, though it knows their heights.
    let scroll = list.logical_scroll_top();
    (ix < scroll.item_ix && list.laid_out(ix))
        .then(|| list.viewport_bounds().top() - scroll.offset_in_item - (list.laid_out_height_from(ix) - list.laid_out_height_from(scroll.item_ix)))
}

fn row_bottom(list: &ListState, ix: usize) -> Option<Pixels> {
    list.bounds_for_item(ix).map(|row| row.bottom()).or_else(|| row_top(list, ix + 1))
}

pub(super) fn narrow(list: &ListState) -> bool {
    list.viewport_bounds().size.width < px(420.)
}

/// Places itself after `list` is laid out, so it follows a scroll or a refresh in the same frame.
pub(super) struct Float {
    pub(super) content: AnyElement,
    pub(super) wide: bool,
    pub(super) list: ListState,
    pub(super) rows: (usize, usize),
    pub(super) x: Pixels,
    pub(super) motion: Motion,
    pub(super) frame: Frame,
    pub(super) drawn: Rc<Cell<Bounds<Pixels>>>,
}

impl Element for Float {
    type RequestLayoutState = ();
    type PrepaintState = Option<(AnyElement, Bounds<Pixels>)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (window.request_layout(Style { position: Position::Absolute, ..Style::default() }, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let pane = self.list.viewport_bounds();
        let rows = extent(row_top(&self.list, self.rows.0), row_bottom(&self.list, self.rows.1), pane)?;
        let width = if self.wide { AvailableSpace::Definite((pane.size.width - MARGIN * 2.).min(BOX_WIDTH)) } else { AvailableSpace::MaxContent };
        let size = self.content.layout_as_root(size(width, AvailableSpace::MinContent), window, cx);
        let rest = Bounds { origin: place(pane, rows, size, self.x) + point(px(0.), px(self.frame.drop)), size };
        let bounds = self.motion.from().map_or(rest, |from| between(from, rest, self.frame.grown));
        self.drawn.set(bounds);
        let mut surface = ui::pop(div()).rounded(px(RADIUS)).size_full().opacity(self.frame.opacity).into_any_element();
        window.with_content_mask(Some(ContentMask { bounds: pane }), |window| {
            surface.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
            window.with_content_mask(Some(ContentMask { bounds }), |window| self.content.prepaint_at(bounds.origin, window, cx));
        });
        Some((surface, bounds))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((surface, bounds)) = drawn else { return };
        window.with_content_mask(Some(ContentMask { bounds: self.list.viewport_bounds() }), |window| {
            surface.paint(window, cx);
            window.with_content_mask(Some(ContentMask { bounds: *bounds }), |window| self.content.paint(window, cx));
        });
    }
}

impl Frame {
    pub(super) fn content_opacity(&self) -> f32 {
        self.opacity * self.content
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Duration, GROW, Instant, Motion, PILL_IN, Pixels, REST, Size, between, extent, place, point, px, size};

    const BOX: Size<Pixels> = size(px(480.), px(82.));

    fn pane() -> Bounds<Pixels> {
        Bounds { origin: point(px(100.), px(50.)), size: size(px(900.), px(600.)) }
    }

    fn at(x: f32, y: f32) -> gpui_kit::Point<Pixels> {
        point(px(x), px(y))
    }

    #[test]
    fn it_sits_under_the_last_picked_row() {
        assert_eq!(place(pane(), (px(200.), px(240.)), BOX, px(80.)), at(180., 248.));
    }

    #[test]
    fn it_flips_over_the_pick_when_there_is_no_room_below() {
        assert_eq!(place(pane(), (px(560.), px(560.)), BOX, px(80.)), at(180., 470.));
        assert_eq!(place(pane(), (px(540.), px(552.)), BOX, px(80.)), at(180., 560.), "exactly enough room below");
    }

    #[test]
    fn a_pick_that_fills_the_pane_keeps_it_at_the_bottom() {
        assert_eq!(place(pane(), (px(60.), px(640.)), BOX, px(80.)), at(180., 560.));
    }

    #[test]
    fn it_never_crosses_the_panes_sides() {
        assert_eq!(place(pane(), (px(200.), px(240.)), BOX, px(850.)).x, px(504.));
        assert_eq!(place(pane(), (px(200.), px(240.)), BOX, px(-30.)).x, px(116.));
    }

    #[test]
    fn it_leaves_with_its_rows_when_they_scroll_out() {
        assert!(place(pane(), (px(-300.), px(-280.)), BOX, px(80.)).y + BOX.height < pane().top());
        assert!(place(pane(), (px(900.), px(920.)), BOX, px(80.)).y > pane().bottom());
    }

    #[test]
    fn a_pick_partly_measured_reaches_the_panes_edge() {
        assert_eq!(extent(Some(px(200.)), None, pane()), Some((px(200.), px(650.))));
        assert_eq!(extent(None, Some(px(240.)), pane()), Some((px(50.), px(240.))));
        assert_eq!(extent(None, None, pane()), None);
    }

    #[test]
    fn the_pill_fades_in_as_it_settles_then_rests() {
        let since = Instant::now();
        let motion = Motion::PillIn(since);
        let first = motion.frame(since, false);
        assert!(first.opacity < 0.01 && first.drop > 3.9 && first.moving);
        assert_eq!(motion.frame(since + PILL_IN, false), REST);
    }

    #[test]
    fn the_box_grows_from_the_pill_while_its_contents_fade_in() {
        let since = Instant::now();
        let motion = Motion::Grow { since, from: pane() };
        let first = motion.frame(since, false);
        assert!(first.grown < 0.01 && first.content < 0.01 && first.opacity == 1.);
        assert_eq!(motion.frame(since + GROW, false), REST);
    }

    #[test]
    fn reduced_motion_only_fades() {
        let since = Instant::now();
        for motion in [Motion::PillIn(since), Motion::Grow { since, from: pane() }] {
            let f = motion.frame(since + Duration::from_millis(20), true);
            assert!(f.opacity < 1. && f.drop == 0. && f.grown == 1. && f.moving);
        }
    }

    #[test]
    fn growing_starts_at_the_pill_and_ends_at_the_box() {
        let (pill, open) = (Bounds { origin: at(180., 248.), size: size(px(170.), px(36.)) }, Bounds { origin: at(116., 148.), size: BOX });
        assert_eq!(between(pill, open, 0.), pill);
        assert_eq!(between(pill, open, 1.), open);
    }
}
