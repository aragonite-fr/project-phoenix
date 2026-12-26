use super::*;

impl PhoenixApp {
    pub fn submit_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.login_with_undelete(false, window, cx)
    }

    pub fn restore_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.login_with_undelete(true, window, cx)
    }

    pub fn return_to_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.login.account = None;
        self.login.email.update(cx, |s, cx| s.set_value("", window, cx));
        self.login.password.update(cx, |s, cx| s.set_value("", window, cx));
        self.login.error = None;
        cx.notify();
    }

    pub(crate) fn login_with_undelete(&mut self, undelete: bool, _window: &mut Window, cx: &mut Context<Self>) {
        if self.login.busy {
            return;
        }
        if self.login.mfa_step && !self.login.with_token {
            return crate::auth::submit_mfa(self, cx);
        }
        if self.login.with_token && self.login.token.read(cx).value().trim().is_empty() {
            self.login.error = Some(crate::t!("login.required"));
            cx.notify();
            return;
        }
        let creds = if self.login.with_token {
            Credentials::Token(self.login.token.read(cx).value().to_string())
        } else {
            Credentials::Password {
                login: self.login.email.read(cx).value().to_string(),
                password: self.login.password.read(cx).value().to_string(),
                undelete,
            }
        };
        self.login.busy = true;
        self.login.error = None;
        cx.notify();
        let fut = self.backend.login(creds);
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| {
                this.login.busy = false;
                match res {
                    Ok(ready) => {
                        this.login.mfa_step = false;
                        this.login.account = None;
                        this.apply_ready(ready, cx)
                    }
                    Err(_) if this.backend.needs_mfa() => {
                        this.login.account = None;
                        crate::auth::start_mfa(this, cx)
                    }
                    Err(e) => match e.account_status() {
                        Some(status) => {
                            if status == crate::backend::AccountStatus::Suspended && this.login_ui.adding {
                                crate::actions::close_modal();
                                crate::ui::modals::add_account::end(this);
                            }
                            let entering = this.login.account != Some(status);
                            this.login.account = Some(status);
                            crate::auth::retry_qr(this, cx);
                            if entering {
                                crate::auth::gate::enter(this, status, cx)
                            }
                        }
                        None => {
                            this.login.account = None;
                            this.login.error = Some(e.user_message().to_owned().into())
                        }
                    },
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn clear_session(&mut self) {
        self.clips.stop();
        self.users.clear();
        self.guilds.clear();
        self.channels.clear();
        self.guild_channels.clear();
        self.dms.clear();
        self.roles.clear();
        crate::app::members::roles_changed();
        self.members.clear();
        self.people.clear();
        self.presences.clear();
        self.messages.clear();
        self.sel.guild = None;
        self.chat.create_thread = None;
        self.sel.channel = None;
        self.sel.last_channel.clear();
        self.nav.scroll_positions.clear();
        self.nav.prefs_loaded = false;
        self.lists.sidebar_rows.clear();
        self.lists.member_rows.clear();
        self.composing.typing.clear();
        self.composing.typing_label = None;
        self.composing.replying_to = None;
        self.composing.editing = None;
        self.vc.voice_channel = None;
        self.vc.voice_taken_elsewhere = None;
        self.switcher = None;
        self.chat = Default::default();
        self.lists.guild_list.reset(0);
        self.lists.sidebar_list.reset(0);
        self.lists.message_list.reset(0);
        self.lists.member_list.reset(0);
    }

    pub fn logout(&mut self, cx: &mut Context<Self>) {
        crate::ui::game_overlay::close(cx);
        crate::ui::search::forget_all(cx);
        self.persist_chat_position();
        self.activity_stop(cx);
        self.backend.set_game(None);
        let fut = self.backend.logout();
        cx.spawn(async move |_, _| {
            let _ = fut.await;
        })
        .detach();
        self.clear_session();
        self.nav.relationships.clear();
        self.nav.pending_friend_actions.clear();
        self.nav.relationship_revision = self.nav.relationship_revision.wrapping_add(1);
        self.login.mfa_step = false;
        self.login_ui.mfa = Default::default();
        self.login.error = None;
        self.login_ui.logged_out = true;
        self.screen = Screen::Login;
        cx.notify();
    }

    pub fn switch_account(&mut self, id: u64, cx: &mut Context<Self>) {
        if id == self.me.id.0 {
            return;
        }
        if let Some(parked) = crate::demo_account::parked_id() {
            if parked == id {
                self.leave_demo(cx);
            }
            return;
        }
        if id == crate::demo_account::ID && !self.backend.saved_accounts().iter().any(|a| a.id == id) {
            if crate::demo_account::enabled() {
                self.enter_demo(cx);
            }
            return;
        }
        crate::ui::game_overlay::close(cx);
        crate::ui::search::forget_all(cx);
        self.persist_chat_position();
        self.activity_stop(cx);
        self.backend.set_game(None);
        let fut = self.backend.switch_account(id);
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(ready) => this.apply_ready(ready, cx),
                    Err(e) if e.is_superseded() => {}
                    Err(e) => this.switch_refused(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn switch_refused(&mut self, e: &crate::backend::BackendError, cx: &mut Context<Self>) {
        let msg = crate::t!("accounts.switch_error", reason = e.user_message());
        if self.screen == Screen::Main {
            self.parity_toast(msg, cx);
        } else {
            self.login.error = Some(msg);
        }
    }

    pub fn add_account(&mut self, cx: &mut Context<Self>) {
        crate::actions::close_modal();
        self.people.close_overlays();
        self.login.error = None;
        self.login.account = None;
        self.login.mfa_step = false;
        self.login.with_token = false;
        self.login_ui.adding = true;
        self.login_ui.clear_fields = true;
        self.login_ui.qr = crate::auth::QrState::Idle;
        crate::actions::open_modal(crate::ui::modals::Modal::AddAccount, None);
        cx.notify();
    }
}
