use gpui::{Context, SharedString};

use crate::app::PhoenixApp;
pub use phoenix_settings_ui::account_view::{mask_email, mask_phone, owns_team, reveal_button, sessions, standing_rows, value, value_chevron};
pub use phoenix_settings_ui::widgets::{bold_desc, bracket_runs, linked_desc};
pub use phoenix_backend::types::account::{AccountInfo, set_from_user, info, set_activity_restricted, activity_restricted, set_dm_restricted, dm_restricted, set_connections, connections};

type Cx<'a> = Context<'a, PhoenixApp>;

pub use phoenix_settings_ui::nested::{account_standing as standing, fetch_sessions};

impl phoenix_settings_ui::nested::NestedHost for PhoenixApp {
    fn nested_toast(&mut self, msg: SharedString, cx: &mut Cx) {
        self.parity_toast(msg, cx);
    }
    fn open_mfa_flow(&mut self, flow: phoenix_settings_ui::nested::MfaFlow, window: &mut gpui::Window, cx: &mut Cx) {
        use crate::ui::modals::account_edit::{Confirm, Flow};
        use phoenix_settings_ui::nested::MfaFlow;
        let flow = match flow {
            MfaFlow::RemoveTotp => Flow::RemoveTotp,
            MfaFlow::DisableSms => Flow::Confirm(Confirm::DisableSms),
            MfaFlow::BackupCodes => Flow::Confirm(Confirm::BackupCodes),
        };
        self.open_account_edit(flow, window, cx);
    }
    fn security_key_menu_opened(id: &str) -> bool {
        matches!(crate::ui::extra_menus::opened(), Some(crate::ui::extra_menus::Target::SecurityKey { id: open, .. }) if open == id)
    }
    fn open_security_key_menu(id: String, name: SharedString, last: bool, at: gpui::Point<gpui::Pixels>, window: &mut gpui::Window) {
        crate::ui::extra_menus::open(crate::ui::extra_menus::Target::SecurityKey { id, name, last }, at, window)
    }
}

pub fn removal_flow(owns_server: bool, delete: bool) -> Option<crate::ui::modals::account_edit::Flow> {
    use crate::ui::modals::account_edit::{Confirm, Flow};
    (!owns_server).then_some(Flow::Confirm(if delete { Confirm::DeleteAccount } else { Confirm::DisableAccount }))
}

fn removal_alert(title: SharedString, body: SharedString, window: &mut gpui::Window) {
    crate::actions::open_modal(
        crate::ui::modals::Modal::Form(crate::ui::modals::Form {
            title,
            subtitle: Some(body),
            fields: Vec::new(),
            choices: Vec::new(),
            choice: None,
            check: None,
            submit: crate::t!("common.okay"),
            danger: false,
            on_submit: std::rc::Rc::new(|_, _, _, _| {}),
            preview: None,
            width: 440.,
        }),
        Some(window),
    );
}

pub(super) fn start_removal(a: &mut PhoenixApp, delete: bool, window: &mut gpui::Window, cx: &mut Cx) {
    let me = a.me.id;
    let fut = a.backend.teams();
    cx.spawn_in(window, async move |this, cx| {
        let teams = fut.await.unwrap_or(serde_json::Value::Null);
        let _ = this.update_in(cx, |a, window, cx| {
            if owns_team(&teams, me.0) {
                removal_alert(crate::t!("acct.owns_teams_title"), crate::t!("acct.owns_teams_body"), window);
            } else {
                let owns = a.guilds.iter().any(|g| g.owner == Some(me));
                match removal_flow(owns, delete) {
                    Some(flow) => a.open_account_edit(flow, window, cx),
                    None => removal_alert(crate::t!("acct.owns_servers_title"), crate::t!("acct.owns_servers_body"), window),
                }
            }
            cx.notify();
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    #[test]
    fn removal_follows_the_client() {
        use crate::ui::modals::account_edit::{Confirm, Flow};
        assert_eq!(super::removal_flow(true, true), None);
        assert_eq!(super::removal_flow(false, false), Some(Flow::Confirm(Confirm::DisableAccount)));
        assert_eq!(super::removal_flow(false, true), Some(Flow::Confirm(Confirm::DeleteAccount)));
    }
}

#[cfg(test)]
mod family_tests {
    use phoenix_backend::backend::Backend as _;
    use phoenix_mock::MockBackend;
    use phoenix_settings_ui::nested::Family;

    #[test]
    fn the_simulated_teen_is_counted_and_named_and_a_failure_shows_no_count() {
        let links = futures::executor::block_on(MockBackend::synchronous().family_links()).unwrap().unwrap();
        let view = Family::Ready(links).view();
        assert_eq!(view.title, Some(crate::t!("settings.family.connected", count = 1, max = 8)));
        assert_eq!(view.lines, ["Sam Demo"]);
        let view = Family::Failed.view();
        assert!(view.retry);
        assert_eq!(view.title, None);
        assert!(view.lines.iter().all(|line| !line.contains('0') && !line.starts_with("settings.")));
    }
}
