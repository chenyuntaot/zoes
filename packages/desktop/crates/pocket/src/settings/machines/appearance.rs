use super::sheet::{Sheet, field, sheet};
use super::{Item, popover};
use crate::desktop::Desktop;
use crate::machines::{MACHINE_COLOURS, MACHINE_ICONS, chosen_glyph, tint_text};
use crate::settings::{Settings, SettingsEvent, dropdown, focus_ring};
use crate::spaces::Space;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use i18n::t;
use theme::*;

const ICON_PICKER: &str = "machine-appearance-icon";
const COLOUR_PICKER: &str = "machine-appearance-color";

pub(in crate::settings) struct Appearance {
    id: String,
    name: Entity<InputState>,
    default_glyph: &'static str,
    glyph: Option<&'static str>,
    tint: Option<u32>,
    _enter: Subscription,
}

impl Desktop {
    pub(crate) fn open_machine_appearance(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let space = Space::on((!id.is_empty()).then_some(id));
        let default_name = space.host().map_or_else(|| t(channel::this_machine!()).to_string(), |h| self.added_name(h));
        let default_glyph = self.default_space_glyph(&space);
        let prefs = &self.store.sidebar;
        let name = prefs.space_names.get(id).cloned().unwrap_or_default();
        let glyph = chosen_glyph(id, &prefs.space_icons);
        let tint = prefs.space_colours.get(id).copied();
        self.settings.update(cx, |s, cx| {
            let default_glyph = s.side.hosts.rows.iter().find(|row| row.host.id == id).map_or(default_glyph, |row| s.ssh_default_glyph(&row.host));
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(default_name).default_value(name));
            let enter = cx.subscribe_in(&input, window, |s: &mut Settings, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) && s.menu.is_none() {
                    s.save_machine_appearance(cx);
                }
            });
            input.update(cx, |input, cx| input.focus(window, cx));
            s.machine_appearance = Some(Appearance { id: id.into(), name: input, default_glyph, glyph, tint, _enter: enter });
            cx.notify();
        });
        cx.notify();
    }
}

impl Settings {
    pub(in crate::settings) fn appearance_item(id: String) -> Item {
        Item::new("Customize machine…", move |_, cx| cx.emit(SettingsEvent::MachineAppearance(id.clone())))
    }

    pub(in crate::settings) fn close_machine_appearance(&mut self, cx: &mut Context<Self>) -> bool {
        if self.machine_appearance.take().is_none() {
            return false;
        }
        self.menu = None;
        cx.emit(SettingsEvent::FocusRoot);
        cx.notify();
        true
    }

    fn save_machine_appearance(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = &self.machine_appearance else { return };
        let id = draft.id.clone();
        let name = draft.name.read(cx).value().trim().to_string();
        let (glyph, tint) = (draft.glyph, draft.tint);
        self.write(None, cx, move |store, _| {
            let prefs = &mut store.sidebar;
            if name.is_empty() {
                prefs.space_names.remove(&id);
            } else {
                prefs.space_names.insert(id.clone(), name.clone());
            }
            if let Some(glyph) = glyph {
                prefs.space_icons.insert(id.clone(), glyph.into());
            } else {
                prefs.space_icons.remove(&id);
            }
            if let Some(tint) = tint {
                prefs.space_colours.insert(id.clone(), tint);
            } else {
                prefs.space_colours.remove(&id);
            }
        });
        self.close_machine_appearance(cx);
    }

    pub(super) fn appearance_sheet(&self, draft: &Appearance, at: (f32, f32), cx: &mut Context<Self>) -> Div {
        let name = field("Display name", &draft.name, false, self.has_focus(&draft.name, cx));
        let glyph = |value| div().size(px(16.)).flex().flex_none().items_center().justify_center().child(icon(value, 15., tint_text(draft.tint)));
        let colour =
            |value| div().size(px(14.)).rounded_full().flex_none().border_1().border_color(SEPARATOR_STRONG).when_some(value, |d, value| d.bg(rgb(value)));
        let glyph_label = draft.glyph.and_then(|picked| MACHINE_ICONS.iter().find(|(g, _)| *g == picked).map(|(_, label)| *label));
        let icons = std::iter::once((None, "Automatic", glyph(draft.default_glyph))).chain(MACHINE_ICONS.iter().map(|&(g, label)| (Some(g), label, glyph(g))));
        let icon_picker = self.appearance_picker(
            ICON_PICKER,
            "Machine icon",
            (glyph_label.unwrap_or("Automatic"), glyph(draft.glyph.unwrap_or(draft.default_glyph))),
            draft.glyph,
            icons,
            |d, value| d.glyph = value,
            cx,
        );
        let colour_label = draft.tint.map(|picked| MACHINE_COLOURS.iter().find(|(c, _)| *c == picked).map_or("Custom color", |(_, label)| *label));
        let colours = std::iter::once((None, "Default", colour(None))).chain(MACHINE_COLOURS.iter().map(|&(c, label)| (Some(c), label, colour(Some(c)))));
        let colour_picker = self.appearance_picker(
            COLOUR_PICKER,
            "Machine color",
            (colour_label.unwrap_or("Default"), colour(draft.tint)),
            draft.tint,
            colours,
            |d, value| d.tint = value,
            cx,
        );
        let cancel = ui::button("machine-appearance-cancel", ui::Variant::Secondary, None, t("Cancel"))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| _ = this.close_machine_appearance(cx)));
        let save = ui::button("machine-appearance-save", ui::Variant::Primary, None, t("Save"))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_machine_appearance(cx)));
        let sheet_data = Sheet {
            id: "machine-appearance",
            title: t("Customize machine").into(),
            body: vec![name.into_any_element(), div().flex().gap(px(12.)).child(icon_picker).child(colour_picker).into_any_element()],
            fine: t("Leave the name blank to use the default.").into(),
            buttons: vec![cancel, save],
        };
        sheet(sheet_data, |s, cx| _ = s.close_machine_appearance(cx), at, cx)
    }

    #[expect(clippy::too_many_arguments, reason = "the field and its menu each have a label and content")]
    fn appearance_picker<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        label: &'static str,
        (chosen_label, chosen_mark): (&str, Div),
        chosen: Option<T>,
        choices: impl Iterator<Item = (Option<T>, &'static str, Div)>,
        pick: fn(&mut Appearance, Option<T>),
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.menu == Some(id);
        let button = ui::button(id, ui::Variant::Secondary, None, "")
            .w_full()
            .h(px(32.))
            .gap(px(7.))
            .child(chosen_mark)
            .child(div().flex_1().min_w_0().truncate().text_left().child(t(chosen_label).to_string()))
            .child(icon("chevron-down", 12., TEXT_3));
        let button = dropdown::trigger(focus_ring(button.tab_index(0)), id, open, cx);
        let menu = open.then(|| {
            let handle = self.menu_scroll.0.borrow().base_handle.clone();
            let surface = dropdown::shuts(popover(), id, cx)
                .id(SharedString::from(format!("{id}-menu")))
                .min_w(px(188.))
                .max_h(px(310.))
                .overflow_y_scroll()
                .track_scroll(&handle)
                .on_scroll(ui::nested_scroll::inner_wheel(&handle, &self.menu_wheel, &self.reach.wheeled));
            let rows = choices.enumerate().map(|(i, (value, label, mark))| {
                dropdown::pick_row((id, i), value == chosen).child(mark).child(div().whitespace_nowrap().child(t(label))).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        if let Some(draft) = &mut this.machine_appearance {
                            pick(draft, value);
                        }
                        this.menu = None;
                        cx.notify();
                    },
                ))
            });
            ui::dropdown(36., ui::menu_in(SharedString::from(format!("{id}-menu-in")), surface.child(div().p(px(4.)).flex().flex_col().children(rows))))
        });
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(t(label)))
            .child(div().relative().child(button).children(menu))
    }
}
