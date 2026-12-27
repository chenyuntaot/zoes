use super::{Body, ChatComposer, ChatEvent, Quote};
use crate::chat::composer::{INPUT_LINE_HEIGHT, INPUT_TEXT_SIZE};
use gpui_kit::component::input::{Escape, Textarea};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

fn quoted(quote: &Quote) -> Div {
    let prose = matches!(quote.body, Body::Prose { .. });
    let label = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .text_color(TEXT_2)
        .child(icon(quote.icon(), 13., TEXT_3))
        .child(div().min_w_0().truncate().font_family(MONO).font_weight(FontWeight::MEDIUM).child(quote.label()));
    let excerpt =
        div()
            .px(px(10.))
            .py(px(6.))
            .max_h(px(61.))
            .overflow_hidden()
            .rounded(px(8.))
            .bg(FILL_1)
            .text_color(TEXT_2)
            .map(|d| {
                if prose {
                    d.text_size(px(12.5)).line_height(px(18.))
                } else {
                    d.font_family(MONO).text_size(px(11.5)).line_height(px(16.)).whitespace_nowrap()
                }
            })
            .child(quote.excerpt());
    div().px(px(14.)).pt(px(8.)).pb(px(6.)).flex().flex_col().gap(px(8.)).child(label).child(excerpt)
}

impl ChatComposer {
    pub(crate) fn ask_pill(&self, cx: &App) -> Stateful<Div> {
        let chosen = self.side.chosen();
        let label = chosen.map_or_else(|| i18n::t("Ask").to_string(), |c| i18n::tf("Ask {}", &[&self.side.agent_name(&c.provider)]));
        let keys = crate::settings::hint(&crate::actions::AddToChat, cx);
        let face = div()
            .h(px(30.))
            .pl(px(9.))
            .pr(px(11.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded(px(15.))
            .hover(|s| s.bg(FILL_3))
            .children(chosen.map(|c| provider_icon(&c.provider, 14., TEXT)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
            .children(keys.map(|k| div().text_size(px(11.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_3).child(ui::os_keys(&k))));
        div()
            .id("diff-ask")
            .p(px(3.))
            .cursor_pointer()
            .font_family(ui_font())
            .text_size(px(13.))
            .line_height(relative(1.2))
            .text_color(TEXT)
            .whitespace_nowrap()
            .child(face)
    }

    /// The box a question is typed in, without its surface. `quote` heads it where it doesn't sit by what it quotes.
    pub(crate) fn card(&self, quote: Option<&Quote>, narrow: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let chosen = self.side.chosen();
        let ready = chosen.is_some();
        // The input pads its text by 10px at the sides and 6px above and below.
        let field = div().px(px(4.)).child(Textarea::new(&self.input).appearance(false).text_size(px(INPUT_TEXT_SIZE)).line_height(px(INPUT_LINE_HEIGHT)));
        let keys = div()
            .h(px(18.))
            .px(px(5.))
            .flex()
            .items_center()
            .rounded(px(9.))
            .bg(Hsla::from(ON_TEXT).opacity(0.12))
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .child(ui::os_keys("⌘↵"));
        let add = ui::control(div().id("chat-add"))
            .h(px(30.))
            .pl(px(12.))
            .pr(px(if narrow { 12. } else { 6. }))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .rounded(px(15.))
            .bg(TEXT)
            .text_color(ON_TEXT)
            .font_weight(FontWeight::SEMIBOLD)
            .child(i18n::t("Add to input").to_string())
            .children((!narrow).then_some(keys))
            .map(|d| match ready {
                true => d
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .active(|s| s.opacity(0.8))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ChatEvent::Add))),
                false => d.opacity(0.4),
            });
        let dismiss = ui::icon_button_sized("chat-cancel", "x", 30., TEXT_3)
            .rounded(px(15.))
            .tooltip(|window, cx| Tooltip::new(i18n::t("Dismiss").to_string()).build(window, cx))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(ChatEvent::Cancel)));
        let foot = div()
            .pt(px(4.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_size(px(13.))
            .line_height(relative(1.2))
            .child(div().flex_1().min_w_0().flex().child(self.target_picker(chosen, narrow, cx)))
            .child(dismiss)
            .child(add);
        let drawn = self.card.clone();
        let follow = self.menu;
        let track = move |bounds, window: &mut Window, _: &mut App| {
            // The menu is placed by the last frame's bounds, so it needs another once the box moves.
            if drawn.replace(bounds) != bounds && follow {
                window.request_animation_frame();
            }
        };
        div()
            .relative()
            .flex()
            .flex_col()
            .pt(px(6.))
            .pb(px(8.))
            .font_family(ui_font())
            .text_color(TEXT)
            .whitespace_normal()
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.menu {
                    this.close_menu(window, cx);
                } else {
                    cx.emit(ChatEvent::Cancel);
                }
            }))
            .child(canvas(track, |_, _, _, _| {}).absolute().size_full().top_0().left_0())
            .children(quote.map(quoted))
            .child(field)
            .child(foot)
            .children(self.menu.then(|| self.agent_menu(window, cx)))
    }
}
