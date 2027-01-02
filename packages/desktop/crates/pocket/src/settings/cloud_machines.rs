use super::machines::{Glyph, Item, Line, Who, chip, grid_row, more};
use super::ssh_hosts::Other;
use super::{Settings, SettingsEvent};
use crate::machines::{chosen_glyph, colour};
use crate::spaces::Space;
use crate::util::now_ms;
use agents::cloud::relay::{Dot, machine_line};
use gpui_kit::*;
use i18n::t;

fn dot_glyph(dot: Dot) -> Glyph {
    match dot {
        Dot::Live => Glyph::Done,
        Dot::Waiting => Glyph::Working,
        Dot::Off => Glyph::Needs,
    }
}

impl Settings {
    pub(super) fn cloud_machine_name<'a>(&'a self, id: &str, machine_name: &'a str) -> &'a str {
        self.store.sidebar.space_names.get(id).map_or(machine_name, String::as_str)
    }

    /// An account machine this Mac dials on the network: how it's doing, and Reconnect. When it can't be reached, the
    /// line says what to do about it.
    pub(super) fn cloud_row(&self, n: usize, cx: &mut Context<Self>) -> Other {
        let row = &self.side.cloud_hosts[n];
        let m = &row.machine;
        let line = machine_line(m, row.reach.as_ref(), row.sessions, now_ms());
        let host = m.host_id.clone();
        let reconnect = Item::new(t("Reconnect"), move |_, cx| cx.emit(SettingsEvent::ReconnectCloud(host.clone())));
        let owner = format!("cloud:{}", m.host_id);
        let index = self.side.hosts.rows.len() + 1 + n;
        let name = self.cloud_machine_name(&m.host_id, &m.name);
        let prefs = &self.store.sidebar;
        let who = Who {
            id: SharedString::from(format!("machine-cloud-{}", m.host_id)),
            icon: chosen_glyph(&m.host_id, &prefs.space_icons).unwrap_or("cloud"),
            tint: colour(&Space::Host(m.host_id.clone()), &prefs.space_colours, 0),
            name: name.to_string(),
            glyph: dot_glyph(line.dot),
            line: line.advice.unwrap_or(line.text),
        };
        let online = line.dot == Dot::Live;
        let line = Line {
            who,
            meters: self.row_meters(&m.host_id, online),
            access: vec![chip("Zoes Cloud")],
            actions: Some(more(index, owner, name, vec![reconnect, Self::appearance_item(m.host_id.clone())], self, cx)),
        };
        (grid_row(line).id(("machine-cloud", n)), Vec::new(), false)
    }
}
