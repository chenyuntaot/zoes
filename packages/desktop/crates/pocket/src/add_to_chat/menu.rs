use super::{ChatComposer, ChatEvent, Choice};
use crate::actions::JumpToTab;
use crate::palette::{hint, marked, matches};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// The choices whose title or agent holds every word.
fn matching<'a>(choices: &'a [Choice], words: &[String], agent: impl Fn(&str) -> String) -> Vec<&'a Choice> {
    choices.iter().filter(|c| matches(words, &[&c.title, &agent(&c.provider)])).collect()
}

/// The row the highlight starts on: `target` while it's shown, else the first that can take a quote, else "New session…" after the rest.
fn first_row(rows: &[&Choice], target: Option<&str>) -> usize {
    rows.iter().position(|c| Some(c.id.as_str()) == target).or_else(|| rows.iter().position(|c| c.ready)).unwrap_or(rows.len())
}

/// The next row from `ix` that can be picked, wrapping; `ready` ends with "New session…", which always can.
fn next_ready(ready: &[bool], ix: usize, down: bool) -> usize {
    let n = ready.len();
    let mut i = ix.min(n - 1);
    for _ in 0..n {
        i = if down { (i + 1) % n } else { (i + n - 1) % n };
        if ready[i] {
            break;
        }
    }
    i
}

/// The session ⌘`n` picks: the `n`th of the first nine rows, if it can take a quote.
fn jump_target<'a>(rows: &[&'a Choice], n: usize) -> Option<&'a Choice> {
    rows.get(n.checked_sub(1)?).copied().filter(|c| c.ready && n <= 9)
}

fn subtitle(agent: &str, note: &str) -> String {
    if note.is_empty() { agent.to_string() } else { format!("{agent} · {note}") }
}

const MENU_GAP: Pixels = px(6.);
const WINDOW_MARGIN: Pixels = px(8.);
const LIST_HEIGHT: Pixels = px(260.);
const AROUND_LIST: Pixels = px(74.);

/// The menu's corner, its place and its list's height, never covering `card`: over it where the menu fits or has more room, else under.
fn menu_spot(card: Bounds<Pixels>, window: Size<Pixels>) -> (Anchor, Point<Pixels>, Pixels) {
    let around = MENU_GAP + WINDOW_MARGIN + AROUND_LIST;
    let (over, under) = (card.top() - around, window.height - card.bottom() - around);
    let list = |room: Pixels| room.max(px(0.)).min(LIST_HEIGHT);
    if over >= LIST_HEIGHT || over >= under {
        (Anchor::BottomLeft, point(card.left(), card.top() - MENU_GAP), list(over))
    } else {
        (Anchor::TopLeft, point(card.left(), card.bottom() + MENU_GAP), list(under))
    }
}

impl ChatComposer {
    fn highlighted_row(&self, total: usize) -> usize {
        self.highlight.min(total)
    }

    fn highlight_row(&mut self, row: usize) {
        self.highlight = row;
        self.scroll.scroll_to_item(row);
    }

    fn rows(&self, cx: &App) -> Vec<&Choice> {
        matching(&self.side.choices, &words(&self.search.read(cx).value()), |p| self.side.agent_name(p))
    }

    pub(super) fn reset_highlight(&mut self, cx: &App) {
        let row = first_row(&self.rows(cx), self.side.target.as_deref());
        self.highlight_row(row);
    }

    pub(crate) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = true;
        self.search.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        self.scroll.set_offset(Point::default());
        self.reset_highlight(cx);
        // A scroll is dropped until the list has been laid out once: the next frame lays it out, the one after can scroll it.
        cx.on_next_frame(window, |_, window, cx| {
            cx.on_next_frame(window, |this, _, cx| {
                this.highlight_row(this.highlight);
                cx.notify();
            })
        });
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = false;
        self.input.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn pick_target(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.target = Some(id);
        self.close_menu(window, cx);
    }

    fn on_menu_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (ix, ready, row) = {
            let rows = self.rows(cx);
            let ix = self.highlighted_row(rows.len());
            (ix, rows.iter().map(|c| c.ready).chain([true]).collect::<Vec<_>>(), rows.get(ix).map(|c| (c.id.clone(), c.ready)))
        };
        match ev.keystroke.key.as_str() {
            "enter" => match row {
                Some((id, true)) => self.pick_target(id, window, cx),
                Some(_) => return,
                None => cx.emit(ChatEvent::NewSession),
            },
            key @ ("up" | "down") => {
                self.highlight_row(next_ready(&ready, ix, key == "down"));
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn highlight_on_hover(row: usize, cx: &Context<Self>) -> impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
            if this.highlight != row {
                this.highlight = row;
                cx.notify();
            }
        })
    }

    pub(super) fn target_picker(&self, chosen: Option<&Choice>, narrow: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = self.menu;
        let pill = ui::popover_trigger(
            div()
                .id("chat-target")
                .h(px(30.))
                .min_w_0()
                .px(px(9.))
                .flex()
                .items_center()
                .gap(px(7.))
                .rounded(px(15.))
                .cursor_pointer()
                .hover(|s| s.bg(FILL_3))
                .when(open, |d| d.bg(FILL_4)),
            open,
            cx.listener(|this, _: &MouseDownEvent, window, cx| this.open_menu(window, cx)),
        );
        let pill = match chosen {
            Some(c) => {
                let name = div().font_weight(FontWeight::SEMIBOLD).child(self.side.agent_name(&c.provider));
                pill.child(provider_icon(&c.provider, 14., TEXT)).map(|d| match narrow {
                    true => d.child(name.min_w_0().truncate()),
                    false => d.child(name.flex_none()).child(div().min_w_0().truncate().text_color(TEXT_2).child(c.title.clone())),
                })
            }
            None => pill.text_color(TEXT_2).child(div().min_w_0().truncate().child(i18n::t("No agent").to_string())),
        };
        pill.child(icon("chevron-down", 12., TEXT_3))
    }

    pub(super) fn agent_menu(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (anchor, at, list_height) = menu_spot(self.card.get(), window.viewport_size());
        let query = self.search.read(cx).value();
        let words = words(&query);
        let rows = self.rows(cx);
        let highlight = self.highlighted_row(rows.len());
        let picked = self.side.chosen().map(|c| c.id.clone());
        let items = rows.iter().enumerate().map(|(i, c)| {
            let id = c.id.clone();
            let shortcut = if picked.as_ref() == Some(&c.id) {
                icon("check", 14., TEXT).into_any_element()
            } else if jump_target(&rows, i + 1).is_some() {
                ui::kbd(&format!("⌘{}", i + 1)).into_any_element()
            } else {
                div().into_any_element()
            };
            div()
                .id(("chat-choice", i))
                .flex_none()
                .px(px(10.))
                .py(px(7.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .text_size(px(13.))
                .when(i == highlight, |d| d.bg(FILL_3))
                .child(provider_icon(&c.provider, 15., TEXT))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(marked(c.title.clone(), &words)))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(TEXT_3)
                                .child(marked(subtitle(&self.side.agent_name(&c.provider), &c.note), &words)),
                        ),
                )
                .child(shortcut)
                .when(!c.ready, |d| d.opacity(0.5))
                .when(c.ready, |d| {
                    d.cursor_pointer()
                        .on_mouse_move(Self::highlight_on_hover(i, cx))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.pick_target(id.clone(), window, cx)))
                })
        });
        let empty = (rows.is_empty() && !words.is_empty())
            .then(|| div().px(px(10.)).pt(px(10.)).pb(px(6.)).text_size(px(12.5)).text_color(TEXT_3).child(format!("No session matches “{}”.", query.trim())));
        let new = div()
            .id("chat-new-session")
            .h(px(34.))
            .px(px(10.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(highlight == rows.len(), |d| d.bg(FILL_3))
            .text_size(px(13.))
            .child(icon("plus", 15., TEXT_2))
            .child("New session…")
            .on_mouse_move(Self::highlight_on_hover(rows.len(), cx))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ChatEvent::NewSession)));
        let search = div()
            .h(px(42.))
            .px(px(14.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .border_b(px(0.5))
            .border_color(SEPARATOR)
            .child(icon("search", 14., TEXT_3))
            .child(div().flex_1().text_size(px(13.)).child(Input::new(&self.search).appearance(false).p_0().text_size(px(13.))));
        let keys = div()
            .h(px(32.))
            .px(px(14.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14.))
            .border_t(px(0.5))
            .border_color(SEPARATOR)
            .text_size(px(11.))
            .text_color(TEXT_3)
            .child(hint("↑↓", "Move"))
            .child(hint("↵", "Choose"))
            .child(hint("⌘1–9", "Jump"))
            .child(hint("esc", "Close"));
        deferred(
            anchored().anchor(anchor).position(at).snap_to_window_with_margin(WINDOW_MARGIN).child(ui::menu_in(
                "chat-menu-in",
                ui::pop(div().id("chat-menu"))
                    .w(px(360.))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .occlude()
                    .capture_key_down(cx.listener(Self::on_menu_key))
                    // ⌘1–9 jump to a tab elsewhere; here they pick the nth row.
                    .on_action(cx.listener(|this, a: &JumpToTab, window, cx| {
                        if let Some(id) = jump_target(&this.rows(cx), a.0).map(|c| c.id.clone()) {
                            this.pick_target(id, window, cx);
                        }
                    }))
                    .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        this.menu = false;
                        cx.notify();
                        cx.emit(ChatEvent::MenuDismissed);
                    }))
                    .child(search)
                    .child(
                        div()
                            .id("chat-menu-list")
                            .max_h(list_height)
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .p(px(5.))
                            .flex()
                            .flex_col()
                            .children(items)
                            .children(empty)
                            .child(new),
                    )
                    .child(keys),
            )),
        )
        // Above the file's popover (2), which holds this menu: under it, the menu is hidden yet still takes clicks.
        .with_priority(3)
    }
}

#[cfg(test)]
mod tests {
    use super::{Choice, first_row, jump_target, matching, menu_spot, next_ready, subtitle, words};
    use gpui_kit::{Anchor, Bounds, point, px, size};

    fn choice(id: &str, provider: &str, title: &str, ready: bool) -> Choice {
        Choice { id: id.into(), provider: provider.into(), title: title.into(), note: String::new(), ready }
    }

    fn agent(p: &str) -> String {
        if p == "claude" { "Claude Code".into() } else { "Codex".into() }
    }

    fn sessions() -> Vec<Choice> {
        vec![
            choice("a", "claude", "Fix markdown glass", true),
            choice("b", "codex", "Audit sign-out paths", false),
            choice("c", "codex", "Virtualize the Explorer", true),
        ]
    }

    fn ids(rows: Vec<&Choice>) -> Vec<&str> {
        rows.into_iter().map(|c| c.id.as_str()).collect()
    }

    #[test]
    fn typing_keeps_the_sessions_whose_title_or_agent_holds_every_word() {
        let all = sessions();
        assert_eq!(ids(matching(&all, &words(""), agent)), ["a", "b", "c"]);
        assert_eq!(ids(matching(&all, &words(" EXPL "), agent)), ["c"]);
        assert_eq!(ids(matching(&all, &words("codex audit"), agent)), ["b"]);
        assert!(matching(&all, &words("zzz"), agent).is_empty());
    }

    #[test]
    fn the_highlight_starts_on_the_target_else_the_first_ready_else_new_session() {
        let all = sessions();
        let rows = matching(&all, &[], agent);
        assert_eq!(first_row(&rows, Some("c")), 2);
        assert_eq!(first_row(&rows, None), 0);
        assert_eq!(first_row(&rows[1..], Some("a")), 1);
        assert_eq!(first_row(&[], Some("a")), 0);
    }

    #[test]
    fn arrows_pass_over_sessions_that_cant_take_a_quote_and_wrap() {
        let ready = [true, false, true, true];
        assert_eq!(next_ready(&ready, 0, true), 2);
        assert_eq!(next_ready(&ready, 2, false), 0);
        assert_eq!(next_ready(&ready, 3, true), 0);
        assert_eq!(next_ready(&ready, 0, false), 3);
        assert_eq!(next_ready(&[true], 0, true), 0);
    }

    #[test]
    fn command_digits_pick_the_nth_row_only_when_it_can_take_a_quote() {
        let all = sessions();
        let rows = matching(&all, &[], agent);
        assert_eq!(jump_target(&rows, 1).map(|c| c.id.as_str()), Some("a"));
        assert!(jump_target(&rows, 2).is_none());
        assert_eq!(jump_target(&rows, 3).map(|c| c.id.as_str()), Some("c"));
        assert!(jump_target(&rows, 0).is_none());
        assert!(jump_target(&rows, 4).is_none());
        let many: Vec<Choice> = (0..12).map(|i| choice(&i.to_string(), "claude", "s", true)).collect();
        let rows = matching(&many, &[], agent);
        assert!(jump_target(&rows, 9).is_some());
        assert!(jump_target(&rows, 10).is_none());
    }

    #[test]
    fn the_menu_keeps_off_the_box_and_shrinks_to_the_room_beside_it() {
        let card = |top: f32, height: f32| Bounds { origin: point(px(200.), px(top)), size: size(px(480.), px(height)) };
        let window = size(px(1440.), px(900.));
        assert_eq!(menu_spot(card(500., 82.), window), (Anchor::BottomLeft, point(px(200.), px(494.)), px(260.)));
        assert_eq!(menu_spot(card(100., 82.), window), (Anchor::TopLeft, point(px(200.), px(188.)), px(260.)));
        assert_eq!(menu_spot(card(300., 236.), size(px(1440.), px(700.))), (Anchor::BottomLeft, point(px(200.), px(294.)), px(212.)));
    }

    #[test]
    fn a_session_without_a_note_is_subtitled_by_its_agent_alone() {
        assert_eq!(subtitle("Codex", ""), "Codex");
        assert_eq!(subtitle("Codex", "main"), "Codex · main");
    }
}
