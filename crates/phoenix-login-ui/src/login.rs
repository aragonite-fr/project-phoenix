use gpui::{
    AnyElement, App, Context, Entity, Focusable, FontWeight, HighlightStyle, IntoElement, ObjectFit, ParentElement, SharedString,
    StyledText, Styled, Window, div, img, prelude::*, px, rgba,
};
use gpui_component::input::{Input, InputContentType, InputState};

pub use phoenix_modals_ui::fields::field_label;
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::{
    host::{LoginAction, LoginHost},
    state::QrState,
};

pub fn toggle_token<H: LoginHost>(a: &mut H, cx: &mut Context<H>) {
    let l = a.login_mut();
    l.with_token = !l.with_token;
    l.mfa_step = false;
    l.error = None;
    cx.notify();
}

pub const ARTWORK: &str = "https://discord.com/assets/d8680b1c1576ecc8.svg";
pub const LOGO: &str = "https://discord.com/assets/131c318dd45b7aa4.svg";
pub const QR_LOGO: &str = "https://discord.com/assets/dd05fd1ea37e7747.png";

const CARD_W: f32 = 784.;
const QR_W: f32 = 240.;
const QR_BOX: f32 = 176.;
const QR_SIDE: f32 = 160.;

pub fn label(text: SharedString) -> gpui::Div {
    div()
        .mb(z(8.))
        .flex()
        .items_start()
        .text_size(z(16.))
        .line_height(z(20.))
        .child(div().font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(text))
        .child(div().ml(z(4.)).text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))).child("*"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Email,
    Secret,
    NewSecret,
}

impl Kind {
    pub fn content_type(self) -> Option<InputContentType> {
        match self {
            Self::Text => None,
            Self::Email => Some(InputContentType::EmailAddress),
            Self::Secret => Some(InputContentType::Password),
            Self::NewSecret => Some(InputContentType::NewPassword),
        }
    }
}

#[derive(Clone)]
pub struct Access {
    pub id: &'static str,
    pub label: SharedString,
    pub kind: Kind,
}

impl Access {
    pub fn new(id: &'static str, label: SharedString, kind: Kind) -> Self {
        Self { id, label, kind }
    }
}

pub fn error_line(id: &'static str, error: Option<&str>) -> Option<impl IntoElement> {
    phoenix_ui_kit::a11y::announce_changed(id, error);
    error.map(|e| {
        let spoken = SharedString::from(e.to_owned());
        phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Alert, || spoken)
            .w_full()
            .min_w_0()
            .mt(z(4.))
            .flex()
            .items_start()
            .gap(z(4.))
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path("settings/circle-error"))
                    .flex_none()
                    .mt(z(2.))
                    .size(z(12.))
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                    .child(SharedString::from(e.to_owned())),
            )
    })
}

pub fn field(state: &Entity<InputState>, (h, pad): (f32, f32), error: bool, trailing: Option<AnyElement>, access: &Access, window: &Window, cx: &App) -> gpui::Div {
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    let border = if error {
        idx::INPUT_BORDER_ERROR_DEFAULT
    } else if focused {
        idx::INPUT_BORDER_ACTIVE
    } else {
        idx::INPUT_BORDER_DEFAULT
    };
    div()
        .h(z(h))
        .pl(z(pad))
        .pr(z(if trailing.is_some() { 4. } else { pad }))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(border)))
        .when(focused || error, |d| d.border_2())
        .when(!error && !focused, |d| d.hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER)))))
        .bg(c(tok(if error { idx::INPUT_BACKGROUND_ERROR_DEFAULT } else { idx::INPUT_BACKGROUND_DEFAULT })))
        .flex()
        .items_center()
        .gap(z(4.))
        .text_size(z(16.))
        .text_color(c(tok(if error { idx::INPUT_TEXT_ERROR_DEFAULT } else { idx::INPUT_TEXT_DEFAULT })))
        .child(div().flex_1().min_w_0().child(access_input(state, access).appearance(false).bordered(false).px_0().py_0().text_size(z(16.)).line_height(z(20.))))
        .children(trailing)
}

pub fn access_input(state: &Entity<InputState>, access: &Access) -> Input {
    let input = Input::new(state).aria_label(access.label.clone()).accessibility_id(access.id);
    match access.kind.content_type() {
        Some(kind) => input.content_type(kind),
        None => input,
    }
}

pub fn email_access() -> Access {
    Access::new("login-email-input", phoenix_i18n::t!("login.email"), Kind::Email)
}

pub fn password_access() -> Access {
    Access::new("login-password-input", phoenix_i18n::t!("login.password"), Kind::Secret)
}

pub fn token_access() -> Access {
    Access::new("login-token-input", phoenix_i18n::t!("login.token"), Kind::Secret)
}

pub fn new_password_access() -> Access {
    Access::new("register-password", phoenix_i18n::t!("register.password"), Kind::NewSecret)
}

pub fn mfa_access(label: SharedString) -> Access {
    Access::new("mfa-code-input", label, Kind::Secret)
}

pub fn phone_access() -> Access {
    Access::new("login-phone-code-input", phoenix_i18n::t!("login.phone.title"), Kind::Secret)
}

pub fn text_link(id: &'static str, text: SharedString) -> gpui::Stateful<gpui::Div> {
    let spoken = text.clone();
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Link, || spoken)
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_LINK)))
        .cursor_pointer()
        .hover(|s| s.underline())
        .child(text)
}

pub(crate) fn backdrop() -> gpui::Div {
    div()
        .relative()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::linear_gradient(
            135.,
            gpui::linear_color_stop(c(0x1C0C6B), 0.),
            gpui::linear_color_stop(c(0x0B7FF5), 1.),
        ))
        .child(img(ARTWORK).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Fill))
        .child(div().absolute().top(z(48.)).left(z(48.)).w(z(124.)).h(z(24.)).child(img(LOGO).size_full()).tag(|| "login-logo".into()))
}

pub fn reveal_label(revealed: bool) -> SharedString {
    if revealed { phoenix_i18n::t!("login.a11y.hide_password") } else { phoenix_i18n::t!("login.a11y.show_password") }
}

pub fn reveal_button<H: LoginHost>(revealed: bool, cx: &mut Context<H>) -> AnyElement {
    phoenix_ui_kit::a11y::named(div().id("login-reveal"), gpui::Role::Button, || reveal_label(revealed))
        .tag(|| "login-reveal".into())
        .size(z(32.))
        .flex_none()
        .rounded(z(4.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
        .on_click(cx.listener(|a, _, w, cx| {
            let ui = a.login_ui_mut();
            ui.reveal_password = !ui.reveal_password;
            let masked = !ui.reveal_password;
            a.login().password.update(cx, |s, cx| s.set_masked(masked, w, cx));
            cx.notify();
        }))
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path(if revealed { "eye-slash" } else { "eye" }))
                .size(z(16.))
                .text_color(c(tok(idx::TEXT_STRONG))),
        )
        .into_any_element()
}

pub fn render<H: LoginHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if let Some(form) = app.login_ui().register.as_ref()
        && !app.login().with_token
    {
        return backdrop().child(crate::register::render(form, window, cx)).into_any_element();
    }
    if app.login().mfa_step && !app.login().with_token {
        return backdrop().child(crate::mfa::render(app, window, cx)).into_any_element();
    }
    if let Some(status) = app.login().account
        && !app.login().with_token
    {
        return match status {
            phoenix_backend::backend::AccountStatus::PhoneAuthorization => backdrop().child(crate::gate::phone_form(app, window, cx)).into_any_element(),
            phoenix_backend::backend::AccountStatus::Suspended => crate::gate::suspended_page(app, cx),
            _ => backdrop().child(account_status(app, status, cx)).into_any_element(),
        };
    }
    let err: Option<&str> = app.login().error.as_ref().map(AsRef::<str>::as_ref);
    let (err_login, err_password) = match err.and_then(phoenix_backend::backend::BackendError::field_errors) {
        Some(fields) => fields,
        None => (err, err),
    };
    let header = div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            phoenix_ui_kit::a11y::named(div().id("login-heading"), gpui::Role::Heading, || phoenix_i18n::t!("login.welcome"))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(phoenix_i18n::t!("login.welcome"))
                .tag(|| "login-title".into()),
        )
        .child(
            div()
                .mt(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(if app.login().with_token { phoenix_i18n::t!("login.paste_token") } else { phoenix_i18n::t!("login.excited") })
                .tag(|| "login-subtitle".into()),
        );
    let fields = if app.login().with_token {
        div()
            .flex()
            .flex_col()
            .mb(z(20.))
            .child(label(phoenix_i18n::t!("login.token")))
            .child(field(&app.login().token, (44., 10.), err.is_some(), None, &token_access(), window, cx))
            .children(error_line("login-token-error", err))
            .child(
                div()
                    .mt(z(8.))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_MUTED)))
                    .child(phoenix_i18n::t!("login.token_note")),
            )
    } else {
        let reveal = reveal_button(app.login_ui().reveal_password, cx);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(z(20.))
                    .flex()
                    .flex_col()
                    .child(label(phoenix_i18n::t!("login.email")).tag(|| "login-email-label".into()))
                    .child(field(&app.login().email, (44., 10.), err_login.is_some(), None, &email_access(), window, cx).tag(|| "login-email".into()))
                    .children(error_line("login-email-error", err_login)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(label(phoenix_i18n::t!("login.password")).tag(|| "login-password-label".into()))
                    .child(field(&app.login().password, (40., 12.), err_password.is_some(), Some(reveal), &password_access(), window, cx).tag(|| "login-password".into()))
                    .children(error_line("login-password-error", err_password)),
            )
            .child(div().mt(z(4.)).mb(z(20.)).flex().child(text_link("login-forgot", phoenix_i18n::t!("login.forgot")).tag(|| "login-forgot".into())))
    };
    let submit = phoenix_ui_kit::a11y::named(div().id("login-btn"), gpui::Role::Button, || phoenix_i18n::t!("login.login"))
        .tag(|| "login-btn".into())
        .mb(z(8.))
        .h(z(40.))
        .rounded(z(8.))
        .border_1()
        .border_color(rgba(0xffffff14))
        .bg(c(Palette::BLURPLE))
        .hover(|s| s.bg(c(0x4752C4)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Submit, w, cx)))
        .child(if app.login().busy { SharedString::from("…") } else { phoenix_i18n::t!("login.login") });
    let footer = div()
        .mt(z(4.))
        .flex()
        .items_center()
        .gap(z(4.))
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(16.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(phoenix_i18n::t!("login.need_account"))
                .tag(|| "login-need-account".into()),
        )
        .child(
            text_link("login-register", phoenix_i18n::t!("login.register"))
                .tag(|| "login-register".into())
                .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(crate::register::RegisterAction::Open), w, cx))),
        );
    let toggle = text_link(
        "toggle-token",
        if app.login().with_token { phoenix_i18n::t!("login.with_email") } else { phoenix_i18n::t!("login.with_token") },
    )
    .mt(z(4.))
    .on_click(cx.listener(|a, _, _, cx| toggle_token(a, cx)));
    let show_toggle = app.login().with_token;
    let form = div()
        .tag(|| "login-form".into())
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .justify_center()
        .child(header)
        .child(div().w_full().min_w_0().mt(z(20.)).flex().flex_col().child(fields).child(submit).child(footer).when(show_toggle, |d| d.child(div().flex().child(toggle))));

    backdrop()
        .child(
            div()
                .tag(|| "login-card".into())
                .w(z(CARD_W))
                .max_w_full()
                .p(z(32.))
                .rounded(z(8.))
                .bg(c(tok(idx::MODAL_BACKGROUND)))
                .shadow(vec![gpui::BoxShadow {
                    color: gpui::hsla(0., 0., 0., 0.2),
                    offset: gpui::point(px(0.), z(2.)),
                    blur_radius: z(10.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .flex()
                .items_center()
                .gap(z(64.))
                .child(form)
                .child(qr_panel(app, cx)),
        )
        .into_any_element()
}

fn qr_heading(text: SharedString) -> impl IntoElement {
    let spoken = text.clone();
    phoenix_ui_kit::a11y::named(div().id("qr-heading"), gpui::Role::Heading, || spoken)
        .tag(|| "qr-title".into())
        .w_full()
        .mb(z(8.))
        .text_size(z(24.))
        .line_height(z(32.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .text_center()
        .child(text)
}

fn qr_body(text: SharedString) -> impl IntoElement {
    let (plain, ranges) = phoenix_modals_ui::card::strong_ranges(&text);
    let styled = StyledText::new(plain).with_highlights(
        ranges.into_iter().map(|r| (r, HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })),
    );
    div()
        .tag(|| "qr-body".into())
        .w_full()
        .text_size(z(16.))
        .line_height(z(20.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .text_center()
        .child(styled)
}

fn qr_box(inner: AnyElement) -> impl IntoElement {
    phoenix_ui_kit::a11y::named(div().id("qr-image"), gpui::Role::Image, || phoenix_i18n::t!("login.qr_title"))
        .tag(|| "qr-box".into())
        .size(z(QR_BOX))
        .flex_none()
        .mb(z(32.))
        .rounded(z(4.))
        .bg(gpui::white())
        .flex()
        .items_center()
        .justify_center()
        .child(inner)
}

pub fn qr_panel<H: LoginHost>(app: &H, cx: &mut Context<H>) -> impl IntoElement {
    let col = div().tag(|| "qr-panel".into()).w(z(QR_W)).flex_none().flex().flex_col().items_center().justify_center();
    match &app.login_ui().qr {
        QrState::Scanned { name, avatar } => col
            .child(div().mb(z(32.)).child(app.scanned_avatar(avatar, 120.)))
            .child(qr_heading(phoenix_i18n::t!("login.check_phone")))
            .child(
                div()
                    .w_full()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .text_center()
                    .child(phoenix_i18n::t!("login.qr_scanned", name = name)),
            )
            .child(
                div().mt(z(16.)).child(
                    text_link("qr-start-over", phoenix_i18n::t!("login.start_over"))
                        .text_color(c(tok(idx::BRAND_500)))
                        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::RetryQr, w, cx))),
                ),
            ),
        state => {
            let inner = match state {
                QrState::Code { modules, size, .. } => qr_code(modules, *size),
                _ => div().size(z(QR_SIDE)).flex().items_center().justify_center().child(phoenix_ui_kit::spinner::spinner()).into_any_element(),
            };
            col.child(qr_box(inner))
                .child(qr_heading(phoenix_i18n::t!("login.qr_title")))
                .child(qr_body(phoenix_i18n::t!("login.qr_hint")))
                .child(div().p(z(8.)).flex().justify_center().child(text_link("qr-passkey", phoenix_i18n::t!("login.passkey")).tag(|| "qr-passkey".into())))
        }
    }
}

fn qr_code(modules: &[bool], n: usize) -> AnyElement {
    let modules = modules.to_vec();
    let grid = gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cell = bounds.size.width / n.max(1) as f32;
            for y in 0..n {
                let mut x = 0;
                while x < n {
                    if !modules[y * n + x] {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    while x < n && modules[y * n + x] {
                        x += 1;
                    }
                    let origin = gpui::point(bounds.origin.x + cell * start as f32, bounds.origin.y + cell * y as f32);
                    window.paint_quad(gpui::fill(gpui::Bounds::new(origin, gpui::size(cell * (x - start) as f32, cell)), gpui::black()));
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    div()
        .relative()
        .size(z(QR_SIDE))
        .child(grid)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(img(QR_LOGO).size(z(50.))),
        )
        .into_any_element()
}

pub fn card() -> gpui::Div {
    div().rounded(z(8.)).bg(c(tok(idx::MODAL_BACKGROUND))).shadow(vec![gpui::BoxShadow {
        color: gpui::hsla(0., 0., 0., 0.2),
        offset: gpui::point(px(0.), z(2.)),
        blur_radius: z(10.),
        spread_radius: px(0.),
        inset: false,
    }])
}

pub fn account_status<H: LoginHost>(app: &H, status: phoenix_backend::backend::AccountStatus, cx: &mut Context<H>) -> AnyElement {
    let disabled = status == phoenix_backend::backend::AccountStatus::Disabled;
    let (title, body) = if disabled {
        (phoenix_i18n::t!("login.account.disabled_title"), phoenix_i18n::t!("login.account.disabled_body"))
    } else {
        (phoenix_i18n::t!("login.account.deletion_title"), phoenix_i18n::t!("login.account.deletion_body"))
    };
    let button = phoenix_ui_kit::a11y::named(div().id("login-account-return"), gpui::Role::Button, || phoenix_i18n::t!("login.account.return"))
        .w_full()
        .h(z(40.))
        .rounded(z(8.))
        .border_1()
        .border_color(rgba(0xffffff14))
        .bg(c(Palette::BLURPLE))
        .hover(|s| s.bg(c(0x4752C4)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::ReturnToLogin, w, cx)))
        .child(phoenix_i18n::t!("login.account.return"));
    let restore = div()
        .mt(z(4.))
        .flex()
        .items_center()
        .child(div().text_size(z(14.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::t!("login.account.change_mind")))
        .child(
            text_link("login-account-restore", if app.login().busy { SharedString::from("…") } else { phoenix_i18n::t!("login.account.restore") })
                .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::RestoreAccount, w, cx))),
        );
    card()
        .w(z(480.))
        .p(z(32.))
        .flex()
        .flex_col()
        .items_center()
        .child(
            phoenix_ui_kit::a11y::named(div().id("login-account-title"), gpui::Role::Heading, || title.clone())
                .mb(z(8.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .text_center()
                .child(title),
        )
        .child(
            div()
                .mb(z(20.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .text_center()
                .child(body),
        )
        .child(div().w_full().flex().flex_col().child(button).child(restore))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui::Render;

    use super::*;

    type Emitted = Rc<RefCell<Vec<(&'static str, Option<gpui::Role>)>>>;

    struct Probe {
        fields: Vec<(Access, Entity<InputState>)>,
        emitted: Emitted,
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let fields: Vec<_> = self.fields.iter().map(|(a, s)| (a.id, s.clone())).collect();
            let emitted = self.emitted.clone();
            div()
                .children(self.fields.iter().map(|(a, s)| access_input(s, a)))
                .on_children_prepainted(move |_, window, cx| {
                    *emitted.borrow_mut() = fields
                        .iter()
                        .map(|(id, state)| {
                            state.update(cx, |state, cx| {
                                let input = state.render(window, cx).into_element();
                                (*id, input.a11y_role())
                            })
                        })
                        .collect();
                })
        }
    }

    #[gpui::test]
    fn secret_fields_stay_password_inputs_when_revealed(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let accesses = [
            email_access(),
            password_access(),
            token_access(),
            new_password_access(),
            mfa_access("Code".into()),
            phone_access(),
        ];
        let emitted = Emitted::default();
        let captured = emitted.clone();
        let (probe, cx) = cx.add_window_view(move |window, cx| Probe {
            fields: accesses
                .into_iter()
                .map(|a| {
                    let masked = a.kind != Kind::Email;
                    (a, cx.new(|cx| InputState::new(window, cx).masked(masked).default_value("hunter2")))
                })
                .collect(),
            emitted,
        });
        for revealed in [false, true] {
            cx.update(|window, cx| {
                probe.update(cx, |probe, cx| {
                    for (access, state) in &probe.fields {
                        if access.kind != Kind::Email {
                            state.update(cx, |s, cx| s.set_masked(!revealed, window, cx));
                        }
                    }
                    cx.notify();
                });
                window.draw(cx).clear(cx);
            });
            let values = captured.borrow();
            assert_eq!(values.len(), 6);
            assert_eq!(values[0].1, Some(gpui::Role::EmailInput));
            for (id, role) in &values[1..] {
                assert_eq!(*role, Some(gpui::Role::PasswordInput), "{id} revealed={revealed}");
            }
        }
    }
}
