use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*,
};
use phoenix_backend::backend::Backend;
use phoenix_backend::types::home::{InvitePreview, NavReply, NavRequest, RelationshipKind};
use phoenix_i18n::t;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, ca, generated::idx, icons, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tag::Tag as _;

use crate::{
    host::FriendsHost,
    requests::invite::invite_code,
    state::{InviteDialog, Overlay},
};

pub use phoenix_ui_kit::guild_icon::guild_icon;

pub trait InviteHost: FriendsHost {
    fn open_add_server(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn guild_channel_ids(&self, guild: Id) -> &[Id];
    fn record_invite(&mut self, guild: Id);
    fn is_lurking(guild: Id) -> bool;
    fn finish_lurking(&mut self, guild: Id, cx: &mut Context<Self>);
    fn guild_removed(&mut self, guild: Id, cx: &mut Context<Self>);
    fn hides_invites(&self) -> bool;
    fn render_join_server(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
    fn render_guild_template(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
}

pub fn open_join_server<H: InviteHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    app.open_add_server(window, cx);
}

pub fn preview_invite<H: InviteHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(input) = &app.nav().invite_input else { return };
    let code = invite_code(&input.read(cx).value());
    if code == app.nav().invite_code {
        return;
    }
    let nav = app.nav_mut();
    nav.invite_code = code.clone();
    nav.invite_preview = None;
    let Some(code) = code else {
        cx.notify();
        return;
    };
    app.nav_request(NavRequest::FetchInvite(code.clone()), cx, move |this, res, _| {
        if this.nav().invite_code.as_deref() != Some(code.as_str()) {
            return;
        }
        this.nav_mut().invite_preview = Some(match res {
            Ok(NavReply::Invite(p)) => Ok(*p),
            Ok(_) => Err(t!("invite.invalid")),
            Err(_) => Err(t!("invite.invalid")),
        });
    });
}

fn has_guild<H: InviteHost>(app: &H, guild: Id) -> bool {
    app.guilds().iter().any(|x| x.id == guild)
}

pub fn join_invite<H: InviteHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(code) = app.nav().invite_code.clone() else {
        app.nav_mut().invite_preview = Some(Err(t!("invite.enter_valid")));
        cx.notify();
        return;
    };
    if let Some(Ok(p)) = &app.nav().invite_preview
        && let Some(g) = p.guild
        && has_guild(app, g)
    {
        app.close_overlay(cx);
        app.select_guild(Some(g), cx);
        return;
    }
    app.nav_mut().busy = true;
    app.nav_request(NavRequest::AcceptInvite(code, "Join Guild"), cx, |this, res, cx| {
        this.nav_mut().busy = false;
        match res {
            Ok(_) => {
                let g = this.nav().invite_preview.as_ref().and_then(|p| p.as_ref().ok()).and_then(|p| p.guild);
                this.close_overlay(cx);
                if let Some(g) = g.filter(|g| has_guild(this, *g)) {
                    this.select_guild(Some(g), cx);
                }
            }
            Err(e) => this.nav_mut().invite_preview = Some(Err(e.0.into())),
        }
    });
    cx.notify();
}

pub fn open_invite_people<H: InviteHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    let channel = app
        .selected_channel()
        .filter(|c| app.channel(*c).is_some_and(|c| c.guild == Some(guild)))
        .or_else(|| {
            app.guild_channel_ids(guild).iter().copied().find(|id| app.channel(*id).is_some_and(|c| c.kind == ChannelKind::Text))
        });
    open_invite_to(app, guild, channel, cx);
}

pub fn open_invite_to<H: InviteHost>(app: &mut H, guild: Id, channel: Option<Id>, cx: &mut Context<H>) {
    let nav = app.nav_mut();
    nav.invite_request = nav.invite_request.wrapping_add(1);
    let request = nav.invite_request;
    app.show_overlay(Overlay::InviteLink(InviteDialog {
        guild, channel, request, copied: false,
        link: channel.is_none().then(|| Err(t!("invite.no_target"))),
        sending: Default::default(), sent: Default::default(), send_error: None,
    }), cx);
    let Some(channel) = channel else { return };
    generate_invite_link(app, channel, request, cx);
}

fn generate_invite_link<H: InviteHost>(app: &mut H, channel: Id, request: u64, cx: &mut Context<H>) {
    app.nav_request(NavRequest::CreateInvite(channel), cx, move |this, res, _| {
        if let Some(Overlay::InviteLink(dialog)) = &mut this.nav_mut().overlay
            && dialog.request == request
        {
            dialog.link = Some(match res {
                Ok(NavReply::Text(link)) if invite_code(&link).is_some() => Ok(link),
                Ok(_) => Err(t!("invite.invalid")),
                Err(e) => Err(t!("invite.create_failed", e = e.0)),
            });
        }
    });
}

pub fn prepare_invite_dialog<H: InviteHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if !matches!(app.nav().overlay, Some(Overlay::InviteLink(_))) || app.nav().invite_friend_search.is_some() {
        return;
    }
    let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(t!("invite.find_friend")));
    let sub = cx.observe(&input, |_, _, cx| cx.notify());
    let nav = app.nav_mut();
    nav.invite_friend_search_sub = Some(sub);
    nav.invite_friend_search = Some(input);
}

fn send_friend_invite<H: InviteHost>(app: &mut H, user: Id, cx: &mut Context<H>) {
    let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay else { return };
    let Some(Ok(link)) = &dialog.link else { return };
    if dialog.sent.contains(&user) || !dialog.sending.insert(user) { return; }
    dialog.send_error = None;
    let request = dialog.request;
    let guild = dialog.guild;
    let text = link.to_string();
    let backend = app.backend().clone();
    cx.spawn(async move |entity, cx| {
        let result = async {
            let dm = backend.open_dm(user).await?;
            backend.send_message(dm, text, None).await
        }.await;
        let _ = entity.update(cx, |app, cx| {
            if result.is_ok() {
                app.record_invite(guild);
            }
            if let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay
                && dialog.request == request
            {
                dialog.sending.remove(&user);
                match result {
                    Ok(_) => { dialog.sent.insert(user); }
                    Err(e) => dialog.send_error = Some(t!("invite.send_failed", error = e.0)),
                }
                cx.notify();
            }
        });
    }).detach();
    cx.notify();
}

pub fn leave_guild<H: InviteHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    app.close_overlay(cx);
    if H::is_lurking(guild) {
        app.finish_lurking(guild, cx);
        return;
    }
    app.nav_request(NavRequest::LeaveGuild { guild, lurking: false }, cx, move |this, res, cx| {
        if res.is_ok() && has_guild(this, guild) {
            this.guild_removed(guild, cx);
        }
    });
}

pub fn modal<H: InviteHost>(id: &'static str, cx: &mut Context<H>, inner: gpui::Div) -> AnyElement {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .bg(ca(0x000000B3))
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|a: &mut H, _, _, cx| a.close_overlay(cx)))
        .child(
            phoenix_ui_kit::a11y::role(div().id("modal-card"), gpui::Role::Dialog)
                .w(z(442.))
                .rounded(z(12.))
                .bg(c(tok(idx::MODAL_BACKGROUND)))
                .border_1()
                .border_color(c(tok(idx::BORDER_NORMAL)))
                .tag(|| "modal-card".into())
                .shadow_lg()
                .overflow_hidden()
                .a11y_named(gpui::Role::Dialog, move || match id {
                    "add-server-modal" => phoenix_i18n::t!("a11y.add_server"),
                    "invite-modal" => phoenix_i18n::t!("a11y.invite_friends"),
                    _ => phoenix_i18n::t!("a11y.join_server"),
                })
                .on_click(|_, _, cx| cx.stop_propagation())
                .relative()
                .child(inner)
                .child(
                    phoenix_ui_kit::a11y::named(div().id("modal-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                        .absolute()
                        .top(z(12.))
                        .right(z(12.))
                        .size(z(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(c(Palette::INTERACTIVE))
                        .hover(|s| s.text_color(c(Palette::TEXT_NORMAL)))
                        .on_click(cx.listener(|a: &mut H, _, _, cx| a.close_overlay(cx)))
                        .child(gpui::svg().path(icons::path("close")).size(z(20.)).text_color(c(Palette::INTERACTIVE))),
                ),
        )
        .into_any_element()
}

fn title(t: impl Into<SharedString>) -> gpui::Div {
    div()
        .px(z(28.))
        .text_size(z(24.))
        .font_weight(FontWeight::BOLD)
        .text_color(c(Palette::TEXT_HEADER))
        .text_center()
        .child(t.into())
}

fn button(id: &'static str, label: impl Into<SharedString>, bg: u32) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(z(38.))
        .px(z(16.))
        .rounded(z(4.))
        .bg(c(bg))
        .text_color(gpui::white())
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .child(label.into())
}

fn footer() -> gpui::Div {
    div().p(z(16.)).bg(c(Palette::BG_SECONDARY)).flex().justify_end().items_center().gap(z(8.))
}

pub fn preview_card(p: &InvitePreview) -> gpui::Div {
    let dot = |col: u32| div().size(z(8.)).rounded_full().bg(c(col));
    div()
        .mt(z(12.))
        .p(z(16.))
        .rounded(z(8.))
        .bg(c(Palette::BG_SECONDARY))
        .flex()
        .items_center()
        .gap(z(16.))
        .child(guild_icon(p.guild_icon.as_ref(), &p.guild_name, 50.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(2.))
                .when_some(p.inviter.clone(), |d, i| {
                    d.child(
                        div()
                            .text_size(z(12.))
                            .text_color(c(Palette::TEXT_MUTED))
                            .child(t!("invite.invited_you", i = i)),
                    )
                })
                .child(
                    div()
                        .text_size(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(Palette::TEXT_HEADER))
                        .text_ellipsis()
                        .child(p.guild_name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .text_size(z(12.))
                        .text_color(c(Palette::TEXT_MUTED))
                        .child(dot(Palette::GREEN))
                        .child(t!("invite.online", n = p.online))
                        .child(div().w(z(8.)))
                        .child(dot(Palette::GREY))
                        .child(t!("invite.members", n = p.members)),
                ),
        )
}

fn invite_dialog<H: InviteHost>(app: &H, dialog: &InviteDialog, cx: &mut Context<H>) -> AnyElement {
    let name = app.guilds().iter().find(|g| g.id == dialog.guild).map(|g| g.name.clone()).unwrap_or_default();
    let target = dialog.channel.and_then(|id| app.channel(id)).map(|ch| ch.name.clone());
    let query = app.nav().invite_friend_search.as_ref().map(|input| input.read(cx).value().trim().to_lowercase()).unwrap_or_default();
    let mut friends: Vec<_> = app.nav().relationships.iter()
        .filter(|rel| rel.kind == RelationshipKind::Friend)
        .filter_map(|rel| app.user(rel.user).map(|user| (rel, user)))
        .filter(|(rel, user)| user.name.to_lowercase().contains(&query) || user.display_name.to_lowercase().contains(&query)
            || rel.nickname.as_ref().is_some_and(|name| name.to_lowercase().contains(&query)))
        .collect();
    friends.sort_by_cached_key(|(rel, user)| rel.nickname.as_ref().unwrap_or(&user.display_name).to_lowercase());
    let can_send = matches!(dialog.link.as_ref(), Some(Ok(_)));
    let friend_list = div().id("invite-friends-list").max_h(z(320.)).overflow_y_scroll().flex().flex_col()
        .when(friends.is_empty(), |d| d.child(div().py(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(t!("invite.no_friends"))))
        .children(friends.into_iter().map(|(rel, user)| {
            let id = user.id;
            let sent = dialog.sent.contains(&id);
            let sending = dialog.sending.contains(&id);
            let active = can_send && !sent && !sending;
            div().id(("invite-friend", id.0)).flex().items_center().gap(z(10.)).py(z(5.))
                .child(phoenix_ui_kit::avatar::avatar(Some(user), 32.))
                .child(div().flex_1().min_w_0().flex().flex_col()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_ellipsis().overflow_hidden()
                        .child(rel.nickname.clone().unwrap_or_else(|| user.display_name.clone())))
                    .child(div().text_xs().text_color(c(Palette::TEXT_MUTED)).text_ellipsis().overflow_hidden().child(user.name.clone())))
                .child(controls::button(("send-friend-invite", id.0),
                    if sent { t!("invite.sent") } else if sending { t!("invite.sending") } else { t!("invite.send") },
                    BtnKind::Secondary)
                    .when(active, |b| b.on_click(cx.listener(move |app: &mut H, _, _, cx| send_friend_invite(app, id, cx))))
                    .when(!active, |b| b.opacity(0.55)))
        }));
    let shown = match &dialog.link {
        Some(Ok(_)) if app.hides_invites() => t!("streamer.invite_hidden"),
        Some(Ok(link)) | Some(Err(link)) => link.clone(),
        None => t!("invite.creating"),
    };
    let inner = div().p(z(18.)).flex().flex_col().gap(z(12.))
        .child(div().pr(z(28.)).text_size(z(19.)).font_weight(FontWeight::BOLD).child(t!("invite.friends_to", name = name)))
        .when_some(target, |d, channel| d.child(div().text_sm().text_color(c(Palette::TEXT_MUTED)).child(t!("invite.target", channel = channel))))
        .when_some(app.nav().invite_friend_search.clone(), |d, input| d.child(phoenix_modals_ui::card::input_box(&input)))
        .child(friend_list)
        .when_some(dialog.send_error.clone(), |d, error| d.child(div().text_sm().text_color(c(Palette::NOTIFICATION)).child(error)))
        .child(div().pt(z(10.)).border_t_1().border_color(c(Palette::BORDER_MUTED)).text_sm().font_weight(FontWeight::SEMIBOLD).child(t!("invite.or_send")))
        .child(div().px(z(6.)).py(z(4.)).rounded(z(6.)).bg(c(Palette::BG_TERTIARY)).flex().items_center().gap(z(8.))
            .child(div().flex_1().min_w_0().text_sm().text_ellipsis().overflow_hidden().child(shown))
            .child(button("copy-invite", if dialog.copied { t!("invite.copied") } else { t!("common.copy") }, Palette::BLURPLE)
                .h(z(32.)).when(can_send, |b| b.on_click(cx.listener(|app: &mut H, _, _, cx| {
                    if let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay
                        && let Some(Ok(link)) = &dialog.link
                    {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.to_string()));
                        dialog.copied = true;
                        cx.notify();
                    }
                }))).when(!can_send, |b| b.opacity(0.55))))
        .when(can_send, |d| d.child(div().text_xs().text_color(c(Palette::TEXT_MUTED)).child(t!("invite.expires"))));
    modal("invite-modal", cx, inner)
}

pub fn render<H: InviteHost>(app: &H, ov: &Overlay, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    match ov {
        Overlay::JoinServer => app.render_join_server(window, cx),
        Overlay::GuildTemplate => app.render_guild_template(window, cx),
        Overlay::InviteLink(dialog) => invite_dialog(app, dialog, cx),
        Overlay::LeaveGuild(g) => {
            let g = *g;
            let name = app.guilds().iter().find(|x| x.id == g).map(|x| x.name.clone()).unwrap_or_default();
            let (e1, e2) = (cx.entity(), cx.entity());
            phoenix_ui_kit::modal::confirm(phoenix_ui_kit::modal::Confirm {
                title: t!("invite.leave_title", name = name.clone()),
                body: vec![t!("invite.leave_body", name = name).into_any_element()],
                confirm_label: t!("menu.leave_server"),
                danger: true,
                on_confirm: std::rc::Rc::new(move |_, cx| e1.update(cx, |a, cx| leave_guild(a, g, cx))),
                on_cancel: std::rc::Rc::new(move |_, cx| e2.update(cx, |a, cx| a.close_overlay(cx))),
            })
        }
        Overlay::Stub(what) => {
            let inner = div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .p(z(16.))
                        .flex()
                        .flex_col()
                        .gap(z(8.))
                        .child(title(what.clone()))
                        .child(
                            div()
                                .text_size(z(14.))
                                .text_color(c(Palette::TEXT_MUTED))
                                .text_center()
                                .child(t!("invite.stub")),
                        ),
                )
                .child(
                    footer().child(
                        button("stub-ok", t!("common.okay"), Palette::BLURPLE)
                            .on_click(cx.listener(|a: &mut H, _, _, cx| a.close_overlay(cx))),
                    ),
                );
            modal("stub-modal", cx, inner)
        }
        Overlay::Topic(_) => div().into_any_element(),
    }
}
