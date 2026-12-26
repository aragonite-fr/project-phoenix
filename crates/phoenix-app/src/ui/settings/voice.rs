use std::sync::Arc;

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div};

use crate::app::PhoenixApp;
use crate::theme::{c, generated::idx, tok, z};

type Cx<'a> = Context<'a, PhoenixApp>;
pub(crate) type OnSlide = phoenix_settings_ui::slider::OnSlide<PhoenixApp>;
pub(crate) use phoenix_settings_ui::slider::slider;
pub use phoenix_settings_ui::voice_page::{VoicePageHost, live_level, quick_mic_test, stop_quick_mic_test};
use phoenix_settings_ui::voice_page as vp;
use phoenix_settings_ui::voice_sounds as vs;

impl VoicePageHost for PhoenixApp {
    fn voice_connected(&self) -> bool {
        self.voice.status == crate::voice::VoiceStatus::Connected
    }

    fn noise_popout_open(&self) -> bool {
        crate::ui::voice_panel::noise_popout_open(self)
    }

    fn ptt_recording() -> bool {
        crate::voice::ptt::is_recording()
    }

    fn camera_image(frame: Option<phoenix_voice::media::VideoFrame>) -> Option<Arc<gpui::RenderImage>> {
        crate::ui::call_view::mirrored_image(frame)
    }

    fn media_failure(failure: &crate::voice::MediaFailure) {
        crate::ui::voice_panel::media_failure_modal(failure, false);
    }

    fn is_lurking(guild: crate::model::Id) -> bool {
        crate::ui::join_flow::is_lurking(guild)
    }

    fn ensure_soundboard_loaded(&self, cx: &mut Cx) {
        crate::ui::pickers::soundboard::ensure_loaded(self, cx);
    }

    fn sound_catalog(cx: &gpui::App) -> phoenix_settings_ui::voice_sounds::SoundCatalog<'_> {
        let s = &cx.global::<crate::ui::pickers::Pickers>().soundboard;
        phoenix_settings_ui::voice_sounds::SoundCatalog { defaults: s.defaults.as_deref().unwrap_or_default(), guild_sounds: &s.guild_sounds, loading: s.loading }
    }
}

pub fn render(app: &PhoenixApp, cx: &mut Cx) -> Div {
    vp::render_top(app, cx).child(super::pages::render(app, LOWER, cx))
}

use super::pages::{B, Bind};

static LOWER: &[B] = &[
    B::Custom("sp.vo.profile", vp::profile_row::<PhoenixApp>),
    B::Custom("sp.vo.ptt", vp::ptt_row::<PhoenixApp>),
    B::Expand(
        "vo-adv",
        "sp.vo.adv",
        "sp.vo.adv_d",
        &[
            B::Custom("voice.agc", vp::agc_row::<PhoenixApp>),
            B::Custom("voice.vad_krisp", vp::vad_krisp_row::<PhoenixApp>),
            B::Switch("vo-suggest", "sp.vo.suggest", "sp.vo.suggest_d", Bind::Pref(true)),
            B::Switch("vo-silent", "sp.vo.silent", "sp.vo.silent_d", Bind::Pref(true)),
            B::Switch("vo-switch-warn", "sp.vo.switch_warn", "sp.vo.switch_warn_d", Bind::Pref(true)),
            B::Switch("vo-qos", "sp.vo.qos", "sp.vo.qos_d", Bind::Pref(false)),
        ],
    ),
    B::Custom("", vp::adv_divider::<PhoenixApp>),
    B::Title("sp.vo.t2"),
    B::Custom("sp.vo.test_video", vp::camera_preview::<PhoenixApp>),
    B::Switch("vo-always-preview", "sp.vo.always_preview", "sp.vo.always_preview_d", Bind::Proto),
    B::Custom("sp.vo.camera", vs::camera_select::<PhoenixApp>),
    B::Custom("sp.vo.bg", vp::backgrounds::<PhoenixApp>),
    B::Divider,
    B::Title("sp.vo.t3"),
    B::Switch("vo-stream-preview", "sp.vo.stream_preview", "sp.vo.stream_preview_d", Bind::Proto),
    B::Expand(
        "vo-stream-adv",
        "sp.vo.stream_adv",
        "sp.vo.stream_adv_d",
        &[B::Custom("sp.vo.stream_att", vp::stream_attenuation::<PhoenixApp>), B::Custom("sp.vo.stream_att_force", vp::stream_strength::<PhoenixApp>)],
    ),
    B::Divider,
    B::Title("sp.vo.sounds"),
    B::Custom("sp.snd.deafen", voice_sounds),
    B::Related("bell", "settings.page.notifications", "sp.vo.sounds_d", super::Page::Notifications),
    B::Divider,
    B::Title("settings.sub.soundboard"),
    B::Custom("soundboard.volume", vs::soundboard_settings::<PhoenixApp>),
];

fn voice_sounds(app: &PhoenixApp, cx: &mut Cx) -> AnyElement {
    let notice = (!app.prefs.local.notification_sounds).then(|| {
        div()
            .p(z(8.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .text_size(z(14.))
            .line_height(z(18.))
            .text_color(c(tok(idx::TEXT_DEFAULT)))
            .child(crate::t!("sp.snd.off_notice"))
    });
    div().flex().flex_col().gap(z(10.)).children(notice).child(super::pages::render(app, super::pages::VOICE_SOUNDS, cx)).into_any_element()
}


#[cfg(test)]
mod background_tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use phoenix_voice::media::effects::Effect;
    use phoenix_voice_session::prefs::{VideoBackground, prefs};

    use crate::{
        app::PhoenixApp,
        backend::{Backend, Credentials},
        mock::MockBackend,
    };

    fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
        cx.run_until_parked();
        let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not on screen"));
        cx.simulate_click(bounds.center(), gpui::Modifiers::default());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn clicking_a_background_tile_saves_it_and_arms_the_effect(cx: &mut gpui::TestAppContext) {
        let mock = MockBackend::synchronous();
        let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(mock), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                crate::ui::settings::open(app, cx);
                app.settings.as_mut().unwrap().page = crate::ui::settings::Page::VoiceVideo;
                cx.notify();
            })
            .unwrap();
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(6000.)));
        let chosen = || {
            let effect = phoenix_voice_session::background::effect();
            let effect = effect.lock().unwrap().clone();
            (prefs().lock().video_background, effect)
        };
        let shows = |cx: &mut gpui::VisualTestContext, rgba: [u8; 4]| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                cx.run_until_parked();
                if let (VideoBackground::Custom, Effect::Image(image)) = chosen()
                    && image.data[..4] == rgba
                {
                    break;
                }
                assert!(Instant::now() < deadline, "the custom background never showed {rgba:?}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let picked = phoenix_api::paths::sandbox_root().unwrap().join("picked.png");
        std::fs::create_dir_all(picked.parent().unwrap()).unwrap();

        click(&mut cx, "vo-bg-1");
        assert!(matches!(chosen(), (VideoBackground::Blur, Effect::Blur)));
        for rgba in [[255, 0, 0, 255], [0, 0, 255, 255]] {
            image::RgbaImage::from_pixel(64, 36, image::Rgba(rgba)).save(&picked).unwrap();
            click(&mut cx, "vo-bg-2");
            assert!(cx.did_prompt_for_paths());
            let path = picked.clone();
            cx.simulate_path_prompt_response(move |_| Some(vec![path]));
            shows(&mut cx, rgba);
        }
        click(&mut cx, "vo-bg-3");
        assert!(matches!(chosen(), (VideoBackground::Preset(1), Effect::Image(_))));
        click(&mut cx, "vo-bg-0");
        assert!(matches!(chosen(), (VideoBackground::None, Effect::None)));
    }

    #[gpui::test]
    fn the_video_test_survives_slow_frames_and_stops_with_the_page(cx: &mut gpui::TestAppContext) {
        let mock = MockBackend::synchronous();
        let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
        cx.update(gpui_component::init);
        prefs().lock().camera_device = Some(phoenix_voice::media::camera::TEST_PATTERN.to_owned());
        let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(mock), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                crate::ui::settings::open(app, cx);
                app.settings.as_mut().unwrap().page = crate::ui::settings::Page::VoiceVideo;
                cx.notify();
            })
            .unwrap();
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(6000.)));

        click(&mut cx, "vo-test-video");
        for _ in 0..2 {
            std::thread::sleep(Duration::from_millis(2200));
            assert!(cx.update(|w, cx| w.simulate_next_frame(cx)) > 0, "the preview stopped asking for frames");
            cx.run_until_parked();
            assert!(phoenix_voice_session::call::video_test_running(), "a slow frame stopped the camera");
            assert!(cx.debug_bounds("vo-preview").is_some(), "the preview is not on screen");
        }

        window
            .update(&mut cx, |app, _, cx| {
                app.settings = None;
                cx.notify();
            })
            .unwrap();
        for _ in 0..2 {
            cx.update(|w, cx| w.simulate_next_frame(cx));
            cx.run_until_parked();
        }
        assert!(!phoenix_voice_session::call::video_test_running(), "the camera outlived the page");
    }
}
