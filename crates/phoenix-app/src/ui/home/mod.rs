pub use phoenix_home_ui::add_friend;
pub mod data;
mod home_host;
pub mod friends;
pub mod nitro;
pub mod requests;
pub mod topic;

use phoenix_chat_ui::history::HistoryHost as _;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div};

use crate::{
    app::PhoenixApp,
    backend::BackendError,
    model::Id,
    ui::home::data::{HomeView, NavEvent, NavReply, NavRequest, Overlay},
};

pub fn main_pane(app: &mut PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let page = page_content(app, window, cx);
    if crate::theme::frame_borders() {
        return div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .border_l_1()
            .border_color(crate::theme::c(crate::theme::tok(crate::theme::generated::idx::BORDER_SUBTLE)))
            .child(page)
            .into_any_element();
    }
    page
}

fn framed_top(page: AnyElement) -> AnyElement {
    div()
        .size_full()
        .min_w_0()
        .flex()
        .flex_col()
        .border_t(crate::theme::z(phoenix_ui_kit::viewport::hairline_css()))
        .border_color(crate::theme::c(crate::theme::tok(crate::theme::generated::idx::APP_FRAME_BORDER)))
        .child(page)
        .into_any_element()
}

fn page_content(app: &mut PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) -> AnyElement {
    if let Some(call) = crate::ui::call_view::render(app, window, cx) {
        return call;
    }
    if crate::ui::discovery::current().is_some() {
        return framed_top(crate::ui::discovery::page(app, window, cx));
    }
    if let Some(page) = crate::ui::guide::render(app, cx) {
        return page;
    }
    if let Some(page) = crate::ui::community::render(app, window, cx) {
        return page;
    }
    if app.sel.channel.is_none() && app.sel.guild.is_some_and(crate::ui::join_flow::is_lurking) {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(crate::theme::z(16.))
            .child(crate::t!("join_flow.preview_no_channels"))
            .into_any_element();
    }
    if app.sel.guild.is_none() && app.nav.home == HomeView::Shop {
        return framed_top(crate::ui::shop_page::render(app, window, cx));
    }
    if app.sel.guild.is_none() && app.nav.home == HomeView::Quests {
        return framed_top(crate::ui::quests_page::render(app, window, cx));
    }
    if app.sel.guild.is_none() && app.nav.home == HomeView::Nitro {
        return framed_top(nitro::render(app, window, cx));
    }
    if app.side.favorites_view && app.sel.channel.is_none() {
        return crate::ui::favorites::empty_page(cx);
    }
    if app.sel.guild.is_none() && app.nav.home != HomeView::Dm {
        friends::render(app, window, cx).into_any_element()
    } else {
        crate::ui::chat::render(app, window, cx, false).into_any_element()
    }
}

pub fn overlay(app: &mut PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    if let Some(form) = crate::ui::member_application::render(app, window, cx) {
        return Some(form);
    }
    if let Some(screen) = crate::ui::join_flow::render_screen(app, cx) {
        return Some(screen);
    }
    app.prepare_invite_dialog(window, cx);
    let ov = app.nav.overlay.clone()?;
    let above_modal = matches!(ov, Overlay::InviteLink(_)) && crate::actions::with_modal(|m| m.is_some());
    let el = match ov {
        Overlay::Topic(ch) => topic::render(app, ch, cx),
        other => crate::ui::invite::render(app, &other, window, cx),
    };
    Some(if above_modal { crate::media::lru::deferred(el).with_priority(26).into_any_element() } else { el })
}

impl PhoenixApp {
    pub fn on_nav_event(&mut self, ev: NavEvent, _cx: &mut Context<Self>) {
        let threads_changed = match &ev {
            NavEvent::Snapshot { .. } | NavEvent::ThreadUpsert(_) | NavEvent::ThreadDelete(_) => true,
            NavEvent::ThreadActive(t) => self.sel.channel == Some(t.id),
            _ => false,
        };
        let extras = matches!(ev, NavEvent::Extras(_) | NavEvent::Snapshot { .. });
        self.nav.apply(ev);
        if threads_changed || extras {
            self.rebuild_sidebar();
        }
    }

    pub fn refresh_relationships(&mut self, cx: &mut Context<Self>) {
        self.fetch_relationships(true, cx);
    }

    fn fetch_relationships(&mut self, retry: bool, cx: &mut Context<Self>) {
        let account = self.me.id;
        let revision = self.nav.relationship_revision;
        self.nav_request(NavRequest::FetchRelationships, cx, move |app, reply, cx| {
            if app.me.id != account || app.screen != crate::app::Screen::Main {
                return;
            }
            if let Ok(NavReply::Relationships { records, users }) = reply {
                if app.nav.relationship_revision == revision {
                    for user in users {
                        app.users.entry(user.id).or_insert(user);
                    }
                    app.nav.replace_relationships(records);
                } else if retry {
                    app.fetch_relationships(false, cx);
                }
            }
        });
    }

    pub fn nav_after_ready(&mut self) {
        if self.nav.prefs_loaded {
            return;
        }
        self.nav.prefs_loaded = true;
        phoenix_home_ui::nav::apply_prefs(crate::ui::home::data::load_prefs(), &mut self.sel, &mut self.side, &mut self.nav, crate::ui::switcher::HISTORY);
    }

    pub fn nav_channel_selected(&mut self, guild: Option<Id>) {
        self.nav.channel_selected(guild);
        self.save_nav_prefs();
    }

    pub fn save_nav_prefs(&self) {
        let prefs = phoenix_home_ui::nav::collect_prefs(&self.sel, &self.side, &self.nav, |g| self.guilds.iter().any(|x| x.id == g));
        crate::ui::home::data::store_prefs(&prefs);
    }

    pub fn toggle_category_saved(&mut self, id: Id, cx: &mut Context<Self>) {
        self.toggle_category(id, cx);
        if self.side.favorites_view {
            crate::ui::favorites::sync_collapsed(self, id, cx);
        }
        self.save_nav_prefs();
    }

    pub fn open_home_view(&mut self, view: HomeView, cx: &mut Context<Self>) {
        if self.sel.guild.is_some() {
            self.select_guild(None, cx);
        }
        self.remember_chat_position();
        if view == HomeView::Shop {
            phoenix_shop_ui::game_shop::close_game_shop();
        }
        self.nav.home = view;
        self.chat.create_thread = None;
        self.sel.channel = None;
        self.sel.last_channel.remove(&None);
        self.save_nav_prefs();
        cx.notify();
    }

    pub fn select_thread(&mut self, id: Id, cx: &mut Context<Self>) {
        self.refuse_trap_in_agent_session(id);
        if let Some(t) = self.nav.find_thread(id).cloned() {
            self.channels.entry(id).or_insert(t);
            self.select_channel(id, cx);
        }
    }

    pub fn toggle_folder(&mut self, folder: u64, cx: &mut Context<Self>) {
        self.nav.toggle_folder(folder);
        self.save_nav_prefs();
        cx.notify();
    }

    pub fn nav_request(
        &mut self,
        req: NavRequest,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<NavReply, BackendError>, &mut Context<Self>) + 'static,
    ) {
        let fut = self.backend.nav(req);
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| {
                done(this, res, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_dm_with(&mut self, user: Id, cx: &mut Context<Self>) {
        if let Some(existing) = self
            .dms
            .iter()
            .copied()
            .find(|d| self.channels.get(d).is_some_and(|c| c.voice_users.first() == Some(&user) && self.nav.extras.get(d).is_none_or(|e| !e.is_group_dm())))
        {
            self.select_channel(existing, cx);
            return;
        }
        self.nav_request(NavRequest::OpenDm(user), cx, |this, res, cx| {
            if let Ok(NavReply::Channel(ch)) = res {
                let id = ch.id;
                this.channels.entry(id).or_insert(ch);
                if !this.dms.contains(&id) {
                    this.place_dm(id);
                }
                this.rebuild_sidebar();
                this.select_channel(id, cx);
            }
        });
    }

    pub fn place_dm(&mut self, id: Id) {
        let backend = &self.backend;
        phoenix_home_ui::nav::place_dm(&mut self.dms, id, |d| backend.channel_last_message(d).unwrap_or(d).0);
    }

    pub fn close_dm(&mut self, id: Id, cx: &mut Context<Self>) {
        if phoenix_modals_ui::forward::ForwardHost::is_group_dm(self, id) {
            self.confirm_leave_group(id, cx);
        } else {
            self.remove_dm(id, cx);
        }
    }

    fn confirm_leave_group(&mut self, id: Id, cx: &mut Context<Self>) {
        use phoenix_modals_ui::form::FormHost as _;
        let name = self.channels.get(&id).map(|c| c.name.to_string()).unwrap_or_default();
        let form = crate::ui::modals::Form::confirm(
            crate::t!("gdm.leave_title", name = name.clone()),
            crate::t!("gdm.leave_body", name = name),
            crate::t!("menu.leave_group"),
            true,
            std::rc::Rc::new(move |a: &mut Self, _, _, cx| a.remove_dm(id, cx)),
        );
        Self::open_form(form, None);
        cx.notify();
    }

    fn remove_dm(&mut self, id: Id, cx: &mut Context<Self>) {
        self.dms.retain(|d| *d != id);
        if self.sel.channel == Some(id) {
            self.open_home_view(HomeView::Friends, cx);
        }
        self.rebuild_sidebar();
        self.nav_request(NavRequest::CloseDm(id), cx, |_, _, _| {});
    }

    pub fn show_overlay(&mut self, ov: Overlay, cx: &mut Context<Self>) {
        self.nav.open_overlay(ov);
        cx.notify();
    }

    pub fn close_overlay(&mut self, cx: &mut Context<Self>) {
        self.nav.clear_overlay();
        cx.notify();
    }

    pub fn stub(&mut self, what: &str, cx: &mut Context<Self>) {
        self.show_overlay(Overlay::Stub(SharedString::from(what.to_owned())), cx);
    }
}

#[cfg(test)]
mod tests {
    use phoenix_modals_ui::form::FormHost as _;

    use crate::{app::PhoenixApp, backend::Backend as _};

    #[gpui::test]
    fn leaving_a_group_dm_asks_first(cx: &mut gpui::TestAppContext) {
        let mock = crate::mock::MockBackend::synchronous();
        let ready = futures::executor::block_on(mock.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let backend: std::sync::Arc<dyn crate::backend::Backend> = std::sync::Arc::new(mock);
        let (app, vcx) = cx.add_window_view(move |w, cx| PhoenixApp::new(backend, w, cx));
        app.update(vcx, |app, cx| {
            app.apply_ready(ready, cx);
            let (group, direct) = (app.dms[0], app.dms[1]);
            app.nav.extras.entry(group).or_default().recipients = 3;
            app.nav.extras.entry(direct).or_default().recipients = 1;
            app.nav.extras.entry(direct).or_default().group_icon = None;

            app.close_dm(direct, cx);
            assert!(!app.dms.contains(&direct));
            assert!(PhoenixApp::take_form().is_none());

            app.close_dm(group, cx);
            assert!(app.dms.contains(&group), "the group is left only after the confirmation");
            let form = PhoenixApp::take_form().expect("a confirmation");
            assert!(form.danger);
            (form.on_submit)(app, Vec::new(), None, cx);
            assert!(!app.dms.contains(&group));

            let alone = app.dms[1];
            let extra = app.nav.extras.entry(alone).or_default();
            (extra.recipients, extra.group_icon, extra.owner) = (1, None, Some(crate::model::Id(2)));
            assert!(phoenix_profile_ui::dm_panel::DmPanelHost::group_dm(app, alone), "header and panel treat it as a group");
            app.close_dm(alone, cx);
            assert!(app.dms.contains(&alone), "a group reduced to one other member is left only after the confirmation");
            assert!(PhoenixApp::take_form().is_some());
        });
    }
}
