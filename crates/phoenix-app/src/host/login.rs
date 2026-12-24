use super::*;

impl phoenix_login_ui::host::LoginHost for PhoenixApp {
    fn login(&self) -> &crate::auth::LoginForm {
        &self.login
    }

    fn login_mut(&mut self) -> &mut crate::auth::LoginForm {
        &mut self.login
    }

    fn login_ui(&self) -> &crate::auth::LoginUi {
        &self.login_ui
    }

    fn login_ui_mut(&mut self) -> &mut crate::auth::LoginUi {
        &mut self.login_ui
    }

    fn login_action(&mut self, action: phoenix_login_ui::host::LoginAction, window: &mut Window, cx: &mut Context<Self>) {
        use crate::auth::{self, gate};
        use phoenix_login_ui::host::LoginAction as A;
        match action {
            A::Submit => self.submit_login(window, cx),
            A::ReturnToLogin => self.return_to_login(window, cx),
            A::RestoreAccount => self.restore_account(window, cx),
            A::RetryQr => auth::retry_qr(self, cx),
            A::MfaBack => auth::go_back(self, cx),
            A::MfaSlide(slide) => auth::set_slide(self, slide, cx),
            A::MfaSubmit => auth::submit_mfa(self, cx),
            A::MfaWebauthn => auth::webauthn(self, cx),
            A::MfaResendSms => auth::send_sms(self, false, cx),
            A::PhoneResend => gate::resend(self, cx),
            A::PhoneCancel => gate::cancel_phone(self, cx),
            A::CloseSuspended => gate::close_suspended(self, window, cx),
            A::LoadHub => gate::load_hub(self, cx),
            A::ToggleList(list) => gate::toggle(self, list, cx),
            A::More(list, total) => gate::more(self, list, total, cx),
            A::OpenDetail(id) => gate::open_detail(self, id, cx),
            A::CloseDetail => gate::close_detail(self, cx),
            A::CloseAppeal => gate::close_appeal(self, cx),
            A::LetUsKnow => gate::let_us_know(self, window, cx),
            A::AppealNext => gate::appeal_next(self, cx),
            A::AppealBack => gate::appeal_back(self, cx),
            A::SelectSignal(signal) => gate::select_signal(self, signal, window, cx),
            A::ToggleNote => gate::toggle_note(self, cx),
            A::AddAccount => self.add_account(cx),
            A::AddAccountBack => ui::modals::add_account::back(self, cx),
            A::AddAccountClose => ui::modals::add_account::close(self, cx),
            A::SwitchTo(id) => {
                crate::actions::close_modal();
                self.switch_account(id, cx);
            }
            A::LeaveDemo => {
                crate::actions::close_modal();
                self.leave_demo(cx);
            }
            A::Register(action) => phoenix_login_ui::register::action(self, action, window, cx),
            A::LogOut => {
                let fut = self.backend.forget_account(self.me.id.0);
                cx.spawn(async move |_, _| {
                    let _ = fut.await;
                })
                .detach();
                crate::actions::close_modal();
                self.logout(cx);
            }
        }
    }

    fn standing_card(&self, state: u64) -> gpui::AnyElement {
        use gpui::IntoElement as _;
        use ui::settings::nested::{Standing, standing_card};
        standing_card(Standing::from_state(state), None).into_any_element()
    }

    fn scanned_avatar(&self, url: &str, size: f32) -> gpui::AnyElement {
        use gpui::IntoElement as _;
        ui::members::mobile_avatar_at(ui::avatar_ref(crate::model::ImageRef::Url(url.to_owned().into()), size), size).into_any_element()
    }

    fn time_ago(&self, secs: i64) -> String {
        ui::settings::sessions::from_now(secs)
    }

    fn accounts(&self) -> phoenix_login_ui::accounts::AccountsProps {
        let saved = crate::demo_account::saved(&self.backend);
        phoenix_login_ui::accounts::AccountsProps {
            me: self.users.get(&self.me.id).cloned(),
            name: SharedString::from(self.me.name.to_string()),
            demo_id: if saved.iter().any(|a| a.id == crate::demo_account::ID) { 0 } else { crate::demo_account::ID },
            demo_shown: crate::demo_account::shown() && crate::demo_account::parked_id().is_some(),
            demo_active: crate::demo_account::parked_id().is_some(),
            demo_parked: crate::demo_account::parked_id().is_some(),
            targets: crate::demo_account::targets(self.me.id.0, &self.backend),
            saved: saved.len(),
        }
    }

    fn demo_badge(&self) -> gpui::AnyElement {
        use gpui::IntoElement as _;
        crate::demo_account::badge().into_any_element()
    }

    fn on_login_screen(&self) -> bool {
        self.screen == crate::app::Screen::Login
    }

    fn finish_login(&mut self, ready: crate::backend::ReadyData, cx: &mut Context<Self>) {
        phoenix_login_ui::register::clear_underage();
        self.apply_ready(ready, cx);
    }
}
