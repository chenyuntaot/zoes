//! The machines the sidebar lists together: which ones it shows, and how each looks.

use crate::actions::FilterMachine;
use crate::desktop::Desktop;
use crate::desktop::chrome::Screen;
use crate::modals::new_session::machine::Machine;
use crate::spaces::{Reach, Space, arranged, order};
use crate::status::Card;
use crate::util::LOCAL_ICON;
use agents::hosts::Link;
use gpui_kit::*;
use std::collections::HashMap;
use theme::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum MachineFilter {
    #[default]
    All,
    Only(Space),
}

impl MachineFilter {
    /// The filter `saved` names: none for all machines, "" for This Mac, else a host's id.
    pub(crate) fn saved(saved: Option<&str>) -> Self {
        match saved {
            None => Self::All,
            Some("") => Self::Only(Space::Local),
            Some(id) => Self::Only(Space::Host(id.to_string())),
        }
    }

    pub(crate) fn to_saved(&self) -> Option<String> {
        match self {
            Self::All => None,
            Self::Only(space) => Some(space.host().unwrap_or_default().to_string()),
        }
    }

    pub(crate) fn admits(&self, machine: &Space) -> bool {
        match self {
            Self::All => true,
            Self::Only(only) => only == machine,
        }
    }

    /// A sandbox's keys go with This Mac, which started it.
    fn admits_key(&self, key: &str, in_sandbox: bool) -> bool {
        self.admits(&if in_sandbox { Space::Local } else { crate::spaces::space_of(key) })
    }

    /// Itself while its machine is still listed, else all machines. A host's list arrives after launch, so this is read each time and the saved choice kept until its host is really gone.
    pub(crate) fn resolve(&self, machines: &[Space]) -> Self {
        match self {
            Self::Only(space) if !machines.contains(space) => Self::All,
            other => other.clone(),
        }
    }

    /// What ⌃⌘`n` picks from `machines`: 0 is all of them, 1 the first.
    pub(crate) fn nth(machines: &[Space], n: usize) -> Option<Self> {
        match n {
            0 => Some(Self::All),
            n => machines.get(n - 1).cloned().map(Self::Only),
        }
    }
}

pub(crate) const MACHINE_ICONS: &[(&str, &str)] = &[
    ("server", "Server"),
    (LOCAL_ICON, "Laptop"),
    ("machine-monitor", "Desktop computer"),
    ("machine-mini", "Mini PC"),
    ("hard-drive", "Workstation"),
    ("cloud", "Cloud"),
    ("package", "Container"),
    ("cpu", "Single-board computer"),
    ("terminal", "Terminal"),
    ("globe", "Globe"),
    ("code", "Code"),
    ("bot", "Robot"),
    ("bolt", "Lightning"),
    ("star", "Star icon"),
];

pub(crate) const MACHINE_COLOURS: &[(u32, &str)] = &[
    (ACCENT_SWATCHES[1], "Violet"),
    (0x0ea5e9, "Sky blue"),
    (ACCENT_SWATCHES[6], "Emerald"),
    (ACCENT_SWATCHES[4], "Orange"),
    (ACCENT_SWATCHES[2], "Pink"),
    (0x6366f1, "Indigo"),
    (0x0891b2, "Cyan"),
    (ACCENT_SWATCHES[3], "Red"),
    (ACCENT_SWATCHES[5], "Amber"),
    (ACCENT_SWATCHES[0], "Blue"),
];

pub(crate) fn colour(space: &Space, saved: &HashMap<String, u32>, position: usize) -> Option<u32> {
    saved.get(space.host().unwrap_or_default()).copied().or_else(|| space.host().map(|_| ACCENT_SWATCHES[position.saturating_sub(1) % ACCENT_SWATCHES.len()]))
}

fn ssh_default_glyph(os: Option<&str>, windows: bool) -> &'static str {
    match (os, windows) {
        (Some("windows"), _) | (_, true) => "machine-monitor",
        (Some("darwin"), false) => "machine-mini",
        _ => "server",
    }
}

pub(crate) fn chosen_glyph(id: &str, saved: &HashMap<String, String>) -> Option<&'static str> {
    let glyph = saved.get(id)?;
    MACHINE_ICONS.iter().find(|(name, _)| *name == glyph.as_str()).map(|(name, _)| *name)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MachineMark {
    pub(crate) glyph: &'static str,
    pub(crate) tint: Option<u32>,
    pub(crate) name: String,
    pub(crate) offline: bool,
}

impl MachineMark {
    pub(crate) fn label(&self) -> Div {
        let text = tint_text(self.tint);
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(4.))
            .text_size(px(ui::SIDEBAR_META_TEXT))
            .line_height(px(15.))
            .font_weight(FontWeight::NORMAL)
            .text_color(text)
            .child(div().flex_none().flex().child(icon(self.glyph, 11., text)))
            .child(div().min_w_0().truncate().child(self.name.clone()))
    }
}

/// Keep the chosen hue legible on both light and dark sidebar backgrounds.
pub(crate) fn tint_text(tint: Option<u32>) -> Hsla {
    tint.map_or_else(
        || TEXT_2.into(),
        |rgb_value| {
            let mut color = Hsla::from(rgb(rgb_value));
            color.l = if is_dark() { color.l.max(0.68) } else { color.l.min(0.38) };
            color
        },
    )
}

pub(crate) fn tile(glyph: &str, tint: Option<u32>, size: f32) -> Div {
    let tile = div().size(px(size)).flex().flex_none().items_center().justify_center().rounded(px(size * 0.28));
    match tint {
        Some(c) => tile.bg(rgb(c)).child(icon(glyph, size * 0.6, WHITE)),
        None => tile.bg(FILL_4).child(icon(glyph, size * 0.6, TEXT_2)),
    }
}

#[derive(Default)]
pub(crate) struct Machines {
    saved: MachineFilter,
    shown: MachineFilter,
}

impl Machines {
    pub(crate) fn new(saved: Option<&str>) -> Self {
        let saved = MachineFilter::saved(saved);
        Self { shown: saved.clone(), saved }
    }
}

impl Desktop {
    pub(crate) fn machine_order(&self) -> Vec<Space> {
        let cloud = self.fleet.cloud.plan.rows();
        let ids = self
            .fleet
            .hosts
            .list
            .iter()
            .filter(|h| h.sandbox.is_none())
            .map(|h| h.id.as_str())
            .chain(cloud.iter().filter(|r| r.via == agents::direct::Via::Direct).map(|r| r.machine.host_id.as_str()));
        order(arranged(ids, &self.store.host_order))
    }

    /// Applies the saved filter to the machines listed now; called each frame, as a host's list arrives after launch.
    pub(crate) fn sync_machines(&mut self) {
        self.aside.machines.shown = self.aside.machines.saved.resolve(&self.machine_order());
    }

    pub(crate) fn refresh_merges(&mut self, cx: &mut Context<Self>) {
        let joins = self.sandbox_copies();
        if self.aside.merges.refresh(&mut self.store, &joins) {
            self.save_soon(cx);
        }
    }

    pub(crate) fn machine_filter(&self) -> MachineFilter {
        self.aside.machines.shown.clone()
    }

    /// Whether the sidebar's filter shows what is at `key`.
    pub(crate) fn admits_key(&self, key: &str) -> bool {
        self.aside.machines.shown.admits_key(key, hosts::split(key).0.is_some_and(|h| self.is_sandbox(h)))
    }

    pub(crate) fn filtered_machine(&self) -> Space {
        match self.machine_filter() {
            MachineFilter::Only(space) => space,
            MachineFilter::All => Space::Local,
        }
    }

    pub(crate) fn set_machine_filter(&mut self, filter: MachineFilter, cx: &mut Context<Self>) {
        if self.aside.machines.saved == filter {
            return;
        }
        self.store.sidebar.machine = filter.to_saved();
        self.aside.machines.shown = filter.clone();
        self.aside.machines.saved = filter;
        self.save_soon(cx);
        cx.notify();
    }

    pub(crate) fn follow_filter(&mut self, project: &str, cx: &mut Context<Self>) {
        if !self.admits_key(project) {
            self.set_machine_filter(MachineFilter::All, cx);
        }
    }

    pub(crate) fn show_machine(&mut self, space: Space, cx: &mut Context<Self>) {
        self.set_machine_filter(MachineFilter::Only(space), cx);
        if self.screen == Screen::Settings {
            self.screen = Screen::Sessions;
        }
        cx.notify();
    }

    pub(crate) fn filter_machine_nth(&mut self, a: &FilterMachine, _: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            return;
        }
        if let Some(filter) = MachineFilter::nth(&self.machine_order(), a.0) {
            self.set_machine_filter(filter, cx);
        }
    }

    pub(crate) fn space_colour(&self, space: &Space) -> Option<u32> {
        colour(space, &self.store.sidebar.space_colours, space.host().and_then(|id| self.fleet.hosts.list.iter().position(|h| h.id == id)).map_or(0, |i| i + 1))
    }

    pub(crate) fn space_glyph(&self, space: &Space) -> &'static str {
        chosen_glyph(space.host().unwrap_or_default(), &self.store.sidebar.space_icons).unwrap_or_else(|| self.default_space_glyph(space))
    }

    pub(crate) fn default_space_glyph(&self, space: &Space) -> &'static str {
        match space.host() {
            None => LOCAL_ICON,
            Some(id) if self.fleet.cloud.plan.direct(id).is_some() || self.is_sandbox(id) => "cloud",
            Some(id) => {
                let hosts = &self.fleet.hosts;
                let windows = hosts.list.iter().any(|host| host.id == id && host.windows);
                ssh_default_glyph(hosts.operating_system(id), windows)
            }
        }
    }

    pub(crate) fn machine_mark(&self, project: &str) -> MachineMark {
        let space = Space::on(hosts::host_of(project));
        MachineMark { glyph: self.space_glyph(&space), tint: self.space_colour(&space), name: self.space_name(&space), offline: self.space_offline(&space) }
    }

    /// A row can group several sessions. Show a machine only when all run on it.
    pub(crate) fn session_machine(&self, cards: &[Card]) -> Option<MachineMark> {
        common_session_machine(cards.iter().map(|c| c.cwd.as_str())).map(|cwd| self.machine_mark(cwd))
    }

    pub(crate) fn machine_hover_mark(&self, project: &str) -> MachineMark {
        let mut mark = self.machine_mark(project);
        if hosts::host_of(project).is_some_and(|host| self.is_sandbox(host) && self.fleet.hosts.links.get(host) == Some(&Link::Asleep)) {
            mark.glyph = "moon";
        }
        mark
    }

    pub(crate) fn add_host_from_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.show_hosts(window, cx);
        self.open_add_host(None, window, cx);
    }

    pub(crate) fn space_offline(&self, space: &Space) -> bool {
        self.space_reach(space) != Reach::Online
    }
}

impl Desktop {
    pub(crate) fn starts_as_chat(&self, project: &str, provider: &str) -> bool {
        session_chat(self.store.agents.starts_as_chat(provider), hosts::split(project).0.is_some_and(|id| self.fleet.cloud.plan.direct(id).is_some()))
    }

    pub(crate) fn attachment_error(&self, host: &str) -> String {
        attachment_error(&self.host_name(host), self.fleet.cloud.plan.direct(host).is_some())
    }

    pub(crate) fn composer_machines(&self, repo: Option<&str>) -> Vec<Machine> {
        self.machine_order().iter().map(|s| self.composer_machine(s.host(), repo)).collect()
    }

    pub(crate) fn machine_reach(&self, host: Option<&str>) -> Reach {
        self.space_reach(&Space::on(host))
    }

    /// Whether `host`, or this machine, runs Windows, for the install command it is shown.
    pub(crate) fn machine_windows(&self, host: Option<&str>) -> bool {
        let Some(id) = host else { return cfg!(windows) };
        match self.fleet.cloud.plan.direct(id) {
            Some((machine, _)) => machine.os.as_deref().is_some_and(|os| os.starts_with("Windows")),
            None => hosts::remote::connected(id).is_some_and(|client| client.windows()),
        }
    }

    pub(crate) fn composer_machine(&self, host: Option<&str>, repo: Option<&str>) -> Machine {
        let space = Space::on(host);
        let has = repo.is_none_or(|p| hosts::split(p).0 == host || project::start::checkout(self.aside.merges.checkouts(p), host).is_some());
        let remote =
            repo.is_none_or(|p| self.store.origins.contains_key(p) || self.aside.merges.checkouts(p).iter().any(|c| self.store.origins.contains_key(c)));
        let reach = self.space_reach(&space);
        Machine {
            id: host.unwrap_or_default().into(),
            glyph: self.space_glyph(&space),
            tint: self.space_colour(&space),
            name: self.space_name(&space),
            reach,
            enabled: reach == Reach::Online && (has || remote),
            direct: host.is_some_and(|id| self.fleet.cloud.plan.direct(id).is_some()),
        }
    }
}

fn common_session_machine<'a>(mut paths: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let first = paths.next()?;
    let host = hosts::host_of(first);
    paths.all(|path| hosts::host_of(path) == host).then_some(first)
}

fn session_chat(preferred: bool, direct: bool) -> bool {
    preferred || direct
}

fn attachment_error(name: &str, direct: bool) -> String {
    if direct { "Attachments can't be sent to Zoes Cloud machines yet".into() } else { format!("{name} isn't connected") }
}

#[cfg(test)]
mod tests {
    use super::{
        MACHINE_COLOURS, MACHINE_ICONS, MachineFilter, attachment_error, chosen_glyph, colour, common_session_machine, session_chat, ssh_default_glyph,
    };
    use crate::spaces::{Space, order};
    use std::collections::HashMap;
    use theme::*;

    fn host(id: &str) -> Space {
        Space::Host(id.into())
    }

    #[test]
    fn a_row_does_not_assign_a_shared_project_to_the_wrong_machine() {
        let local = "/code/app";
        let remote = "//build/code/app";
        assert_eq!(common_session_machine([local].into_iter()), Some(local));
        assert_eq!(common_session_machine([remote, "//build/code/app-fix"].into_iter()), Some(remote));
        assert_eq!(common_session_machine([local, remote].into_iter()), None);
        assert_eq!(common_session_machine([].into_iter()), None);
    }

    #[test]
    fn machine_appearance_options_have_chinese_and_korean_labels() {
        let fields = [
            "Customize machine",
            "Customize machine…",
            "Display name",
            "Machine icon",
            "Machine color",
            "Custom color",
            "Automatic",
            "Default",
            "Leave the name blank to use the default.",
        ];
        let labels = fields.into_iter().chain(MACHINE_ICONS.iter().map(|&(_, label)| label)).chain(MACHINE_COLOURS.iter().map(|&(_, label)| label));
        for label in labels {
            for locale in [i18n::Locale::ChineseSimplified, i18n::Locale::Korean] {
                assert_ne!(i18n::translate(locale, label), label, "{locale:?}: {label}");
            }
        }
    }

    #[test]
    fn a_direct_machine_always_starts_as_chat_and_other_machines_keep_the_preference() {
        assert!(!session_chat(false, false));
        assert!(session_chat(true, false));
        assert!(session_chat(true, true));
        assert!(session_chat(false, true));
    }

    #[test]
    fn a_direct_machine_names_the_attachment_limit_instead_of_a_connection_failure() {
        assert_eq!(attachment_error("Devbox", false), "Devbox isn't connected");
        assert_eq!(attachment_error("Cloudbox", true), "Attachments can't be sent to Zoes Cloud machines yet");
    }

    #[test]
    fn a_saved_filter_names_all_machines_this_mac_or_a_host() {
        let saved = [None, Some(""), Some("devbox")].map(MachineFilter::saved);
        assert_eq!(saved, [MachineFilter::All, MachineFilter::Only(Space::Local), MachineFilter::Only(host("devbox"))]);
        assert_eq!(saved.map(|f| f.to_saved()), [None, Some(String::new()), Some("devbox".to_string())]);
    }

    #[test]
    fn a_filter_admits_what_is_on_its_machine_and_all_admits_everything() {
        let (mac, devbox) = (MachineFilter::Only(Space::Local), MachineFilter::Only(host("devbox")));
        assert_eq!([mac.admits_key("/me/app", false), mac.admits_key("//devbox/app", false)], [true, false]);
        assert_eq!([devbox.admits_key("/me/app", false), devbox.admits_key("//devbox/app", false)], [false, true]);
        assert!(MachineFilter::All.admits_key("//zoes/app", false));
        assert_eq!([mac.admits_key("//box/app", true), devbox.admits_key("//box/app", true)], [true, false], "a sandbox goes with this Mac");
    }

    #[test]
    fn a_filter_on_a_host_no_longer_listed_falls_back_to_all_and_one_not_yet_listed_comes_back() {
        let listed = order(["devbox"]);
        assert_eq!(MachineFilter::Only(host("gone")).resolve(&listed), MachineFilter::All);
        assert_eq!(MachineFilter::Only(host("devbox")).resolve(&listed), MachineFilter::Only(host("devbox")));
        assert_eq!(MachineFilter::Only(host("devbox")).resolve(&order([])), MachineFilter::All);
        assert_eq!(MachineFilter::Only(host("devbox")).resolve(&listed), MachineFilter::Only(host("devbox")));
    }

    #[test]
    fn ctrl_cmd_0_picks_all_machines_1_this_mac_and_a_number_past_the_last_nothing() {
        let machines = order(["devbox", "build"]);
        assert_eq!(MachineFilter::nth(&machines, 0), Some(MachineFilter::All));
        assert_eq!(MachineFilter::nth(&machines, 1), Some(MachineFilter::Only(Space::Local)));
        assert_eq!(MachineFilter::nth(&machines, 3), Some(MachineFilter::Only(host("build"))));
        assert_eq!(MachineFilter::nth(&machines, 4), None);
    }

    #[test]
    fn machines_take_their_saved_colours_and_hosts_default_to_the_palette_by_position() {
        let saved: HashMap<String, u32> = [("build".to_string(), 0x123456)].into();
        assert_eq!(colour(&host("build"), &saved, 2), Some(0x123456));
        assert_eq!(colour(&host("devbox"), &saved, 1), Some(ACCENT_SWATCHES[0]));
        assert_eq!(colour(&host("tenth"), &saved, ACCENT_SWATCHES.len() + 1), Some(ACCENT_SWATCHES[0]));
        assert_eq!(colour(&Space::Local, &saved, 0), None);
        assert_eq!(colour(&Space::Local, &[(String::new(), 0x234567)].into(), 0), Some(0x234567));
    }

    #[test]
    fn an_automatic_ssh_icon_uses_the_os_from_the_connection() {
        assert_eq!(ssh_default_glyph(Some("darwin"), false), "machine-mini");
        assert_eq!(ssh_default_glyph(Some("windows"), false), "machine-monitor");
        assert_eq!(ssh_default_glyph(None, true), "machine-monitor");
        assert_eq!(ssh_default_glyph(Some("linux"), false), "server");
        assert_eq!(ssh_default_glyph(None, false), "server");
    }

    #[test]
    fn a_machine_uses_its_saved_icon_when_it_is_available() {
        let saved = [(String::new(), "laptop".to_string()), ("build".to_string(), "cloud".to_string()), ("old".to_string(), "rocket".to_string())].into();
        assert_eq!(chosen_glyph("", &saved), Some("laptop"));
        assert_eq!(chosen_glyph("build", &saved), Some("cloud"));
        assert_eq!(chosen_glyph("devbox", &saved), None);
        assert_eq!(chosen_glyph("old", &saved), None);
    }
}
