use gpui::Context;

pub use phoenix_modals_ui::gdm_cleanup::*;

use crate::{
    actions::{ActionRequest, open_modal, with_modal},
    app::PhoenixApp,
    model::Id,
    ui::modals::Modal,
};

fn with_state(f: impl FnOnce(&mut Cleanup)) {
    with_modal(|m| {
        if let Some(Modal::GdmCleanup(s)) = m {
            f(s);
        }
    });
}

impl GdmCleanupHost for PhoenixApp {
    fn with_gdm_cleanup(f: &mut dyn FnMut(&mut Cleanup)) {
        with_state(f);
    }

    fn group_member_count(&self, channel: Id) -> usize {
        self.nav.extras.get(&channel).map_or(1, |e| e.recipients + 1)
    }

    fn leave_inactive_groups(&mut self, order: &[(Id, i64)], cx: &mut Context<Self>) {
        PhoenixApp::leave_inactive_groups(self, order, cx);
    }
}

impl PhoenixApp {
    pub fn open_gdm_cleanup(&mut self, cx: &mut Context<Self>) {
        let groups: Vec<(Id, i64)> = self
            .dms
            .iter()
            .filter(|ch| self.nav.extras.get(ch).is_some_and(|e| e.is_group_dm()))
            .map(|ch| (*ch, snowflake_ms(self.backend.channel_last_message(*ch).unwrap_or(*ch).0)))
            .collect();
        let items = inactive(&groups, chrono::Utc::now().timestamp_millis());
        let selected = items.iter().take(MAX_SELECTED).map(|(c, _)| *c).collect();
        open_modal(Modal::GdmCleanup(Cleanup { items, selected, newest: false, sort_menu: None, leaving: false }), None);
        cx.notify();
    }

    fn leave_inactive_groups(&mut self, order: &[(Id, i64)], cx: &mut Context<Self>) {
        let mut call = None;
        let mut n = 0;
        with_state(|s| {
            if s.leaving || s.selected.is_empty() {
                return;
            }
            s.leaving = true;
            n = s.selected.len();
            call = Some(leave_call(&s.selected, order));
        });
        let Some(call) = call else { return };
        self.action(ActionRequest::Admin(call), cx, move |a, r, cx| {
            match r {
                Ok(_) => {
                    crate::actions::close_modal();
                    let text = if n == 1 { crate::t!("gdm.cleanup.left_one", n = n) } else { crate::t!("gdm.cleanup.left_n", n = n) };
                    a.parity_toast(text, cx);
                }
                Err(e) => {
                    with_state(|s| s.leaving = false);
                    a.parity_toast(e.0, cx);
                }
            }
            cx.notify();
        });
    }
}
