use gpui::{AnyElement, ClipboardItem, Context, IntoElement, KeyDownEvent, ParentElement, SharedString, Styled, WeakEntity, Window, div, prelude::*};
use gpui_component::Sizable as _;
use phoenix_host::AppHost;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, fz, generated::idx, tok, z};
use phoenix_ui_kit::{
    context_menu::{self, MenuItem},
    tag::Tag as _,
};

use crate::{
    composer::{TEXT_AREA_W, TEXT_LIFT, can_create_poll, text_pad_y},
    rich_input::Area,
    tk,
};

thread_local! {
    static ATTACH_BTN: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
}

pub type MenuAction<H> = fn(&mut H, Id, &mut Window, &mut Context<H>);

pub fn can_attach<H: AppHost>(host: &H) -> bool {
    let guild = host.selected_channel().and_then(|ch| host.channel(ch)).and_then(|c| c.guild);
    guild.is_none() || (host.has_permission(guild, 1 << 15) && host.has_permission(guild, 1 << 11))
}

pub fn can_start_thread<H: AppHost>(host: &H, ch: Id) -> bool {
    host.channel(ch).is_some_and(|c| c.guild.is_some() && matches!(c.kind, ChannelKind::Text | ChannelKind::Announcement))
}

pub fn can_poll<H: AppHost>(host: &H, ch: Id) -> bool {
    use phoenix_backend::backend::Backend;
    let backend = &**host.backend();
    let guild_permissions = host.channel(ch).and_then(|c| c.guild).map(|id| <H::Backend as Backend>::guild_permissions(backend, id));
    can_create_poll(<H::Backend as Backend>::channel_permissions(backend, ch), guild_permissions)
}

pub struct AttachMenu<H: 'static> {
    pub entity: WeakEntity<H>,
    pub channel: Id,
    pub close: fn(&mut H),
    pub double_click: fn(&mut H, &mut Context<H>),
}

impl<H: 'static> AttachMenu<H> {
    pub fn new(channel: Id, close: fn(&mut H), double_click: fn(&mut H, &mut Context<H>), cx: &mut Context<H>) -> Self {
        Self { entity: cx.entity().downgrade(), channel, close, double_click }
    }

    pub fn act(&self, f: MenuAction<H>) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
        let (e, ch, close) = (self.entity.clone(), self.channel, self.close);
        move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut gpui::App| {
            let _ = e.update(cx, |a, cx| {
                close(a);
                f(a, ch, w, cx);
                cx.notify();
            });
        }
    }

    pub fn item(&self, label: SharedString, icon: &str, f: MenuAction<H>) -> MenuItem {
        MenuItem::action(label, Some(phoenix_theme::icons::path(icon)), self.act(f))
    }

    pub fn render(self, items: Vec<MenuItem>) -> Option<AnyElement> {
        let b = ATTACH_BTN.with(|c| c.get())?;
        let Self { entity: e, close, double_click, .. } = self;
        let toggle = {
            let e = e.clone();
            move |ev: &gpui::MouseDownEvent, _: &mut Window, cx: &mut gpui::App| {
                cx.stop_propagation();
                let count = ev.click_count;
                let _ = e.update(cx, |a, cx| {
                    close(a);
                    context_menu::reset_state();
                    if count >= 2 {
                        double_click(a, cx);
                    }
                    cx.notify();
                });
            }
        };
        let dismiss: context_menu::Dismiss = std::rc::Rc::new(move |_, cx| {
            let _ = e.update(cx, |a, cx| {
                close(a);
                cx.notify();
            });
        });
        let pos = gpui::point(b.origin.x, b.origin.y - z(8.));
        let hit = gpui::deferred(
            gpui::anchored()
                .position(b.origin)
                .child(div().id("attach-menu-toggle").w(b.size.width).h(b.size.height).occlude().on_mouse_down(gpui::MouseButton::Left, toggle)),
        )
        .with_priority(11);
        Some(
            div()
                .child(context_menu::render_anchored(pos, gpui::Anchor::BottomLeft, items, dismiss))
                .child(hit)
                .into_any_element(),
        )
    }
}

pub fn attach_button(button: gpui::Stateful<gpui::Div>, blocked: bool) -> gpui::Div {
    div().pl(z(15.)).h(z(56.)).flex().items_center().when(blocked, |d| d.invisible()).child(div().px(z(14.)).child(
        div()
            .relative()
            .ml(z(-16.))
            .mr(z(10.))
            .child(button)
            .child(
                gpui::canvas(|b, _, _| ATTACH_BTN.with(|c| c.set(Some(b))), |_, _, _, _| ())
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            ),
    ))
}

pub struct Input<H: 'static> {
    pub area: Area,
    pub label: SharedString,
    pub blocked: bool,
    pub empty: bool,
    pub on_context: fn(&Area, &mut Window),
    pub on_paste: fn(&mut H, &ClipboardItem, &mut Context<H>) -> bool,
}

pub fn input<H: AppHost>(i: Input<H>, cx: &mut Context<H>) -> gpui::Div {
    let Input { area, label, blocked, empty, on_context, on_paste } = i;
    div()
        .flex_1()
        .min_w_0()
        .relative()
        .pt(z(text_pad_y() - TEXT_LIFT))
        .pb(z(text_pad_y() + TEXT_LIFT))
        .text_size(fz(16.))
        .line_height(fz(22.))
        .text_color(c(Palette::TEXT_NORMAL))
        .node("textbox", || "composer-input".into())
        .child(
            crate::format_bar::track(div().mx(z(-4.)).key_context("Composer"), &area)
                .child(
                gpui_component::input::Textarea::new(&area)
                    .aria_label(label.clone())
                    .token(crate::rich_input::render_token)
                    .context_menu({
                        let area = area.clone();
                        move |_, w, _| {
                            on_context(&area, w);
                            gpui_component::native_menu::NativeMenu::new()
                        }
                    })
                    .on_paste({
                        let this = cx.entity().downgrade();
                        move |item, _, cx| this.update(cx, |a, cx| on_paste(a, item, cx)).unwrap_or(false)
                    })
                    .appearance(false)
                    .bordered(false)
                    .xsmall()
                    .text_size(fz(16.))
                    .line_height(fz(22.))
                    .disabled(blocked),
            ),
        )
        .when(empty, |d| {
            d.child(
                div()
                    .absolute()
                    .top(z(text_pad_y() - TEXT_LIFT))
                    .h(fz(22.))
                    .left_0()
                    .right(z(10.))
                    .flex()
                    .items_center()
                    .text_color(tk(idx::CHANNEL_TEXT_AREA_PLACEHOLDER))
                    .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(phoenix_ui_kit::bidi::label(label))),
            )
        })
}

pub fn apps_button<H: 'static>(probe: impl IntoElement, on_click: fn(&mut H, &mut Window, &mut Context<H>), cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    use phoenix_ui_kit::{hover::key, hover::track, hover_icon};
    let ic = c(Palette::INTERACTIVE);
    let k = key(("composer-btn", "apps"));
    phoenix_ui_kit::focus_ring::ring_inset(
        phoenix_ui_kit::a11y::named(track(div().id("apps"), k), gpui::Role::Button, || phoenix_i18n::t!("launcher.apps"))
            .relative()
            .size(z(32.))
            .rounded(z(8.))
            .node("button", || "composer-apps".into())
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .group("apps")
            .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
            .child(hover_icon::icon(
                k,
                phoenix_theme::icons::lottie_icons::Lottie::Activities,
                false,
                20. * phoenix_theme::zoom(),
                (ic, c(tok(idx::INTERACTIVE_TEXT_HOVER))),
                || {
                    gpui::svg()
                        .path(phoenix_theme::icons::path("apps"))
                        .size(z(20.))
                        .flex_none()
                        .text_color(ic)
                        .group_hover("apps", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
                        .id("g")
                        .group_active("apps", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))
                        .into_any_element()
                },
            ))
            .child(probe)
            .on_click(cx.listener(move |a, _, w, cx| {
                hover_icon::clicked(k);
                on_click(a, w, cx)
            })),
        k,
        8.,
        -4.,
        4.,
    )
}

pub fn actions<H: 'static>(blocked: bool, buttons: Vec<AnyElement>, send: Option<AnyElement>) -> gpui::Div {
    div()
        .when(blocked, |d| d.invisible())
        .mr(z(12.))
        .h(z(56.))
        .flex()
        .gap(z(8.))
        .items_center()
        .children(buttons)
        .when_some(send, |d, send| d.child(div().w(z(1.)).h(fz(22.)).bg(tk(idx::BORDER_NORMAL))).child(send))
}

pub struct Frame<H: 'static> {
    pub focused: bool,
    pub above: Vec<AnyElement>,
    pub typing: AnyElement,
    pub banners: Vec<AnyElement>,
    pub has_banner: bool,
    pub counter: Option<i64>,
    pub on_key: fn(&mut H, &str, &mut Window, &mut Context<H>) -> bool,
    pub voice_bar: Option<AnyElement>,
    pub attach: Option<gpui::Div>,
    pub input: gpui::Div,
    pub actions: gpui::Div,
}

pub const COMPOSER_BORDER: f32 = 2. / 3.;

pub fn frame<H: AppHost>(f: Frame<H>, cx: &mut Context<H>) -> gpui::Div {
    let Frame { focused, above, typing, banners, has_banner, counter, on_key, voice_bar, attach, input, actions } = f;
    let inset = phoenix_theme::space::xs();
    div().flex_none().relative().flex().flex_col().gap(z(8.)).children(above).child(
        div()
            .relative()
            .px(z(inset))
            .mb(z(inset))
            .child(div().absolute().top(z(-24.)).left_0().right_0().child(typing))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(z(8.))
                    .map(|mut d| {
                        let w: gpui::AbsoluteLength = z(COMPOSER_BORDER).into();
                        d.style().border_widths = gpui::EdgesRefinement { top: Some(w), right: Some(w), bottom: Some(w), left: Some(w) };
                        d
                    })
                    .border_color(tk(idx::BORDER_MUTED))
                    .bg(phoenix_theme::client_theme::fixed_bg(tok(idx::CHAT_BACKGROUND_DEFAULT)))
                    .tag(|| "composer".into())
                    .relative()
                    .children(phoenix_theme::client_theme::fixed_layer(phoenix_theme::client_theme::Level::Highest, z(7.)))
                    .when(focused, |d| d.child(phoenix_ui_kit::focus_ring::ring_box(8., 0., 0.)))
                    .child(crate::row::width_probe(&TEXT_AREA_W))
                    .children(banners)
                    .child(
                        div()
                            .id("composer")
                            .min_h(z(56.))
                            .when(has_banner, |d| d.rounded_b(z(8.)))
                            .relative()
                            .when_some(counter, |d, remaining| d.child(crate::composer_bars::char_counter(remaining)))
                            .flex()
                            .items_start()
                            .capture_key_down(cx.listener(move |a, ev: &KeyDownEvent, w, cx| {
                                let k = &ev.keystroke;
                                if k.modifiers.number_of_modifiers() == 0 && on_key(a, &k.key, w, cx) {
                                    cx.stop_propagation();
                                }
                            }))
                            .when_some(voice_bar, |d, bar| d.child(bar))
                            .children(attach)
                            .child(input)
                            .child(actions),
                    ),
            ),
    )
}
