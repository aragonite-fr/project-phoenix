use gpui::{Context, SharedString};
use phoenix_backend::backend::Backend;
use phoenix_backend::guard::GuardedWrite;
use phoenix_backend::types::collectibles::Kind;
use phoenix_backend::types::presence::Profile;
use phoenix_model::Id;
use phoenix_settings_ui::editor::{Draft, EditorState, Equipped, diff};
use phoenix_settings_ui::state::{Page, SettingsState};

use crate::editor_view::{EditorHost, applied_item};

pub trait EditorFlowHost: EditorHost + phoenix_host::AppHost<Settings = SettingsState> {
    fn set_my_display_name(&mut self, name: SharedString);
    fn set_settings(&mut self, settings: SettingsState);
    fn put_profile_widgets(&mut self, write: GuardedWrite, cx: &mut Context<Self>);
}

pub fn ed<H: EditorFlowHost>(app: &mut H) -> Option<&mut EditorState> {
    app.settings_mut()?.profile.as_mut()
}

pub fn original<H: EditorFlowHost>(app: &H, scope: Option<Id>) -> Draft {
    original_for(app, scope, None)
}

pub fn on_escape<H: EditorFlowHost>(s: &mut SettingsState) -> bool {
    if let Some(e) = s.profile.as_mut()
        && (e.switcher_open || e.palette.is_some() || e.picker.is_some() || crate::game_draft::close_picker())
    {
        e.picker = None;
        e.switcher_open = false;
        e.palette = None;
        return false;
    }
    if H::unsaved_block() {
        return false;
    }
    if s.profile.as_ref().is_some_and(|e| e.modal) {
        return true;
    }
    s.profile = None;
    s.page = Page::MyAccount;
    false
}

fn original_for<H: EditorFlowHost>(app: &H, scope: Option<Id>, p: Option<&Profile>) -> Draft {
    let name = match scope {
        Some(_) => p.and_then(|p| p.nick.clone()).unwrap_or_default().to_string(),
        None => app.me().display_name.to_string(),
    };
    Draft {
        name,
        pronouns: p.map(|p| p.pronouns.to_string()).unwrap_or_default(),
        bio: p.map(|p| p.bio.to_string()).unwrap_or_default(),
        theme: p.and_then(|p| p.theme),
    }
}

pub fn fetch<H: EditorFlowHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(e) = app.settings().and_then(|s| s.profile.as_ref()) else { return };
    let (scope, generation) = (e.scope, e.generation);
    let fut = app.backend().user_profile(app.me().id, scope);
    let wfut = app.backend().profile_widgets(app.me().id);
    let afut = app.backend().recent_activity(app.me().id);
    cx.spawn(async move |this, cx| {
        let Ok(r) = afut.await else { return };
        let _ = this.update(cx, |this, cx| {
            if let Some(e) = ed(this)
                && e.generation == generation
            {
                e.recent = r;
                cx.notify();
            }
        });
    })
    .detach();
    cx.spawn(async move |this, cx| {
        let Ok(w) = wfut.await else { return };
        let _ = this.update(cx, |this, cx| {
            if let Some(e) = ed(this)
                && e.generation == generation
            {
                e.widgets = w;
                cx.notify();
            }
        });
    })
    .detach();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            let Ok(p) = res else { return };
            let orig = original_for(this, scope, Some(&p));
            if let Some(e) = ed(this)
                && e.generation == generation
            {
                e.original = orig;
                e.theme = e.original.theme;
                e.profile = Some(p);
                e.rebuild = true;
                cx.notify();
            }
        });
    })
    .detach();
}

pub fn switch_scope<H: EditorFlowHost>(app: &mut H, scope: Option<Id>, cx: &mut Context<H>) {
    let orig = original_for(app, scope, None);
    if let Some(e) = ed(app) {
        let (generation, modal, tab) = (e.generation + 1, e.modal, e.tab);
        *e = EditorState::new(scope);
        e.generation = generation;
        e.modal = modal;
        e.tab = tab;
        e.original = orig;
    }
    fetch(app, cx);
    cx.notify();
}

pub fn open_scoped<H: EditorFlowHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    let orig = original_for(app, Some(guild), None);
    let Some(s) = app.settings_mut() else { return };
    let generation = s.profile.as_ref().map_or(0, |e| e.generation + 1);
    let mut e = EditorState::new(Some(guild));
    e.generation = generation;
    e.original = orig;
    s.profile = Some(e);
    fetch(app, cx);
    cx.notify();
}

pub fn open_modal<H: EditorFlowHost>(app: &mut H, guild: Option<Id>, tab: usize, cx: &mut Context<H>) {
    let orig = original_for(app, guild, None);
    let mut e = EditorState::new(guild);
    e.modal = true;
    e.tab = tab;
    e.original = orig;
    app.set_settings(SettingsState { page: Page::Profiles, profile: Some(e), ..Default::default() });
    fetch(app, cx);
    cx.notify();
}

pub fn reset<H: EditorFlowHost>(app: &mut H, cx: &mut Context<H>) {
    if let Some(e) = ed(app) {
        e.avatar = None;
        e.banner = None;
        e.avatar_cleared = false;
        e.banner_cleared = false;
        e.theme = e.original.theme;
        e.equipped = Default::default();
        e.game_drafts.clear();
        e.error = None;
        e.rebuild = true;
    }
    crate::game_draft::reset();
    cx.notify();
}

fn data_uri(path: &std::path::Path) -> Option<String> {
    phoenix_modals_ui::file_pick::data_uri(path)
}

fn apply_equipped(e: &mut EditorState, equipped: &Equipped) {
    let Some(applied) = e.profile.as_ref().map(|p| p.applied.clone()) else { return };
    let mut next = applied.clone();
    for kind in [Kind::Decoration, Kind::Effect, Kind::Frame, Kind::Nameplate] {
        if applied.partial && matches!(kind, Kind::Effect | Kind::Frame) {
            continue;
        }
        if let Some(sku) = equipped.get(kind).filter(|s| *s != applied.get(kind)) {
            next.set(kind, sku);
        }
    }
    let decoration = (next.decoration != applied.decoration)
        .then(|| next.decoration.and_then(|s| applied_item(e, Kind::Decoration, s)?.preview.clone()));
    let Some(p) = e.profile.as_mut() else { return };
    if let Some(url) = decoration {
        p.decoration = url;
    }
    if next.get(Kind::Effect) != applied.get(Kind::Effect) {
        p.effect_sku = next.get(Kind::Effect);
    }
    if next.get(Kind::Frame) != applied.get(Kind::Frame) {
        p.frame_sku = next.get(Kind::Frame);
    }
    p.applied = next;
}

fn settle(e: &mut EditorState, sent: (Option<Id>, u32), cur: Draft, equipped: &Equipped, res: Result<(), String>) -> Option<bool> {
    if !e.saving || (e.scope, e.generation) != sent {
        return None;
    }
    e.saving = false;
    match res {
        Ok(()) => {
            e.original = cur;
            apply_equipped(e, equipped);
            if (e.banner.is_some() || e.banner_cleared)
                && let Some(p) = e.profile.as_mut()
            {
                p.banner = None;
            }
            e.avatar = None;
            e.banner = None;
            e.avatar_cleared = false;
            e.banner_cleared = false;
            Some(false)
        }
        Err(err) => {
            e.error = Some(err.into());
            Some(true)
        }
    }
}

pub fn save<H: EditorFlowHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(e) = app.settings().and_then(|s| s.profile.as_ref()) else { return };
    if e.saving {
        return;
    }
    let cur = e.current(cx);
    let (scope, generation) = (e.scope, e.generation);
    let avatar = e.avatar.as_deref().and_then(data_uri);
    let banner = e.banner.as_deref().and_then(data_uri);
    fn pick(data: &Option<String>, cleared: bool) -> Option<Option<&str>> {
        match data {
            Some(d) => Some(Some(d.as_str())),
            None => cleared.then_some(None),
        }
    }
    let mut patch = diff(&e.original, &cur, pick(&avatar, e.avatar_cleared), pick(&banner, e.banner_cleared));
    let equipped = e.equipped.clone();
    if let Some(p) = e.profile.as_ref() {
        equipped.fill(&p.applied, &mut patch);
    }
    if e.game_drafts.iter().any(|d| !d.games.is_empty()) {
        let board = crate::board::get(app, app.me().id, cx);
        let w = phoenix_backend::guard::GuardedWrite::put_profile_widgets(crate::game_draft::body(&e.game_drafts, &board));
        app.put_profile_widgets(w, cx);
    }
    if let Some(e) = ed(app) {
        e.game_drafts.clear();
    }
    crate::game_draft::reset();
    if patch.is_empty() {
        cx.notify();
        return;
    }
    let new_banner = matches!(patch.banner, Some(Some(_)));
    let fut = app.backend().update_profile(scope, patch);
    if let Some(e) = ed(app) {
        e.saving = true;
        e.error = None;
    }
    cx.notify();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            if res.is_ok() && scope.is_none() {
                this.set_my_display_name(cur.name.clone().into());
            }
            if res.is_ok() && new_banner {
                refresh_banner(this, (scope, generation), cx);
            }
            if let Some(e) = ed(this)
                && let Some(failed) = settle(e, (scope, generation), cur, &equipped, res.map_err(|err| err.0))
                && failed
            {
                H::unsaved_block();
            }
            cx.notify();
        });
    })
    .detach();
}

fn refresh_banner<H: EditorFlowHost>(app: &mut H, sent: (Option<Id>, u32), cx: &mut Context<H>) {
    let fut = app.backend().user_profile_without_note(app.me().id, sent.0);
    cx.spawn(async move |this, cx| {
        let Ok(fresh) = fut.await else { return };
        let _ = this.update(cx, |this, cx| {
            if let Some(e) = ed(this)
                && (e.scope, e.generation) == sent
                && let Some(p) = e.profile.as_mut()
            {
                p.banner = fresh.banner;
                cx.notify();
            }
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::types::collectibles::Applied;

    fn editor(scope: Option<Id>, generation: u32) -> EditorState {
        let mut e = EditorState::new(scope);
        e.generation = generation;
        e.profile = Some(Profile { applied: Applied { profile: vec![(3, 5)], ..Default::default() }, ..Default::default() });
        e
    }

    #[test]
    fn a_save_answer_is_dropped_after_a_scope_switch() {
        let cur = Draft { bio: "main".into(), ..Default::default() };
        let equipped = Equipped { effect: Some(Some(8)), ..Default::default() };
        for (scope, generation) in [(Some(Id(9)), 1), (None, 2), (Some(Id(9)), 0)] {
            let mut other = editor(scope, generation);
            assert_eq!(settle(&mut other, (None, 0), cur.clone(), &equipped, Ok(())), None);
            assert_eq!(other.original, Draft::default());
            assert_eq!(other.profile.as_ref().and_then(|p| p.effect_sku), None);
            assert!(!other.saving);
        }
        let mut same = editor(None, 0);
        same.saving = true;
        assert_eq!(settle(&mut same, (None, 0), cur.clone(), &equipped, Ok(())), Some(false));
        assert_eq!(same.original, cur);
        assert_eq!(same.profile.as_ref().and_then(|p| p.effect_sku), Some(8));
        assert!(!same.saving);
    }
}
