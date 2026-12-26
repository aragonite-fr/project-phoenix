use gpui::{Div, FontWeight, ParentElement, SharedString, Styled, div};
use phoenix_i18n::t;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_voice_session::background::PRESET_URLS;
use phoenix_voice_session::prefs::{VideoBackground, VoicePrefs};

pub fn top_rows(q: &str) -> [bool; 3] {
    let hit = |k: &str| t!(k).to_lowercase().contains(q);
    if q.is_empty() || hit("sp.vo.t1") || hit("settings.page.voice_video") {
        return [true; 3];
    }
    [hit("voice.input_device") || hit("voice.output_device"), hit("voice.input_volume") || hit("voice.output_volume"), hit("voice.mic_test")]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoiseMode {
    Rnnoise,
    Standard,
    Off,
}

impl NoiseMode {
    pub const ALL: [Self; 3] = [Self::Rnnoise, Self::Standard, Self::Off];

    pub fn effective(p: &VoicePrefs) -> Self {
        let processing = p.processing();
        if processing.noise_cancellation {
            Self::Rnnoise
        } else if processing.noise_suppression {
            Self::Standard
        } else {
            Self::Off
        }
    }

    pub fn apply(self, p: &mut VoicePrefs) {
        p.noise_cancellation = self == Self::Rnnoise;
        p.noise_suppression = self == Self::Standard;
    }

    pub fn label(self) -> SharedString {
        t!(match self {
            Self::Rnnoise => "voice.noise_krisp",
            Self::Standard => "voice.noise_standard",
            Self::Off => "voice.noise_none",
        })
    }
}

#[cfg(windows)]
pub fn cameras() -> Vec<String> {
    phoenix_voice::media::camera::windows_cameras()
}

#[cfg(target_os = "linux")]
pub fn cameras() -> Vec<String> {
    phoenix_voice::media::camera::v4l2_cameras(std::path::Path::new(phoenix_voice::media::camera::V4L2_SYSFS))
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub fn cameras() -> Vec<String> {
    Vec::new()
}

pub const PRESETS: &[(&str, Option<&str>, bool)] = &[
    ("sp.vo.bg1", None, true),
    ("sp.vo.bg2", None, true),
    ("sp.vo.bg3", None, true),
    ("sp.vo.bg4", None, true),
    ("sp.vo.bg5", Some(PRESET_URLS[0]), false),
    ("sp.vo.bg6", Some(PRESET_URLS[1]), false),
    ("sp.vo.bg7", Some(PRESET_URLS[2]), false),
    ("sp.vo.bg8", Some(PRESET_URLS[3]), false),
];
pub fn tile_background(tile: usize) -> Option<VideoBackground> {
    match tile {
        0 => Some(VideoBackground::None),
        1 => Some(VideoBackground::Blur),
        2 => Some(VideoBackground::Custom),
        3..=10 => Some(VideoBackground::Preset(tile as u8 - 2)),
        _ => None,
    }
}

pub const BLUR_IMG: &str = "https://cdn.discordapp.com/assets/content/9b1bb92a5685e3f1d67378826197687bb24f8cf1319a4ab2375fbc8a3fb7d0fe.png";

pub fn new_badge() -> Div {
    div()
        .absolute()
        .top(z(-3.))
        .left(z(-6.))
        .p(z(3.))
        .rounded_full()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
        .child(
            div()
                .h(z(16.))
                .px(z(8.))
                .rounded_full()
                .bg(gpui::white())
                .flex()
                .items_center()
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::black())
                .child(t!("sp.vo.new")),
        )
}

#[cfg(test)]
mod search_tests {
    use phoenix_i18n::t;

    #[test]
    fn the_top_rows_follow_the_settings_search() {
        assert_eq!(super::top_rows(""), [true; 3]);
        let mic = t!("voice.input_device").to_lowercase();
        assert!(super::top_rows(&mic)[0]);
        let test = t!("voice.mic_test").to_lowercase();
        assert!(super::top_rows(&test)[2]);
        let vol = t!("voice.output_volume").to_lowercase();
        assert!(super::top_rows(&vol)[1]);
        assert_eq!(super::top_rows("zzzz-nothing"), [false; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_select_maps_to_the_effective_processing() {
        let mut p = VoicePrefs::default();
        assert_eq!(NoiseMode::effective(&p), NoiseMode::Rnnoise);
        NoiseMode::Standard.apply(&mut p);
        assert!(p.noise_suppression && !p.noise_cancellation);
        assert_eq!(NoiseMode::effective(&p), NoiseMode::Standard);
        NoiseMode::Off.apply(&mut p);
        assert!(!p.noise_suppression && !p.noise_cancellation);
        assert_eq!(NoiseMode::effective(&p), NoiseMode::Off);
        assert_eq!(phoenix_i18n::t_in("fr", "voice.noise_krisp", &[]).as_ref(), "Krisp");
        assert_eq!(phoenix_i18n::t_in("en-US", "voice.noise_none", &[]).as_ref(), "None");
    }
}
