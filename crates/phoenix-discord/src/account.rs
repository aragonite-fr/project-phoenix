use phoenix_api::{
    remote_auth::{self, RemoteAuthEvent},
    rest::settings::{self as api_settings, PreloadedUserSettings, SettingChange, Theme},
};

use super::*;
use phoenix_theme::Density;
use phoenix_backend::types::auth::MfaMethod;
use phoenix_backend::types::auth::MfaOptions;
use phoenix_backend::types::auth::RemoteAuthUpdate;
use phoenix_theme::AppTheme;
use phoenix_backend::types::synced::SettingsPatch;
use phoenix_backend::types::synced::SyncedSettings;

pub(super) fn mfa_required(inner: &Inner, ticket: String, login_instance_id: Option<String>, opts: MfaOptions) -> Result<ReadyData, BackendError> {
    *inner.mfa_ticket.lock() = Some(Secret::new(ticket));
    *inner.mfa_instance.lock() = login_instance_id;
    *inner.mfa_opts.lock() = opts;
    Err(err(""))
}

pub(super) async fn password_login(rest: &RestClient, login: &str, password: &str, undelete: bool) -> Result<phoenix_api::rest::LoginResponse, ApiError> {
    rest.login_undelete(login, password, undelete, None).await
}

pub(super) fn keep_suspended(inner: &Inner, e: ApiError) -> ApiError {
    if let ApiError::Api { body, .. } = &e
        && let Some(t) = body.suspended_user_token.as_deref()
    {
        *inner.suspended_token.lock() = Some(Secret::new(t.to_owned()));
    }
    e
}

fn phone_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::Api { body, .. } if !body.message.is_empty() => err(body.message.clone()),
        _ => err(String::new()),
    }
}

pub(super) fn violation(c: phoenix_api::rest::auth::SafetyClassification) -> Option<phoenix_backend::backend::Violation> {
    Some(phoenix_backend::backend::Violation {
        id: c.id.parse().ok()?,
        description: c.description,
        expires: c
            .max_expiration_time
            .as_deref()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.with_timezone(&chrono::Utc)),
        guild: c.guild_metadata.map(|g| (g.name, g.member_type == Some(1))),
        explainer_link: c.explainer_link,
        appealed: c.appeal_status.is_some_and(|s| !s.is_null()),
        coppa: c.is_coppa.unwrap_or(false),
        flagged: c.flagged_content.and_then(|f| f.into_iter().next()).and_then(flagged),
    })
}

fn flagged(f: phoenix_api::rest::auth::SafetyFlaggedContent) -> Option<phoenix_backend::backend::FlaggedMessage> {
    let attachments: Vec<String> = f.attachments.into_iter().map(|a| a.filename).filter(|n| phoenix_backend::backend::flagged_media(n)).collect();
    if f.kind != "message" || (f.content.is_empty() && attachments.is_empty()) {
        return None;
    }
    Some(phoenix_backend::backend::FlaggedMessage { content: f.content, attachments })
}

fn suspended_hub(hub: phoenix_api::rest::auth::SafetyHub) -> phoenix_backend::backend::SuspendedHub {
    let violations = hub.classifications.into_iter().chain(hub.guild_classifications.unwrap_or_default()).filter_map(violation).collect();
    let eligibility = hub.appeal_eligibility.unwrap_or_default();
    phoenix_backend::backend::SuspendedHub {
        state: hub.account_standing.state,
        violations,
        appeal_eligible: hub.is_appeal_eligible,
        dsa_eligible: hub.is_dsa_eligible.unwrap_or(false),
        age_verify: eligibility.iter().any(|e| matches!(e, 3 | 4)),
        underage_decided: hub.manual_review_decided_underage.unwrap_or(false),
        username: hub.username.unwrap_or_default(),
    }
}

fn review_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::Api { body, .. } if body.code == phoenix_backend::backend::DSA_APPEAL_REQUEST_DEFLECTION => err(phoenix_i18n::t!("login.appeal.not_eligible").to_string()),
        _ => err(phoenix_i18n::t!("login.appeal.error").to_string()),
    }
}

pub(super) fn hub_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::Api { status: 400, body, .. } if body.code == 20087 => err(phoenix_backend::backend::SUSPENDED_EXPIRED),
        _ => err(String::new()),
    }
}

fn mfa_err(e: ApiError) -> BackendError {
    match &e {
        ApiError::CaptchaRequired { .. } | ApiError::RateLimited { .. } => api_err(e),
        ApiError::Api { body, .. } if !body.message.is_empty() => err(body.message.clone()),
        _ => err(phoenix_i18n::t!("login_mfa.error_generic").to_string()),
    }
}

impl DiscordBackend {
    pub(super) fn mfa_options_impl(&self) -> MfaOptions {
        *self.inner.mfa_opts.lock()
    }

    pub(super) fn login_mfa_impl(&self, method: MfaMethod, code: String) -> BoxFuture<ReadyData> {
        self.spawn(move |inner| async move {
            let ticket = inner.mfa_ticket.lock().clone().ok_or_else(|| err(phoenix_i18n::t!("login_mfa.error_generic").to_string()))?;
            let instance = inner.mfa_instance.lock().clone();
            let rest = RestClient::unauthenticated(inner.props.clone());
            let token = rest
                .login_mfa(method.api(), ticket.expose(), &code, instance.as_deref())
                .await
                .map_err(|e| keep_suspended(&inner, e))
                .map_err(|e| match &e {
                    ApiError::Api { body, .. } if body.suspended_user_token.is_some() => {
                        phoenix_backend::backend::BackendError::account(phoenix_backend::backend::AccountStatus::Suspended)
                    }
                    _ => mfa_err(e),
                })?;
            inner.mfa_ticket.lock().take();
            inner.mfa_instance.lock().take();
            connect(inner, Secret::new(token), true).await
        })
    }

    pub(super) fn authorize_ip_impl(&self, login: String, code: String) -> BoxFuture<()> {
        self.spawn(move |inner| async move {
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.ensure_fingerprint().await;
            let token = rest.verify_phone(login.trim(), &code).await.map_err(phone_err)?;
            rest.authorize_ip(&token).await.map_err(phone_err)
        })
    }

    pub(super) fn resend_phone_code_impl(&self, login: String) -> BoxFuture<()> {
        self.spawn(move |inner| async move {
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.ensure_fingerprint().await;
            rest.resend_phone_code(login.trim()).await.map_err(phone_err)
        })
    }

    pub(super) fn suspended_hub_impl(&self) -> BoxFuture<phoenix_backend::backend::SuspendedHub> {
        self.spawn(move |inner| async move {
            let token = inner.suspended_token.lock().clone().ok_or_else(|| err(phoenix_backend::backend::SUSPENDED_EXPIRED))?;
            let rest = RestClient::unauthenticated(inner.props.clone());
            let hub = rest.suspended_safety_hub(token.expose()).await.map_err(hub_err)?;
            Ok(suspended_hub(hub))
        })
    }

    pub(super) fn safety_hub_impl(&self) -> BoxFuture<phoenix_backend::backend::SuspendedHub> {
        self.with_session(move |_, s| async move { s.rest.safety_hub().await.map(suspended_hub).map_err(hub_err) })
    }

    pub(super) fn request_review_impl(&self, violation: u64, signal: Option<u8>, note: String) -> BoxFuture<()> {
        self.with_session(move |_, s| async move {
            let w = phoenix_backend::guard::GuardedWrite::safety_request_review(violation, signal, &note);
            s.rest.guarded_write(&w).await.map(drop).map_err(|e| match e {
                ApiError::WriteBlocked { .. } => crate::api_err(e),
                e => review_err(e),
            })
        })
    }

    pub(super) fn request_suspended_review_impl(&self, violation: u64, signal: Option<u8>, note: String) -> BoxFuture<()> {
        self.spawn(move |inner| async move {
            let token = inner.suspended_token.lock().clone().ok_or_else(|| err(phoenix_backend::backend::SUSPENDED_EXPIRED))?;
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.request_suspended_review(token.expose(), &violation.to_string(), signal, &note).await.map_err(review_err)
        })
    }

    pub(super) fn send_mfa_sms_impl(&self) -> BoxFuture<String> {
        self.spawn(move |inner| async move {
            let ticket = inner.mfa_ticket.lock().clone().ok_or_else(|| err(phoenix_i18n::t!("login_mfa.error_generic").to_string()))?;
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.login_mfa_sms_send(ticket.expose()).await.map_err(mfa_err)
        })
    }

    pub(super) fn cancel_remote_auth_impl(&self) {
        if let Some(h) = self.inner.remote_auth.lock().take() {
            h.abort();
        }
    }

    pub(super) fn remote_auth_impl(&self) -> BoxFuture<ReadyData> {
        self.cancel_remote_auth_impl();
        self.spawn(move |inner| async move {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let rest = RestClient::unauthenticated(inner.props.clone());
            rest.ensure_fingerprint().await;
            let task = tokio::spawn(remote_auth::run(rest, tx, None));
            *inner.remote_auth.lock() = Some(task.abort_handle());
            while let Some(ev) = rx.recv().await {
                match ev {
                    RemoteAuthEvent::Qr(url) => inner.emit(AppEvent::RemoteAuth(RemoteAuthUpdate::Qr(url))),
                    RemoteAuthEvent::Scanned { user_id, avatar, username, .. } => {
                        let avatar = phoenix_backend::session::scanned_avatar(&user_id, avatar.as_deref());
                        inner.emit(AppEvent::RemoteAuth(RemoteAuthUpdate::Scanned { username, avatar }))
                    }
                    RemoteAuthEvent::Token(t) => {
                        inner.remote_auth.lock().take();
                        return connect(inner, Secret::new(t), true).await;
                    }
                    RemoteAuthEvent::Cancelled => return Err(err("")),
                }
            }
            match task.await {
                Ok(Err(e)) if e.captcha().is_some() => Err(err(phoenix_i18n::t!("login.captcha_failed").to_string())),
                Ok(Err(e)) => {
                    tracing_warn(&format!("remote auth failed: {}", short(&e)));
                    Err(err(phoenix_i18n::t!("login.qr_error").to_string()))
                }
                _ => Err(err("")),
            }
        })
    }

    pub(super) fn load_settings_impl(&self) -> BoxFuture<SyncedSettings> {
        self.with_session(move |_, s| async move {
            let mut out = match s.rest.get_settings_proto_raw().await {
                Ok(raw) => synced_raw(&raw)?,
                Err(_) => {
                    let v = s.rest.get_settings_json().await.map_err(api_err)?;
                    synced(&api_settings::from_json(&v))
                }
            };
            s.rest.set_locale(&out.locale);
            let consent = s.rest.get_consent().await.ok();
            super::science::apply_consents(consent.as_ref());
            let email = s.rest.get_email_settings().await.ok();
            out.rest = phoenix_backend::types::synced_map::read_rest(consent.as_ref(), email.as_ref());
            Ok(out)
        })
    }

    pub(super) fn save_settings_impl(&self, patch: SettingsPatch) -> BoxFuture<SyncedSettings> {
        self.with_session(move |_, s| async move {
            if let SettingsPatch::Rest(id, v) = &patch {
                use phoenix_backend::types::synced_map::Rest;
                use phoenix_backend::types::synced_map::rest;
                match rest(id).map(|r| r.0) {
                    Some(Rest::Consent(k)) => {
                        s.rest.set_consent(k, *v).await.map_err(api_err)?;
                        if k == "usage_statistics" {
                            phoenix_api::rest::science::set_usage_statistics(*v);
                        }
                    }
                    Some(Rest::Email(k)) => s.rest.patch_email_setting(k, *v).await.map(|_| ()).map_err(api_err)?,
                    None => return Err(err(format!("unknown setting {id}"))),
                }
                let raw = s.rest.get_settings_proto_raw().await.map_err(api_err)?;
                let mut out = synced_raw(&raw)?;
                out.rest.insert(*id, *v);
                return Ok(out);
            }
            if patch == SettingsPatch::UnsubscribeMarketing {
                use phoenix_backend::types::synced_map::MARKETING_EMAILS;
                use phoenix_backend::types::synced_map::marketing_categories;
                s.rest.unsubscribe_marketing_emails(&marketing_categories()).await.map_err(api_err)?;
                let raw = s.rest.get_settings_proto_raw().await.map_err(api_err)?;
                let mut out = synced_raw(&raw)?;
                for id in MARKETING_EMAILS {
                    out.rest.insert(id, false);
                }
                return Ok(out);
            }
            if let SettingsPatch::JoinSound(guild, sound) = patch {
                let raw = s.rest.edit_settings_proto(move |raw| api_settings::with_guild_join_sound(&raw, guild, sound)).await.map_err(api_err)?;
                return synced_raw(&raw);
            }
            if let SettingsPatch::RaidAlerts(g, a) = &patch {
                let raw = s.rest.save_guild_raid_alerts(*g, *a).await.map_err(api_err)?;
                return synced_raw(&raw);
            }
            if let SettingsPatch::Favorites(f) = &patch {
                let raw = s.rest.patch_favorites(f).await.map_err(api_err)?;
                return synced_raw(&raw);
            }
            let change = match &patch {
                SettingsPatch::Theme(t) => SettingChange::Theme(theme_to_api(*t)),
                SettingsPatch::Compact(b) => SettingChange::Compact(*b),
                SettingsPatch::DeveloperMode(b) => SettingChange::DeveloperMode(*b),
                SettingsPatch::Locale(l) => SettingChange::Locale(l.to_string()),
                SettingsPatch::AllowServerDms(b) => SettingChange::DefaultGuildsRestricted(!*b),
                SettingsPatch::Rest(..) | SettingsPatch::UnsubscribeMarketing | SettingsPatch::Favorites(..) | SettingsPatch::RaidAlerts(..) | SettingsPatch::JoinSound(..) => unreachable!("handled above"),
                SettingsPatch::Proto(id, v) => {
                    phoenix_backend::types::synced_map::change(id, *v).ok_or_else(|| err(format!("unknown setting {id}")))?
                }
                SettingsPatch::Density(d) => SettingChange::UiDensity(density_to_proto(*d)),
            };
            let raw = s.rest.patch_setting_raw(&change).await.map_err(api_err)?;
            let r = synced_raw(&raw);
            if let Ok(set) = &r {
                s.rest.set_locale(&set.locale);
            }
            r
        })
    }
}

fn short(e: &phoenix_api::Error) -> String {
    let s = e.to_string();
    s.chars().take(120).collect()
}

fn theme_to_api(t: AppTheme) -> Theme {
    match t {
        AppTheme::Dark => Theme::Dark,
        AppTheme::Light => Theme::Light,
        AppTheme::Ash => Theme::Ash,
        AppTheme::Onyx => Theme::Onyx,
    }
}

fn synced_raw(raw: &[u8]) -> Result<SyncedSettings, phoenix_backend::backend::BackendError> {
    let p = PreloadedUserSettings::decode_raw(raw).map_err(api_err)?;
    let mut s = synced(&p);
    s.proto = phoenix_backend::types::synced_map::read_all(raw);
    if let Some(e) = phoenix_api::rest::settings::custom_status_expires_ms(raw) {
        s.proto.insert(phoenix_backend::types::status::EXPIRES_KEY, e);
    }
    s.favorites = phoenix_api::rest::favorites::Favorites::from_settings(raw);
    s.join_sounds = api_settings::guild_join_sounds(raw);
    s.raid_alerts = phoenix_api::rest::settings::guild_raid_alerts(raw);
    s.custom_theme = phoenix_api::rest::settings::custom_user_theme(raw).and_then(|t| phoenix_theme::client_theme::CustomTheme::parse(&t.colors, t.angle, t.base_mix));
    Ok(s)
}

pub fn synced(p: &PreloadedUserSettings) -> SyncedSettings {
    let d = SyncedSettings::default();
    phoenix_backend::types::account::set_activity_restricted(p.privacy.as_ref().map(|x| x.activity_restricted_guild_ids.clone()).unwrap_or_default());
    phoenix_backend::types::account::set_dm_restricted(p.privacy.as_ref().map(|x| x.restricted_guild_ids.clone()).unwrap_or_default());
    SyncedSettings {
        theme: match p.theme() {
            Theme::Dark => AppTheme::Dark,
            Theme::Light => AppTheme::Light,
            Theme::Ash => AppTheme::Ash,
            Theme::Onyx => AppTheme::Onyx,
        },
        compact: p.compact(),
        developer_mode: p.developer_mode(),
        locale: p.locale().filter(|l| !l.is_empty()).map(|l| l.to_owned().into()).unwrap_or(d.locale),
        allow_server_dms: !p.default_guilds_restricted(),
        proto: Default::default(),
        rest: Default::default(),
        density: density_from_proto(p.ui_density()).unwrap_or(d.density),
        favorites: Default::default(),
        custom_theme: None,
        join_sounds: Default::default(),
        raid_alerts: Default::default(),
        responsive_density: p.ui_density() == 3,
    }
}

fn density_from_proto(v: i32) -> Option<Density> {
    match v {
        1 => Some(Density::Compact),
        2 => Some(Density::Cozy),
        0 | 3 | 4 => Some(Density::Default),
        _ => None,
    }
}

fn density_to_proto(d: Density) -> i32 {
    match d {
        Density::Compact => 1,
        Density::Cozy => 2,
        Density::Default => 4,
    }
}

pub(super) fn on_gateway(s: &Session, ev: &GatewayEvent) {
    if let GatewayEvent::Unknown { name, data } = ev
        && (name.starts_with("STAGE_INSTANCE_") || name.starts_with("GUILD_SCHEDULED_EVENT_") || name == "EMBEDDED_ACTIVITY_UPDATE_V2")
    {
        phoenix_model::guild_live::on_event(name, data);
        if name == "EMBEDDED_ACTIVITY_UPDATE_V2" {
            crate::activities::publish(data);
        }
    }
    let me = s.adapter.lock().me;
    phoenix_backend::hooks::on_gateway(&s.notify.lock(), &s.cache, me, ev);
    match ev {
        GatewayEvent::Unknown { name, data } if name == "USER_GUILD_SETTINGS_UPDATE" => std::sync::Arc::make_mut(&mut s.notify.lock()).update(data),
        GatewayEvent::Ready(_) => {
            for g in s.cache.guilds() {
                phoenix_model::guild_live::load(g.id.0, &g.stage_instances, &g.guild_scheduled_events, &g.activity_instances);
            }
        }
        GatewayEvent::ReadySupplemental(r) => {
            for g in &r.guilds {
                phoenix_model::guild_live::load_activities(g.id.0, &g.activity_instances);
            }
        }
        GatewayEvent::GuildDelete(g) => phoenix_model::guild_live::forget(g.id.0),
        GatewayEvent::GuildCreate(g) | GatewayEvent::GuildUpdate(g) => {
            if matches!(ev, GatewayEvent::GuildCreate(_)) {
                phoenix_model::guild_live::load(g.id.0, &g.stage_instances, &g.guild_scheduled_events, &g.activity_instances);
            }
            if let Some(d) = g.properties.default_message_notifications {
                std::sync::Arc::make_mut(&mut s.notify.lock()).set_default(g.id.0, phoenix_backend::types::notify_prefs::Level::from_default(Some(d)));
            }
        }
        _ => {}
    }
}

impl DiscordBackend {
    pub(super) fn auth_sessions_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::sessions::Session>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/auth/sessions", None).await.map_err(api_err)?;
            Ok(v.get("user_sessions").is_some().then(|| phoenix_backend::types::sessions::parse(&v)))
        })
    }

    pub(super) fn deauthorize_app_impl(&self, token_id: u64) -> BoxFuture<()> {
        self.with_session(move |_, s| async move {
            let (_, path) = phoenix_backend::types::authorized_apps::deauth_request(token_id);
            s.rest.request_json(reqwest::Method::DELETE, &path, None).await.map_err(api_err)?;
            Ok(())
        })
    }

    pub(super) fn account_standing_impl(&self) -> BoxFuture<Option<u64>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/safety-hub/@me", None).await.map_err(api_err)?;
            Ok(v.get("account_standing").and_then(|a| a.get("state")).and_then(serde_json::Value::as_u64))
        })
    }

    pub(super) fn family_links_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::family::FamilyLink>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/linked-users", None).await.map_err(api_err)?;
            Ok(phoenix_backend::types::family::parse(&v))
        })
    }

    pub(super) fn logout_sessions_impl(&self, hashes: Vec<String>) -> BoxFuture<()> {
        self.with_session(move |_, s| async move {
            let Some((_, path, body)) = phoenix_backend::types::sessions::logout_request(&hashes) else { return Ok(()) };
            s.rest.request_json(reqwest::Method::POST, path, Some(body)).await.map_err(api_err)?;
            Ok(())
        })
    }
}

impl DiscordBackend {
    pub(super) fn billing_impl(&self) -> BoxFuture<Option<phoenix_backend::types::billing::Billing>> {
        use phoenix_backend::types::billing as b;
        self.with_session(move |_, s| async move {
            let get = |p: String| {
                let rest = s.rest.clone();
                async move { rest.request_json(reqwest::Method::GET, &p, None).await.ok() }
            };
            let raw_sources = get("/users/@me/billing/payment-sources".into()).await.unwrap_or(serde_json::Value::Null);
            let sources = b::mark_default(b::parse_sources(&raw_sources));
            let history = get(b::history_path(None, b::FIRST_PAGE)).await.map(|v| b::parse_history(&v));
            let failed = history.is_none();
            let b::History { receipts: payments, cursor } = history.unwrap_or_default();
            let code = get("/users/@me/billing/country-code".into())
                .await
                .and_then(|v| v.get("country_code").and_then(serde_json::Value::as_str).map(str::to_owned));
            let country = b::source_country(&raw_sources, code);
            Ok(Some(b::Billing { country, sources, payments, cursor, failed }))
        })
    }

    pub(super) fn activity_test_mode_impl(&self, app: phoenix_model::Id) -> BoxFuture<Option<String>> {
        self.with_session(move |_, s| async move {
            if s.rest.request_json(reqwest::Method::GET, &format!("/activities/{}/test-mode", app.0), None).await.is_err() {
                return Ok(None);
            }
            let name = s
                .rest
                .request_json(reqwest::Method::GET, &format!("/oauth2/applications/{}/rpc", app.0), None)
                .await
                .ok()
                .and_then(|v| v.get("name").and_then(serde_json::Value::as_str).map(str::to_owned));
            Ok(Some(name.unwrap_or_else(|| app.0.to_string())))
        })
    }

    pub(super) fn billing_history_impl(&self, before: Option<String>, limit: u32) -> BoxFuture<Option<phoenix_backend::types::billing::History>> {
        use phoenix_backend::types::billing as b;
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, &b::history_path(before.as_deref(), limit), None).await.map_err(api_err)?;
            Ok(Some(b::parse_history(&v)))
        })
    }

    pub(super) fn subscriptions_impl(&self) -> BoxFuture<Option<phoenix_backend::types::subscriptions::Subs>> {
        
        self.with_session(move |_, s| async move {
            let get = |p: String| {
                let rest = s.rest.clone();
                async move { rest.request_json(reqwest::Method::GET, &p, None).await.ok() }
            };
            let me = s.cache.current_user().map(|u| u.id.0).unwrap_or(0);
            let mut squad = None;
            if let Some(m) = get("/users/@me/premium-group/membership".into()).await
                && let Some(id) = m.get("subscription_id").and_then(serde_json::Value::as_str)
                && let Some(v) = get(format!("/users/@me/billing/subscriptions/{id}/members")).await
            {
                squad = Some(crate::squad::parse_members(&v, me));
            }
            let credits = get(format!("/users/@me/applications/{}/entitlements?exclude_consumed=true", phoenix_backend::types::subscriptions::NITRO_APP))
                .await
                .map(|v| phoenix_backend::types::subscriptions::parse_credits(&v))
                .unwrap_or_default();
            let personal = get("/users/@me/billing/subscriptions".into()).await
                .and_then(|value| phoenix_backend::types::subscriptions::parse_subscriptions(&value));
            Ok(Some(phoenix_backend::types::subscriptions::Subs { squad, credits, personal }))
        })
    }
}

impl DiscordBackend {
    pub(super) fn guild_affinities_impl(&self) -> BoxFuture<Vec<phoenix_model::Id>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/affinities/guilds", None).await.map_err(api_err)?;
            Ok(parse_guild_affinities(&v))
        })
    }

    pub(super) fn user_affinities_impl(&self) -> BoxFuture<Vec<phoenix_backend::types::friends::Affinity>> {
        self.with_session(move |_, s| async move {
            let consent = s.rest.get_consent().await.map_err(api_err)?;
            if !phoenix_backend::types::friends::personalization_consented(&consent) {
                return Ok(Vec::new());
            }
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/affinities/v2/users", None).await.map_err(api_err)?;
            Ok(phoenix_backend::types::friends::parse_affinities(&v))
        })
    }

    pub(super) fn authorized_apps_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::authorized_apps::AuthorizedApp>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/oauth2/tokens", None).await.map_err(api_err)?;
            Ok(Some(phoenix_backend::types::authorized_apps::parse(&v)))
        })
    }
    pub(super) fn user_connections_impl(&self) -> BoxFuture<Option<Vec<phoenix_backend::types::connections::LinkedAccount>>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, "/users/@me/connections", None).await.map_err(api_err)?;
            Ok(Some(phoenix_backend::types::connections::parse(&v)))
        })
    }

    pub(super) fn connection_authorize_impl(&self, path: String) -> BoxFuture<Option<String>> {
        self.with_session(move |_, s| async move {
            let v = s.rest.request_json(reqwest::Method::GET, &path, None).await.map_err(api_err)?;
            Ok(v.get("url").and_then(serde_json::Value::as_str).filter(|u| u.starts_with("https://")).map(str::to_owned))
        })
    }
}

pub fn parse_guild_affinities(v: &serde_json::Value) -> Vec<phoenix_model::Id> {
    v.get("guild_affinities")
        .and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(|e| e.get("guild_id")?.as_str()?.parse().ok().map(phoenix_model::Id)).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod density_tests {
    use super::*;

    #[test]
    fn an_unset_density_reads_as_default_like_the_client() {
        assert_eq!(density_from_proto(0), Some(Density::Default));
        assert_eq!(density_from_proto(1), Some(Density::Compact));
        assert_eq!(density_from_proto(2), Some(Density::Cozy));
        assert_eq!(density_from_proto(3), Some(Density::Default));
        assert_eq!(density_from_proto(4), Some(Density::Default));
        assert_eq!(density_from_proto(9), None);
    }
}

#[cfg(test)]
mod affinity_tests {
    #[test]
    fn keeps_the_server_order() {
        let v = serde_json::json!({"guild_affinities": [{"guild_id": "30", "affinity": 1.5}, {"guild_id": "10", "affinity": 9.0}, {"affinity": 2.0}]});
        assert_eq!(super::parse_guild_affinities(&v), vec![phoenix_model::Id(30), phoenix_model::Id(10)]);
    }
}

#[cfg(test)]
mod mfa_tests {
    use super::*;
    use phoenix_api::error::ApiErrorBody;

    fn api(status: u16, code: u32, message: &str) -> ApiError {
        ApiError::Api { status, body: Box::new(ApiErrorBody { code, message: message.into(), ..Default::default() }), raw: String::new() }
    }

    #[test]
    fn login_mfa_errors_show_what_the_client_shows() {
        assert_eq!(mfa_err(api(400, 60008, "Invalid two-factor code")).0, "Invalid two-factor code");
        assert_eq!(mfa_err(api(400, 60006, "Invalid two-factor auth ticket")).0, "Invalid two-factor auth ticket");
        assert_eq!(mfa_err(api(401, 0, "")).0, phoenix_i18n::t!("login_mfa.error_generic").to_string());
        let limited = mfa_err(ApiError::RateLimited { retry_after: std::time::Duration::from_secs(30), global: false });
        assert!(limited.0.contains("30"));
        let captcha = mfa_err(ApiError::CaptchaRequired { sitekey: None, body: Box::default() });
        assert!(captcha.0.contains("captcha"));
    }

    #[test]
    fn invalid_form_body_shows_the_field_messages_not_the_generic_one() {
        let body: ApiErrorBody = serde_json::from_str(
            r#"{"message":"Corps de formulaire non valide","code":50035,"errors":{"login":{"_errors":[{"code":"INVALID_LOGIN","message":"Identifiant ou mot de passe invalide."}]},"password":{"_errors":[{"code":"INVALID_LOGIN","message":"Identifiant ou mot de passe invalide."}]}}}"#,
        )
        .unwrap();
        let e = super::super::login_err(ApiError::Api { status: 400, body: Box::new(body), raw: String::new() });
        let (login, password) = BackendError::field_errors(&e.0).unwrap();
        assert_eq!(login, Some("Identifiant ou mot de passe invalide."));
        assert_eq!(password, Some("Identifiant ou mot de passe invalide."));
        let only_pw: ApiErrorBody = serde_json::from_str(
            r#"{"message":"Invalid Form Body","code":50035,"errors":{"password":{"_errors":[{"code":"BASE_TYPE_REQUIRED","message":"This field is required"}]}}}"#,
        )
        .unwrap();
        let e = super::super::login_err(ApiError::Api { status: 400, body: Box::new(only_pw), raw: String::new() });
        assert_eq!(BackendError::field_errors(&e.0), Some((None, Some("This field is required"))));
        let bare = super::super::login_err(api(400, 50035, "Invalid Form Body"));
        assert!(BackendError::field_errors(&bare.0).is_none());
        assert_eq!(bare.0, "Invalid Form Body");
        let captcha = super::super::login_err(ApiError::CaptchaRequired { sitekey: Some("k".into()), body: Box::default() });
        assert!(!captcha.0.contains("Some(") && !captcha.0.contains("sitekey"));
    }

    #[test]
    fn login_states_follow_the_client() {
        use phoenix_backend::backend::AccountStatus;
        assert_eq!(super::super::login_err(api(400, 20013, "Account disabled")).account_status(), Some(AccountStatus::Disabled));
        assert_eq!(
            super::super::login_err(api(400, 20011, "Account scheduled for deletion")).account_status(),
            Some(AccountStatus::ScheduledForDeletion)
        );
        let location: ApiErrorBody = serde_json::from_str(
            r#"{"message":"Invalid Form Body","code":50035,"errors":{"login":{"_errors":[{"code":"ACCOUNT_LOGIN_VERIFICATION_EMAIL","message":"New login location detected, please check your e-mail."}]}}}"#,
        )
        .unwrap();
        let e = super::super::login_err(ApiError::Api { status: 400, body: Box::new(location), raw: String::new() });
        assert_eq!(BackendError::field_errors(&e.0), Some((Some("New login location detected, please check your e-mail."), None)));
        let limited = super::super::login_err(ApiError::RateLimited { retry_after: std::time::Duration::from_secs(12), global: false });
        assert!(limited.0.contains("12") && limited.account_status().is_none());
    }
}
