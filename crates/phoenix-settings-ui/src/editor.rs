use std::path::PathBuf;

use gpui::{Entity, SharedString};
use gpui_component::input::{InputState, TextareaState};
use phoenix_backend::types::{
    collectibles::{Applied, Collectible, Kind as CollectibleKind, ShopCatalog},
    presence::Profile,
    profile_activity::RecentGame,
    profile_editor::ProfilePatch,
    profile_games::{Game, Kind},
    profile_widgets::AppWidget,
};
use phoenix_model::Id;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    pub theme: Option<(u32, u32)>,
}

pub fn diff(orig: &Draft, cur: &Draft, avatar: Option<Option<&str>>, banner: Option<Option<&str>>) -> ProfilePatch {
    let ch = |a: &String, b: &String| (a != b).then(|| b.clone());
    ProfilePatch {
        display_name: ch(&orig.name, &cur.name),
        pronouns: ch(&orig.pronouns, &cur.pronouns),
        bio: ch(&orig.bio, &cur.bio),
        avatar: avatar.map(|a| a.map(str::to_string)),
        banner: banner.map(|b| b.map(str::to_string)),
        theme_colors: if orig.theme != cur.theme { cur.theme } else { None },
        ..Default::default()
    }
}

pub struct EditorState {
    pub scope: Option<Id>,
    pub modal: bool,
    pub collapsed: bool,
    pub slide: Option<std::time::Instant>,
    pub switcher_open: bool,
    pub notice_hidden: bool,
    pub tab: usize,
    pub profile: Option<Profile>,
    pub original: Draft,
    pub theme: Option<(u32, u32)>,
    pub palette: Option<u8>,
    pub name: Option<Entity<InputState>>,
    pub pronouns: Option<Entity<InputState>>,
    pub bio: Option<Entity<TextareaState>>,
    pub subs: Vec<gpui::Subscription>,
    pub avatar: Option<PathBuf>,
    pub banner: Option<PathBuf>,
    pub avatar_cleared: bool,
    pub banner_cleared: bool,
    pub saving: bool,
    pub error: Option<SharedString>,
    pub rebuild: bool,
    pub generation: u32,
    pub widgets: Vec<AppWidget>,
    pub picker: Option<PickerState>,
    pub collectibles: Option<Vec<Collectible>>,
    pub shop: Option<ShopCatalog>,
    pub equipped: Equipped,
    pub recent: Vec<RecentGame>,
    pub game_drafts: Vec<GameDraft>,
}

impl EditorState {
    pub fn new(scope: Option<Id>) -> Self {
        Self {
            scope,
            modal: false,
            collapsed: false,
            slide: None,
            switcher_open: false,
            notice_hidden: false,
            tab: 0,
            profile: None,
            original: Draft::default(),
            theme: None,
            palette: None,
            name: None,
            pronouns: None,
            bio: None,
            subs: Vec::new(),
            avatar: None,
            banner: None,
            avatar_cleared: false,
            banner_cleared: false,
            saving: false,
            error: None,
            rebuild: true,
            generation: 0,
            widgets: Vec::new(),
            picker: None,
            collectibles: None,
            shop: None,
            equipped: Default::default(),
            recent: Vec::new(),
            game_drafts: Vec::new(),
        }
    }

    pub fn current(&self, cx: &gpui::App) -> Draft {
        Draft {
            name: self.name.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_else(|| self.original.name.clone()),
            pronouns: self
                .pronouns
                .as_ref()
                .map(|i| i.read(cx).value().to_string())
                .unwrap_or_else(|| self.original.pronouns.clone()),
            bio: self.bio.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_else(|| self.original.bio.clone()),
            theme: self.theme,
        }
    }

    pub fn chosen(&self, kind: CollectibleKind) -> Option<u64> {
        self.equipped.get(kind).unwrap_or_else(|| self.profile.as_ref().and_then(|p| p.applied.get(kind)))
    }

    pub fn dirty(&self, cx: &gpui::App) -> bool {
        self.profile.as_ref().is_some_and(|p| self.equipped.changes(&p.applied))
            || self.avatar.is_some() || self.banner.is_some() || self.avatar_cleared || self.banner_cleared || !self.game_drafts.is_empty() || self.current(cx) != self.original
    }
}

#[derive(Clone, Debug)]
pub struct PickerState {
    pub kind: CollectibleKind,
    pub sel: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Equipped {
    pub decoration: Option<Option<u64>>,
    pub effect: Option<Option<u64>>,
    pub frame: Option<Option<u64>>,
    pub nameplate: Option<Option<u64>>,
}

impl Equipped {
    pub fn fill(&self, applied: &Applied, patch: &mut ProfilePatch) {
        let changed = |k| self.get(k).filter(|s| *s != applied.get(k));
        patch.decoration = changed(CollectibleKind::Decoration);
        patch.nameplate = changed(CollectibleKind::Nameplate);
        let mut next = applied.clone();
        for kind in [CollectibleKind::Effect, CollectibleKind::Frame] {
            if let Some(sku) = changed(kind) {
                next.set(kind, sku);
            }
        }
        patch.collectibles = (!applied.partial && next != *applied).then(|| next.profile.iter().map(|(_, s)| *s).collect());
    }

    pub fn changes(&self, applied: &Applied) -> bool {
        let mut patch = ProfilePatch::default();
        self.fill(applied, &mut patch);
        !patch.is_empty()
    }

    pub fn get_mut(&mut self, k: CollectibleKind) -> &mut Option<Option<u64>> {
        match k {
            CollectibleKind::Decoration => &mut self.decoration,
            CollectibleKind::Effect => &mut self.effect,
            CollectibleKind::Frame => &mut self.frame,
            CollectibleKind::Nameplate => &mut self.nameplate,
        }
    }
    pub fn get(&self, k: CollectibleKind) -> Option<Option<u64>> {
        match k {
            CollectibleKind::Decoration => self.decoration,
            CollectibleKind::Effect => self.effect,
            CollectibleKind::Frame => self.frame,
            CollectibleKind::Nameplate => self.nameplate,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameDraft {
    pub kind: &'static str,
    pub title: &'static str,
    pub games: Vec<Game>,
    pub dismissed: bool,
}

impl GameDraft {
    pub fn new(kind: &'static str, title: &'static str) -> Self {
        Self { kind, title, games: Vec::new(), dismissed: false }
    }

    pub fn cap(&self) -> usize {
        kind_of(self.kind).map_or(1, Kind::cap)
    }
}

pub fn kind_of(s: &str) -> Option<Kind> {
    Some(match s {
        "favorite_games" => Kind::Favorite,
        "current_games" => Kind::Current,
        "want_to_play_games" => Kind::WantToPlay,
        "played_games" => Kind::Played,
        _ => return None,
    })
}

pub fn kind_str(k: Kind) -> &'static str {
    match k {
        Kind::Favorite => "favorite_games",
        Kind::Current => "current_games",
        Kind::WantToPlay => "want_to_play_games",
        Kind::Played => "played_games",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_only_sends_changed_fields() {
        let o = Draft { name: "Rox".into(), pronouns: "".into(), bio: "hi".into(), theme: None };
        let mut c = o.clone();
        assert!(diff(&o, &c, None, None).is_empty());
        c.pronouns = "il/lui".into();
        c.theme = Some((1, 2));
        let p = diff(&o, &c, Some(Some("data:x")), None);
        assert_eq!(p.pronouns.as_deref(), Some("il/lui"));
        assert_eq!(p.display_name, None);
        assert_eq!(p.bio, None);
        assert_eq!(p.theme_colors, Some((1, 2)));
        assert_eq!(p.avatar, Some(Some("data:x".into())));
    }

    #[test]
    fn chosen_collectibles_are_sent_only_when_they_differ() {
        let applied = Applied { decoration: Some(1), nameplate: None, profile: vec![(1, 2), (9, 7)], partial: false };
        let fill = |e: &Equipped| {
            let mut p = ProfilePatch::default();
            e.fill(&applied, &mut p);
            p
        };
        let same = Equipped { decoration: Some(Some(1)), effect: Some(Some(2)), frame: Some(None), nameplate: Some(None) };
        assert!(!same.changes(&applied));
        let p = fill(&Equipped { decoration: Some(None), ..Default::default() });
        assert_eq!(p, ProfilePatch { decoration: Some(None), ..Default::default() });
        let p = fill(&Equipped { frame: Some(Some(5)), nameplate: Some(Some(6)), ..Default::default() });
        assert_eq!(p, ProfilePatch { nameplate: Some(Some(6)), collectibles: Some(vec![2, 7, 5]), ..Default::default() });
        let p = fill(&Equipped { effect: Some(None), ..Default::default() });
        assert_eq!(p.collectibles, Some(vec![7]));
        let mut p = ProfilePatch::default();
        Equipped { decoration: Some(None), effect: Some(None), ..Default::default() }.fill(&Applied { partial: true, ..applied.clone() }, &mut p);
        assert_eq!(p, ProfilePatch { decoration: Some(None), ..Default::default() });
    }

    #[test]
    fn diff_sends_null_for_a_removed_image() {
        let o = Draft::default();
        let p = diff(&o, &o, Some(None), Some(None));
        assert_eq!(p.avatar, Some(None));
        assert_eq!(p.banner, Some(None));
        assert!(!p.is_empty());
    }
}
