use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::RefCell;

use gpui::{
    AnyElement, Context, Entity, FontWeight, ParentElement, SharedString, Styled, Window, div, prelude::*, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};

use phoenix_backend::types::home::{NavReply, NavRequest};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, ca, generated::idx, tok, z};

use crate::{invite::{self, InviteHost}, state::Overlay};
use phoenix_ui_kit::tag::Tag as _;
pub use phoenix_backend::rest::add_server::{TemplateSpec, CREATE, TEMPLATES, tpl_ch, template_spec_payload, create_guild_body_for_locale, plain_create_guild_body, create_guild_body};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Templates,
    Intent,
    Customize,
    Join,
}

pub trait AddServerHost: InviteHost {
    fn record_guild_creation(&mut self, guild: Id, cx: &mut Context<Self>);
}

pub const ROW_ARROW: &str = "https://discord.com/assets/050c2ac76232eff6.svg";

#[derive(Default)]
struct State {
    step: Step,
    template: Option<&'static str>,
    community: Option<bool>,
    name_input: Option<Entity<InputState>>,
    icon: Option<String>,
    create_error: Option<SharedString>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub fn reset() {
    STATE.with(|s| *s.borrow_mut() = State::default());
}

pub fn set_step(step: Step) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.step = step;
        st.create_error = None;
    });
}

pub fn current_step() -> Step {
    STATE.with(|s| s.borrow().step)
}

pub fn default_server_name(username: &str, is_fr: bool) -> String {
    let u = username.trim();
    if u.is_empty() {
        if is_fr { "Mon serveur".to_owned() } else { "My Server".to_owned() }
    } else if is_fr {
        format!("Serveur de {u}")
    } else {
        format!("{u}'s server")
    }
}

fn ensure_name_input<H: AddServerHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Entity<InputState> {
    if let Some(existing) = STATE.with(|s| s.borrow().name_input.clone()) {
        return existing;
    }
    let uname = app.me().name.as_ref();
    let is_fr = phoenix_i18n::locale() == "fr";
    let def = default_server_name(uname, is_fr);
    let input = cx.new(|cx| {
        let mut st = InputState::new(window, cx);
        st.set_value(def, window, cx);
        st
    });
    STATE.with(|s| s.borrow_mut().name_input = Some(input.clone()));
    input
}

    pub fn open<H: AddServerHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    reset();
    let input = cx.new(|cx| InputState::new(window, cx).placeholder("https://discord.gg/hTKzmak"));
    let sub = cx.subscribe_in(&input, window, |this: &mut H, _, ev: &InputEvent, _w, cx| match ev {
        InputEvent::Change => invite::preview_invite(this, cx),
        InputEvent::PressEnter { .. } => invite::join_invite(this, cx),
        _ => {}
    });
    app.show_overlay(Overlay::JoinServer, cx);
    app.nav_mut().subs = vec![sub];
    app.nav_mut().invite_input = Some(input);
}

pub fn submit_create_guild<H: AddServerHost>(app: &mut H, cx: &mut Context<H>) {
    let (name, template, community, icon) = STATE.with(|s| {
        let st = s.borrow();
        let name = st.name_input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
        (name, st.template.map(str::to_owned), st.community, st.icon.clone())
    });
    if name.trim().is_empty() || app.nav().busy {
        return;
    }
    app.nav_mut().busy = true;
    STATE.with(|s| s.borrow_mut().create_error = None);
    app.nav_request(
        NavRequest::CreateGuild { name: name.trim().to_owned(), icon, template, community },
        cx,
        |this, res, cx| {
            this.nav_mut().busy = false;
            match res {
                Ok(reply) => {
                    if let NavReply::Json(guild) = reply
                        && let Some(id) = guild.get("id").and_then(serde_json::Value::as_str).and_then(|id| id.parse().ok())
                    {
                        this.record_guild_creation(Id(id), cx);
                    }
                    reset();
                    this.close_overlay(cx);
                }
                Err(e) => {
                    STATE.with(|s| s.borrow_mut().create_error = Some(e.0.into()));
                }
            }
        },
    );
    cx.notify();
}

fn header(title: SharedString, subtitle: SharedString, pad_x: f32) -> gpui::Div {
    div()
        .pt(z(24.))
        .px(z(pad_x))
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .px(z(20.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .text_center()
                .child(title),
        )
        .child(
            div()
                .mt(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .text_center()
                .child(subtitle),
        )
}

fn option_row(id: &'static str, icon_name: &str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w_full()
        .h(z(64.))
        .mb(z(8.))
        .px(z(16.))
        .rounded(z(8.))
        .bg(c(Palette::BG_SECONDARY))
        .border_1()
        .border_color(ca(0xFFFFFF14))
        .flex()
        .items_center()
        .gap(z(12.))
        .cursor_pointer()
        .hover(|s| s.bg(c(Palette::BG_MOD_HOVER)))
        .child(
            div()
                .size(z(36.))
                .rounded_full()
                .bg(ca(0x5865F226))
                .flex()
                .items_center()
                .justify_center()
                .child(svg().path(phoenix_theme::icons::path(icon_name)).size(z(20.)).text_color(c(Palette::TEXT_HEADER))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(z(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(Palette::TEXT_HEADER))
                .text_ellipsis()
                .child(label),
        )
        .child(svg().path(phoenix_theme::icons::path("chevron-right")).size(z(18.)).text_color(c(Palette::INTERACTIVE)))
}

fn template_row(id: &'static str, t: TemplateSpec) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w_full()
        .mb(z(8.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
        .active(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_ACTIVE))))
        .child(div().m(z(16.)).size(z(20.)).flex_none().child(gpui::img(SharedString::from(t.icon)).size(z(20.))))
        .child(
            div()
                .min_w_0()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .text_ellipsis()
                .child(phoenix_i18n::t!(t.label_key)),
        )
        .child(div().ml_auto().mr(z(16.)).size(z(20.)).flex_none().child(gpui::img(SharedString::from(ROW_ARROW)).size(z(20.))))
}

fn back_btn<H: AddServerHost>(id: &'static str, to: Step, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(z(38.))
        .px(z(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(Palette::TEXT_NORMAL))
        .hover(|s| s.text_color(c(Palette::TEXT_HEADER)))
        .a11y_button(|| phoenix_i18n::t!("common.back"))
        .on_click(cx.listener(move |_, _, _, cx| {
            set_step(to);
            cx.notify();
        }))
        .child(phoenix_i18n::t!("common.back"))
}

fn primary_btn(id: &'static str, label: SharedString, disabled: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(z(38.))
        .px(z(20.))
        .rounded(z(4.))
        .bg(c(Palette::BLURPLE))
        .text_color(gpui::white())
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .flex()
        .items_center()
        .justify_center()
        .when(!disabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.88)))
        .when(disabled, |d| d.opacity(0.5))
        .child(label)
}

pub fn set_icon(icon: Option<String>) {
    STATE.with(|s| s.borrow_mut().icon = icon);
}

pub fn icon() -> Option<String> {
    STATE.with(|s| s.borrow().icon.clone())
}

fn upload_badge<H: AddServerHost>(cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let mut box_el = div()
        .id("add-server-icon")
        .mt(z(20.))
        .flex()
        .justify_center()
        .cursor_pointer()
        .a11y_button(|| phoenix_i18n::t!("a11y.server_icon"))
        .on_click(cx.listener(|_, _, _, cx| {
            phoenix_modals_ui::file_pick::pick(&phoenix_modals_ui::file_pick::IMAGES, cx, |_, path, _| set_icon(phoenix_modals_ui::file_pick::data_uri(&path)))
        }));
    if let Some(image) = icon().as_deref().and_then(phoenix_modals_ui::file_pick::decode) {
        box_el = box_el.child(gpui::img(image).size(z(80.)).rounded_full());
    } else if let Some(art) = phoenix_theme::icons::art::guild_upload() {
        box_el = box_el.child(
            div()
                .relative()
                .size(z(80.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(format!("local/{}", art.ring.to_string_lossy()))
                        .size(z(80.))
                        .text_color(c(Palette::INTERACTIVE)),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .size(z(24.))
                        .rounded_full()
                        .bg(c(Palette::BLURPLE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(svg().path(format!("local/{}", art.plus.to_string_lossy())).size(z(24.)).text_color(gpui::white())),
                ),
        );
    } else {
        box_el = box_el.child(
            div()
                .size(z(80.))
                .rounded_full()
                .border_2()
                .border_color(c(Palette::INTERACTIVE))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_size(z(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(Palette::TEXT_MUTED))
                .child(phoenix_i18n::t!("add_server.upload")),
        );
    }
    box_el
}

pub fn render_step<H: AddServerHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> gpui::Div {
    match current_step() {
        Step::Templates => {
            let mut list = div()
                .id("add-server-templates")
                .mt(z(24.))
                .pt(z(8.))
                .pb(z(8.))
                .pl(z(24.))
                .pr(z(8.))
                .h(z(330.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(template_row("tpl-own", CREATE).a11y_button(|| phoenix_i18n::t!(CREATE.label_key)).on_click(cx.listener(
                    |_, _, _, cx| {
                        STATE.with(|s| {
                            let mut st = s.borrow_mut();
                            st.template = None;
                            st.step = Step::Intent;
                        });
                        cx.notify();
                    },
                )))
                .child(
                    div()
                        .mt(z(16.))
                        .mb(z(8.))
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(phoenix_i18n::t!("add_server.start_template")),
                );
            for t in TEMPLATES {
                let tid = t.code;
                list = list.child(template_row(t.id, *t).a11y_button(|| phoenix_i18n::t!(t.label_key)).on_click(cx.listener(
                    move |_, _, _, cx| {
                        STATE.with(|s| {
                            let mut st = s.borrow_mut();
                            st.template = Some(tid);
                            st.step = Step::Intent;
                        });
                        cx.notify();
                    },
                )));
            }
            div()
                .flex()
                .flex_col()
                .child(header(phoenix_i18n::t!("add_server.title"), phoenix_i18n::t!("add_server.subtitle"), 16.))
                .child(list)
                .child(
                    div()
                        .py(z(16.))
                        .px(z(24.))
                        .bg(c(Palette::BG_SECONDARY))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .mb(z(8.))
                                .text_size(z(18.))
                                .line_height(z(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(Palette::TEXT_HEADER))
                                .child(phoenix_i18n::t!("add_server.have_invite")),
                        )
                        .child(
                            div()
                                .id("add-server-go-join")
                                .w_full()
                                .h(z(39.))
                                .rounded(z(4.))
                                .bg(c(Palette::BG_MOD_HOVER))
                                .text_color(c(Palette::TEXT_HEADER))
                                .text_size(z(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.88))
                                .node("button", || "add-server-go-join".into())
                                .a11y_button(|| phoenix_i18n::t!("invite.join"))
                                .on_click(cx.listener(|a, _, window, cx| {
                                    set_step(Step::Join);
                                    if let Some(inp) = &a.nav().invite_input {
                                        inp.update(cx, |s, cx| s.focus(window, cx));
                                    }
                                    cx.notify();
                                }))
                                .child(phoenix_i18n::t!("invite.join_title")),
                        ),
                )
        }
        Step::Intent => div()
            .flex()
            .flex_col()
            .child(header(phoenix_i18n::t!("add_server.intent_title"), phoenix_i18n::t!("add_server.intent_sub"), 16.))
            .child(
                div()
                    .mt(z(24.))
                    .px(z(16.))
                    .flex()
                    .flex_col()
                    .child(
                        option_row("intent-friends", "friends", phoenix_i18n::t!("add_server.intent_friends")).a11y_button(|| phoenix_i18n::t!("add_server.intent_friends")).on_click(
                            cx.listener(|_, _, _, cx| {
                                STATE.with(|s| {
                                    let mut st = s.borrow_mut();
                                    st.community = Some(false);
                                    st.step = Step::Customize;
                                });
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        option_row("intent-comm", "globe", phoenix_i18n::t!("add_server.intent_community")).a11y_button(|| phoenix_i18n::t!("add_server.intent_community")).on_click(
                            cx.listener(|_, _, _, cx| {
                                STATE.with(|s| {
                                    let mut st = s.borrow_mut();
                                    st.community = Some(true);
                                    st.step = Step::Customize;
                                });
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        div()
                            .id("intent-skip")
                            .mt(z(14.))
                            .mb(z(16.))
                            .text_size(z(13.))
                            .text_color(c(Palette::TEXT_MUTED))
                            .text_center()
                            .cursor_pointer()
                            .hover(|s| s.text_color(c(Palette::TEXT_LINK)))
                            .a11y_button(|| phoenix_i18n::t!("a11y.skip"))
                            .on_click(cx.listener(|_, _, _, cx| {
                                STATE.with(|s| {
                                    let mut st = s.borrow_mut();
                                    st.community = None;
                                    st.step = Step::Customize;
                                });
                                cx.notify();
                            }))
                            .child(phoenix_i18n::t!("add_server.intent_skip")),
                    ),
            )
            .child(
                div()
                    .p(z(16.))
                    .bg(c(Palette::BG_SECONDARY))
                    .flex()
                    .items_center()
                    .child(back_btn("intent-back", Step::Templates, cx)),
            ),
        Step::Customize => {
            let name_input = ensure_name_input(app, window, cx);
            let err = STATE.with(|s| s.borrow().create_error.clone());
            let empty = name_input.read(cx).value().trim().is_empty();
            let busy = app.nav().busy;
            div()
                .flex()
                .flex_col()
                .child(header(phoenix_i18n::t!("add_server.custom_title"), phoenix_i18n::t!("add_server.custom_sub"), 24.))
                .child(upload_badge(cx))
                .child(
                    div()
                        .mt(z(24.))
                        .px(z(16.))
                        .pb(z(16.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .mb(z(8.))
                                .text_size(z(12.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(Palette::TEXT_MUTED))
                                .child(phoenix_i18n::t!("add_server.name_label")),
                        )
                        .child(
                            div()
                                .h(z(40.))
                                .px(z(10.))
                                .rounded(z(8.))
                                .bg(c(Palette::BG_TERTIARY))
                                .border_1()
                                .border_color(ca(0xFFFFFF1A))
                                .flex()
                                .items_center()
                                .text_size(z(15.))
                                .child(Input::new(&name_input).aria_label(phoenix_i18n::t!("add_server.name_label")).appearance(false).bordered(false)),
                        )
                        .when_some(err, |d, e| {
                            d.child(div().mt(z(6.)).text_size(z(12.)).text_color(c(Palette::RED)).child(e))
                        })
                        .child(
                            div()
                                .mt(z(8.))
                                .text_size(z(12.))
                                .text_color(c(Palette::TEXT_MUTED))
                                .child(phoenix_i18n::t!("add_server.guidelines")),
                        ),
                )
                .child(
                    div()
                        .p(z(16.))
                        .bg(c(Palette::BG_SECONDARY))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(back_btn("custom-back", Step::Intent, cx))
                        .child(
                            primary_btn("custom-create", phoenix_i18n::t!("common.create"), empty || busy)
                                .a11y_button(|| phoenix_i18n::t!("common.create"))
                                .on_click(cx.listener(|a, _, _, cx| submit_create_guild(a, cx))),
                        ),
                )
        }
        Step::Join => render_join_step(app, cx),
    }
}

fn sample_chip(text: &'static str) -> gpui::Div {
    div()
        .px(z(4.))
        .py(z(4.))
        .rounded(z(4.))
        .bg(c(Palette::BG_SECONDARY))
        .border_1()
        .border_color(ca(0xFFFFFF14))
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(Palette::TEXT_NORMAL))
        .child(text)
}

fn render_join_step<H: AddServerHost>(app: &H, cx: &mut Context<H>) -> gpui::Div {
    let preview = app.nav().invite_preview.clone();
    let busy = app.nav().busy;
    let is_err = matches!(preview, Some(Err(_)));
    let join_header = div()
        .pt(z(24.))
        .px(z(16.))
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .px(z(20.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::BOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .text_center()
                .child(phoenix_i18n::t!("invite.join_title")),
        )
        .child(
            div()
                .mt(z(8.))
                .text_size(z(14.))
                .line_height(z(18.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .text_center()
                .child(phoenix_i18n::t!("invite.join_sub")),
        );
    let mut body = div()
        .pt(z(8.))
        .pr(z(16.))
        .pl(z(24.))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(if is_err { Palette::RED } else { Palette::TEXT_MUTED }))
                .child(phoenix_i18n::t!("invite.link")),
        )
        .child(
            div()
                .h(z(40.))
                .px(z(10.))
                .rounded(z(8.))
                .bg(c(Palette::BG_TERTIARY))
                .border_1()
                .border_color(if is_err { c(Palette::RED) } else { ca(0xFFFFFF1A) })
                .flex()
                .items_center()
                .text_size(z(15.))
                .when_some(app.nav().invite_input.clone(), |d, i| {
                    d.child(Input::new(&i).aria_label(phoenix_i18n::t!("invite.link")).appearance(false).bordered(false))
                }),
        );
    body = match preview {
        Some(Ok(p)) => body.child(invite::preview_card(&p)),
        Some(Err(e)) => body.child(div().mt(z(8.)).text_size(z(12.)).text_color(c(Palette::RED)).child(e)),
        None => body
            .child(
                div()
                    .mt(z(16.))
                    .text_size(z(12.))
                    .line_height(z(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(c(Palette::TEXT_MUTED))
                    .child(phoenix_i18n::t!("add_server.examples_title")),
            )
            .child(
                div()
                    .py(z(12.))
                    .flex()
                    .flex_wrap()
                    .gap(z(8.))
                    .child(sample_chip("hTKzmak"))
                    .child(sample_chip("https://discord.gg/hTKzmak"))
                    .child(sample_chip("https://discord.gg/wumpus-friends")),
            ),
    };
    body = body.child(
        div()
            .id("join-open-discover")
            .mb(z(16.))
            .p(z(12.))
            .rounded(z(8.))
            .bg(c(Palette::BG_SECONDARY))
            .flex()
            .items_center()
            .gap(z(12.))
            .cursor_pointer()
            .hover(|s| s.bg(c(Palette::BG_MOD_HOVER)))
            .a11y_button(|| phoenix_i18n::t!("menu.discover_servers"))
            .on_click(cx.listener(|a, _, _, cx| {
                reset();
                a.close_overlay(cx);
                H::open_discovery_servers();
                cx.notify();
            }))
            .child(
                div()
                    .size(z(40.))
                    .rounded_full()
                    .bg(c(Palette::GREEN))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(svg().path(phoenix_theme::icons::path("compass")).size(z(22.)).text_color(gpui::white())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(z(16.))
                            .line_height(z(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(Palette::TEXT_HEADER))
                            .child(phoenix_i18n::t!("add_server.no_invite_title")),
                    )
                    .child(
                        div()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .text_color(c(Palette::TEXT_MUTED))
                            .child(phoenix_i18n::t!("add_server.no_invite_sub")),
                    ),
            )
            .child(svg().path(phoenix_theme::icons::path("chevron-right")).size(z(18.)).text_color(c(Palette::INTERACTIVE))),
    );
    div().flex().flex_col().child(join_header).child(body).child(
        div()
            .py(z(16.))
            .px(z(24.))
            .bg(c(Palette::BG_SECONDARY))
            .flex()
            .items_center()
            .justify_between()
            .child(back_btn("join-back", Step::Templates, cx))
            .child(
                primary_btn(
                    "join-go",
                    if busy { phoenix_i18n::t!("invite.joining") } else { phoenix_i18n::t!("invite.join") },
                    busy,
                )
                .a11y_button(|| phoenix_i18n::t!("invite.join"))
                .on_click(cx.listener(|a, _, _, cx| invite::join_invite(a, cx))),
            ),
    )
}

pub fn render_modal<H: AddServerHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let inner = render_step(app, window, cx);
    invite::modal("add-server-modal", cx, inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_names_match_locale() {
        assert_eq!(default_server_name("Roxas", true), "Serveur de Roxas");
        assert_eq!(default_server_name("Roxas", false), "Roxas's server");
        assert_eq!(default_server_name("  ", true), "Mon serveur");
        assert_eq!(default_server_name("", false), "My Server");
    }

    #[test]
    fn create_guild_is_a_normal_action_outside_the_write_guard() {
        let src = include_str!("../../phoenix-discord/src/nav.rs");
        let arm = &src[src.find("NavRequest::CreateGuild {").unwrap()..src.find("NavRequest::FetchOnboarding").unwrap()];
        assert!(!arm.contains("guarded_write"));
        assert!(arm.contains("plain_create_guild_body"));
    }

    #[test]
    fn step_transitions_reset_cleanly() {
        reset();
        assert_eq!(current_step(), Step::Templates);
        set_step(Step::Intent);
        assert_eq!(current_step(), Step::Intent);
        set_step(Step::Join);
        assert_eq!(current_step(), Step::Join);
        reset();
        assert_eq!(current_step(), Step::Templates);
    }
}
