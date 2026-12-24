use phoenix_ui_kit::a11y::A11yExt as _;
use std::marker::PhantomData;

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::types::synced::SettingsPatch;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};

use crate::blocks::{B, Bind, Pick, desc_text, eid, get_pick, item, set_pick, title_text, tr};
use crate::dropdown::dropdown_with;
use crate::host::SettingsHost;
use crate::state::Page;

const SHOW_BLOCK: &[&str] = &["sp.cs.show", "sp.cs.blur", "sp.cs.block"];

pub struct Pages<H>(PhantomData<H>);

impl<H: SettingsHost> Pages<H> {
    pub const PRIVACY: &'static [B<H>] = &[
        B::Title("sp.cs.t1"),
        B::Custom("sp.cs.sensitive", content_filters::<H>),
        B::Switch("age-cmds", "sp.cs.age_cmds", "sp.cs.age_cmds_d", Bind::Proto),
        B::Switch("age-ios", "sp.cs.age_ios", "sp.cs.age_ios_d", Bind::Proto),
        B::Related("image", "settings.page.appearance", "sp.cs.appearance_d", Page::Appearance),
        B::Divider,
        B::Title("sp.cs.t2"),
        B::Radios("spam", "sp.cs.spam", "sp.cs.spam_d", &[("sp.cs.spam_all", ""), ("sp.cs.spam_nf", ""), ("sp.cs.spam_none", "")], Pick::Proto),
        B::Divider,
        B::Title("sp.cs.t3"),
        B::Switch(
            "server-dms",
            "sp.cs.dms",
            "sp.cs.dms_d",
            Bind::Synced(|s| s.allow_server_dms, SettingsPatch::AllowServerDms),
        ),
        B::Switch("msg-requests", "sp.cs.requests", "sp.cs.requests_d", Bind::Proto),
        B::Divider,
        B::Title("sp.cs.t4"),
        B::Lead("sp.cs.t4_d"),
        B::Legend("sp.cs.fr_from"),
        B::Switch("fr-everyone", "sp.cs.fr_everyone", "", Bind::Proto),
        B::Switch("fr-fof", "sp.cs.fr_fof", "", Bind::Proto),
        B::Switch("fr-members", "sp.cs.fr_members", "sp.cs.fr_members_d", Bind::Proto),
        B::Switch("fr-msg", "sp.cs.fr_msg", "sp.cs.fr_msg_d", Bind::Proto),
        B::Divider,
        B::Title("sp.cs.t5"),
        B::Lead("sp.cs.t5_d"),
        B::Switch("game-dms", "sp.cs.game_dms", "sp.cs.game_dms_d", Bind::Proto),
        B::Radios("ingame", "sp.cs.ingame", "sp.cs.ingame_d", &[("sp.cs.ig_all", ""), ("sp.cs.ig_players", ""), ("sp.cs.ig_none", "")], Pick::Proto),
        B::Related("apps", "sp.cs.authorized", "sp.cs.authorized_d", Page::Connections),
        B::Divider,
        B::Title("sp.cs.t6"),
        B::Lead("sp.cs.t6_d"),
        B::Custom("sp.cs.blocked", |_, _| {
            item(tr("sp.cs.blocked"), Some(desc_text(tr("sp.cs.blocked_d")).into_any_element()), None, false).into_any_element()
        }),
    ];

    pub const NOTIFICATIONS: &'static [B<H>] = &[
        B::Title("sp.no.t1"),
        B::Switch(
            "desktop-notif",
            "sp.no.desktop",
            "sp.no.desktop_d",
            Bind::Local(|p| p.desktop_notifications, |p, v| p.desktop_notifications = v),
        ),
        B::Legend("sp.no.when"),
        B::Switch("n-stream", "sp.no.stream", "", Bind::Proto),
        B::Switch("n-anniv", "sp.no.anniv", "", Bind::Proto),
        B::Switch("n-online", "sp.no.online", "", Bind::Proto),
        B::Switch("n-event", "sp.no.event", "", Bind::Proto),
        B::Switch("n-profile", "sp.no.profile", "", Bind::Proto),
        B::Select("n-react", "sp.no.react", "", &["sp.no.r_all", "sp.no.r_dm", "sp.no.r_never"], Pick::Proto),
        B::Divider,
        B::Title("sp.no.t2"),
        B::Sound("snd-msg", "sp.no.msg"),
        B::Sound("snd-msg-cur", "sp.no.msg_cur"),
        B::Sound("snd-ring", "sp.no.ring"),
        B::Switch(
            "notif-sounds",
            "sp.no.mute_all",
            "sp.no.mute_all_d",
            Bind::Local(|p| !p.notification_sounds, |p, v| p.notification_sounds = !v),
        ),
        B::Related("speaker", "settings.page.voice_video", "sp.no.voice_d", Page::VoiceVideo),
        B::Divider,
        B::Title("sp.no.t3"),
        B::Switch("badge", "sp.no.badge", "sp.no.badge_d", Bind::Pref(true)),
        B::Divider,
        B::Title("sp.no.t4"),
        B::Switch("e-comm", "sp.no.e_comm", "sp.no.e_comm_d", Bind::Proto),
        B::Switch("e-social", "sp.no.e_social", "sp.no.e_social_d", Bind::Proto),
        B::Switch("e-news", "sp.no.e_news", "sp.no.e_news_d", Bind::Proto),
        B::Switch("e-tips", "sp.no.e_tips", "sp.no.e_tips_d", Bind::Proto),
        B::Switch("e-recs", "sp.no.e_recs", "sp.no.e_recs_d", Bind::Proto),
        B::Custom("sp.no.unsub", unsubscribe_marketing::<H>),
        B::Divider,
        B::Title("sp.no.t5"),
        B::Expand(
            "notif-adv",
            "sp.no.adv",
            "sp.no.adv_d",
            &[
                B::Select(
                    "push-delay",
                    "sp.no.push",
                    "sp.no.push_d",
                    &["sp.no.min1", "sp.no.min2", "sp.no.min3", "sp.no.min4", "sp.no.min5", "sp.no.min6", "sp.no.min7", "sp.no.min8", "sp.no.min9", "sp.no.min10"],
                    Pick::Proto,
                ),
                B::Switch("tts", "sp.no.tts", "sp.no.tts_d", Bind::Proto),
                B::Radios("read-all", "sp.no.read_all", "sp.no.read_all_d", &[("sp.no.ra_all", ""), ("sp.no.ra_cur", ""), ("sp.no.r_never", "")], Pick::Pref(2)),
            ],
        ),
    ];
}

fn content_filters<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    const TABS: [(&str, &str); 2] = [("sp.cs.tab_sexual", "sp.cs.tab_sexual_d"), ("sp.cs.tab_violent", "sp.cs.tab_violent_d")];
    const ROWS: [[(&str, &str, usize); 3]; 2] = [
        [("cf-friends", "sp.cs.f_friends", 0), ("cf-others", "sp.cs.f_others", 2), ("cf-servers", "sp.cs.f_servers", 0)],
        [("cfv-friends", "sp.cs.f_friends", 0), ("cfv-others", "sp.cs.f_others", 1), ("cfv-servers", "sp.cs.f_servers", 0)],
    ];
    const ICONS: [&str; 3] = ["chat/eye", "blur", "deny"];
    let tab = get_pick(app, "cf-tab", Pick::Ui(0)).min(1);
    let hair = phoenix_ui_kit::viewport::hairline_css();
    let header = div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(title_text(tr("sp.cs.sensitive")))
        .child(crate::widgets::linked_desc(format!("{} [{}]", tr("sp.cs.sensitive_d"), tr("sp.learn_more")).into()));
    let tabs = div().w(z(226.)).flex_none().pt(z(12.)).flex().flex_col().gap(z(20.)).children(TABS.iter().enumerate().map(|(i, (t, _))| {
        let on = i == tab;
        div()
            .id(eid(format!("cf-tab-{i}")))
            .a11y_selected(gpui::Role::Tab, on, || tr(t))
            .h(z(40.))
            .px(z(10.))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(z(16.))
            .line_height(z(20.))
            .when(on, |d| d.ml(z(-1.)).border_l_2().border_color(c(tok(idx::TEXT_BRAND))).text_color(c(tok(idx::TEXT_BRAND))))
            .when(!on, |d| {
                d.border_l_1()
                    .border_color(c(tok(idx::BORDER_SUBTLE)))
                    .text_color(c(tok(idx::TEXT_SUBTLE)))
                    .hover(|s| s.text_color(c(tok(idx::TEXT_DEFAULT))))
            })
            .on_click(cx.listener(move |a, _, _, cx| set_pick(a, "cf-tab", Pick::Ui(0), i, cx)))
            .child(tr(t))
    }));
    let opts: Vec<SharedString> = SHOW_BLOCK.iter().map(|o| tr(o)).collect();
    let rows = ROWS[tab].iter().map(|&(id, label, def)| {
        let pk = if phoenix_backend::types::synced_map::entry(id).is_some() { Pick::Proto } else { Pick::Ui(def) };
        let cur = get_pick(app, id, pk).min(2);
        let field = div()
            .id(eid(format!("sel-{id}")))
            .h(z(40.))
            .pl(z(12.))
            .pr(z(8.))
            .flex()
            .items_center()
            .gap(z(8.))
            .rounded(z(8.))
            .cursor_pointer()
            .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(z(8.))
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .child(gpui::svg().path(phoenix_theme::icons::path(ICONS[cur])).size(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))))
                    .child(opts[cur].clone()),
            )
            .child(gpui::svg().path("icons/chevron.svg").size(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))));
        let dd = dropdown_with(app, id, tr(label), field, opts.clone(), cur, z(140.).into(), false, move |a, i, cx| set_pick(a, id, pk, i, cx), cx);
        div()
            .h(z(48. + hair))
            .py(z(4.))
            .flex()
            .items_center()
            .border_b(z(hair))
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .child(div().flex_1().min_w_0().child(title_text(tr(label))))
            .child(dd)
    });
    let panel = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(div().flex().flex_col().children(rows))
        .child(div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(tr(TABS[tab].1)));
    div()
        .py(z(phoenix_theme::space::xs()))
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(header)
        .child(div().flex().gap(z(48.)).child(tabs).child(panel))
        .into_any_element()
}

fn unsubscribe_marketing<H: SettingsHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let any_on = phoenix_backend::types::synced_map::MARKETING_EMAILS.iter().any(|id| app.prefs().synced.flag(id));
    let btn = controls::button(eid("act-sp.no.unsub"), tr("sp.no.unsub_b"), BtnKind::Secondary)
        .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
        .when(!any_on, |b| b.opacity(0.5))
        .when(any_on, |b| b.on_click(cx.listener(|a, _, _, cx| a.save_settings(SettingsPatch::UnsubscribeMarketing, cx))))
        .into_any_element();
    item(tr("sp.no.unsub"), None, Some(btn), false).into_any_element()
}
