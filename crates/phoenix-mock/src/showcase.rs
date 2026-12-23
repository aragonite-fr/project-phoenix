use phoenix_model::*;

pub fn messages(channel: Id, guild: Id, other_channel: Id, next_id: &mut u64, ts: i64) -> Vec<Message> {
    let mut out: Vec<(u64, Message)> = Vec::new();
    let push = |author: u64, m: Message, out: &mut Vec<(u64, Message)>| out.push((author, m));
    let text = |s: &str| Message { content: s.to_owned().into(), ..Default::default() };
    let at = |kind: AttachmentKind, name: &str, w: u32, h: u32, size: u64| Attachment {
        id: Default::default(),
        filename: name.to_owned().into(),
        url: media(name),
        width: w,
        height: h,
        is_image: kind == AttachmentKind::Image,
        size,
        kind,
        original: SharedString::default(),
        spoiler: false,
        harm: 0,
        unscanned: 0,
        description: None,
        voice: None,
        clip: false,
        thumbnail: false,
    };
    let now = ts;

    push(3, text("**bold** *italic* _italic_ __underline__ ~~strike~~ ***bold italic*** __*underlined italic*__"), &mut out);
    push(3, text(&format!("||a hidden spoiler|| · [a masked link](https://example.com) · `inline code` · <t:{}:R> · <t:{}:f>", now - 3600, now)), &mut out);
    push(4, text("# Heading 1\n## Heading 2\n### Heading 3\n-# subtext under the headings"), &mut out);
    push(4, text("- first item\n- second item\n  - nested item\n1. ordered one\n2. ordered two"), &mut out);
    push(5, text("> a block quote\n> spanning two lines\nand a line after it"), &mut out);
    push(
        5,
        text("```rust\nfn main() {\n    let answer = 42; // the answer\n    println!(\"{answer}\");\n}\n```"),
        &mut out,
    );
    push(
        6,
        Message {
            content: "https://example.com/article".into(),
            embeds: vec![Embed {
                color: None,
                provider: Some("Example News".into()),
                title: Some("A link preview with a thumbnail".into()),
                description: Some("Link previews show the provider, a linked title, a short description and a small thumbnail on the right.".into()),
                url: Some("https://example.com/article".into()),
                kind: Some("article".into()),
                thumbnail: Some(EmbedMedia { url: media("thumb.png"), width: 400, height: 400 }),
                ..Default::default()
            }],
            ..Default::default()
        },
        &mut out,
    );
    push(
        7,
        Message {
            embeds: vec![Embed {
                color: Some(0x5865F2),
                title: Some("Rich embed".into()),
                description: Some("Embeds support **markdown**, [links](https://example.com) and fields.".into()),
                url: Some("https://example.com".into()),
                kind: Some("rich".into()),
                author: Some(EmbedAuthor { name: "Embed author".into(), url: Some("https://example.com".into()), icon: None }),
                fields: vec![
                    EmbedField { name: "Inline field".into(), value: "one".into(), inline: true },
                    EmbedField { name: "Inline field".into(), value: "two".into(), inline: true },
                    EmbedField { name: "Inline field".into(), value: "three".into(), inline: true },
                    EmbedField { name: "Full-width field".into(), value: "Takes a whole row of the grid.".into(), inline: false },
                ],
                footer: Some(EmbedFooter { text: "Footer text".into(), icon: None }),
                timestamp: Some(now),
                ..Default::default()
            }],
            ..Default::default()
        },
        &mut out,
    );
    push(
        6,
        Message {
            content: "https://example.com/watch?v=phoenix".into(),
            embeds: vec![Embed {
                color: Some(0xFF0000),
                provider: Some("VideoSite".into()),
                title: Some("A video embed".into()),
                url: Some("https://example.com/watch?v=phoenix".into()),
                kind: Some("video".into()),
                thumbnail: Some(EmbedMedia { url: media("video.png"), width: 1280, height: 720 }),
                video: Some(EmbedMedia { url: "https://example.invalid/embed".into(), width: 1280, height: 720 }),
                ..Default::default()
            }],
            ..Default::default()
        },
        &mut out,
    );
    push(
        7,
        Message {
            embeds: vec![Embed {
                color: Some(0xF0B232),
                provider: Some("Status page".into()),
                provider_url: Some("https://example.com".into()),
                title: Some("Embed with a thumbnail and a footer".into()),
                description: Some("The footer spans the whole embed, under the thumbnail.".into()),
                kind: Some("rich".into()),
                thumbnail: Some(EmbedMedia { url: media("thumb.png"), width: 400, height: 400 }),
                fields: vec![
                    EmbedField { name: "Uptime".into(), value: "99.9 %".into(), inline: true },
                    EmbedField { name: "Region".into(), value: "Europe".into(), inline: true },
                ],
                footer: Some(EmbedFooter { text: "Checked every minute".into(), icon: None }),
                timestamp: Some(now),
                ..Default::default()
            }],
            ..Default::default()
        },
        &mut out,
    );
    push(
        6,
        Message {
            content: "spoiler link ||https://example.com/ending||".into(),
            embeds: vec![Embed {
                provider: Some("Example News".into()),
                title: Some("The ending, explained".into()),
                description: Some("A link sent inside a spoiler hides its embed until it is clicked.".into()),
                url: Some("https://example.com/ending".into()),
                kind: Some("article".into()),
                ..Default::default()
            }],
            ..Default::default()
        },
        &mut out,
    );
    let post = |img: &str, text: bool| Embed {
        color: Some(0x1D9BF0),
        provider: text.then(|| "SocialSite".into()),
        description: text.then(|| "A post with three pictures: the client merges the embeds that share a url into one.".into()),
        url: Some("https://example.com/post/1".into()),
        kind: Some("rich".into()),
        image: Some(EmbedMedia { url: media(img), width: 1280, height: 720 }),
        ..Default::default()
    };
    push(
        6,
        Message {
            content: "https://example.com/post/1".into(),
            embeds: phoenix_model::merge_embeds_on_url(vec![post("photo.png", true), post("video.png", false), post("thumb.png", false)]),
            ..Default::default()
        },
        &mut out,
    );
    push(3, Message { attachments: vec![at(AttachmentKind::Image, "photo.png", 1280, 720, 345_678)], ..Default::default() }, &mut out);
    push(3, Message { attachments: vec![at(AttachmentKind::Image, "SPOILER_photo.png", 1280, 720, 345_678)], ..Default::default() }, &mut out);
    push(
        3,
        Message {
            attachments: vec![
                at(AttachmentKind::Image, "one.png", 800, 600, 1),
                at(AttachmentKind::Image, "two.png", 800, 600, 1),
                at(AttachmentKind::Image, "three.png", 800, 600, 1),
            ],
            ..Default::default()
        },
        &mut out,
    );
    push(
        3,
        Message {
            attachments: ["photo.png", "one.png", "two.png", "four.png", "five.png"].iter().map(|n| at(AttachmentKind::Image, n, if *n == "five.png" { 1080 } else { 1920 }, if *n == "five.png" { 1350 } else { 1080 }, 1)).collect(),
            ..Default::default()
        },
        &mut out,
    );
    push(4, Message { attachments: vec![at(AttachmentKind::Video, "clip.mp4", 1280, 720, 9_800_000)], ..Default::default() }, &mut out);
    push(4, Message { attachments: vec![at(AttachmentKind::Video, "SPOILER_clip.mp4", 1280, 720, 9_800_000)], ..Default::default() }, &mut out);
    push(4, Message { attachments: vec![at(AttachmentKind::Audio, "voice-note.ogg", 0, 0, 482_000)], ..Default::default() }, &mut out);
    let wave: Vec<u8> = (0..64u32).map(|i| (40 + (i * 37 % 160) + if i % 7 < 3 { 50 } else { 0 }) as u8).collect();
    push(
        3,
        Message {
            attachments: vec![Attachment {
                voice: Some(phoenix_model::VoiceMeta { duration_secs: 7.4, waveform: { use base64::Engine as _; base64::engine::general_purpose::STANDARD.encode(phoenix_voice::audio::voice_message::waveform(&wave)) }.into() }),
                ..at(AttachmentKind::Audio, "voice-message.ogg", 0, 0, 61_440)
            }],
            flags: phoenix_voice::audio::voice_message::FLAG_IS_VOICE_MESSAGE,
            ..Default::default()
        },
        &mut out,
    );
    push(5, Message { attachments: vec![at(AttachmentKind::File, "phoenix-0.1.0.tar.gz", 0, 0, 4_213_337)], ..Default::default() }, &mut out);
    push(
        5,
        Message { attachments: vec![Attachment { filename: "Wumpus wave".into(), url: phoenix_media::lottie::url(WUMPUS_WAVE), kind: AttachmentKind::Sticker(phoenix_media::StickerFormat::Lottie), ..Default::default() }], ..Default::default() },
        &mut out,
    );
    push(
        6,
        Message {
            content: "Soundboard sample: <sound:900:901>".into(),
            soundboard_sounds: vec![phoenix_model::SoundboardSound {
                id: Id(901),
                guild: Some(guild),
                name: Some("Synth chime".into()),
                emoji_name: Some("🎵".into()),
                ..Default::default()
            }],
            ..Default::default()
        },
        &mut out,
    );
    push(6, Message { edited: true, content: "this message was edited".into(), ..Default::default() }, &mut out);
    push(
        6,
        Message {
            content: "a forwarded message keeps its origin".into(),
            forward: Some(Forward { guild: Some(guild), channel: other_channel, timestamp: now - 7200 }),
            ..Default::default()
        },
        &mut out,
    );
    push(7, Message { content: "".into(), ..Default::default() }, &mut out);
    let poll_id = Id(*next_id + out.len() as u64);
    phoenix_discord::message_store::insert(
        poll_id,
        phoenix_discord::message_store::Parts {
            app: Id(0),
            flags: 0,
            components: vec![],
            poll: Some(phoenix_discord::message_store::PollView {
                question: "Which theme do you use?".into(),
                answers: ["Dark", "Light", "Ash", "Onyx"]
                    .iter()
                    .enumerate()
                    .map(|(i, t)| phoenix_discord::message_store::PollAnswer { id: i as u32 + 1, text: (*t).into(), emoji: None, count: [7, 2, 3, 1][i], me: i == 0 })
                    .collect(),
                multi: false,
                expiry: Some(chrono::Utc::now().timestamp() + 86_400),
                finalized: false,
            }),
        },
    );
    push(6, Message { content: "".into(), ..Default::default() }, &mut out);
    let flagged_id = Id(*next_id + out.len() as u64);
    let flagged = |name: &str, flags: u64| phoenix_api::models::GalleryItem {
        media: phoenix_api::models::UnfurledMedia {
            url: media(name).to_string(),
            width: Some(640),
            height: Some(360),
            content_type: Some("image/png".into()),
            content_scan_metadata: Some(phoenix_api::models::ContentScanMetadata { version: Some(4), flags }),
            ..Default::default()
        },
        description: None,
        spoiler: false,
    };
    phoenix_discord::message_store::insert(
        flagged_id,
        phoenix_discord::message_store::Parts {
            app: Id(0),
            flags: phoenix_api::models::FLAG_IS_COMPONENTS_V2,
            components: vec![phoenix_api::models::Component::MediaGallery(phoenix_api::models::MediaGallery {
                id: None,
                items: vec![flagged("photo.png", 2), flagged("thumb.png", 0)],
            })],
            poll: None,
        },
    );
    for (author, kind) in [(8, MessageKind::Join), (3, MessageKind::Boost(1)), (4, MessageKind::Pin), (5, MessageKind::ThreadCreated), (6, MessageKind::Call)] {
        let content = if kind == MessageKind::ThreadCreated { "Release planning" } else { "" };
        push(author, Message { kind, content: content.into(), ..Default::default() }, &mut out);
    }
    push(6, Message { kind: MessageKind::Call, call: Some(CallInfo { participants: vec![Id(6), Id(1)], duration_ms: Some(23 * 60_000) }), ..Default::default() }, &mut out);
    push(7, Message { kind: MessageKind::Call, call: Some(CallInfo { participants: vec![Id(7)], duration_ms: Some(12_000) }), ..Default::default() }, &mut out);
    push(5, Message { kind: MessageKind::RecipientRemove(None), ..Default::default() }, &mut out);
    push(4, Message { kind: MessageKind::ChannelNameChange, content: "release-notes".into(), ..Default::default() }, &mut out);
    push(3, Message { kind: MessageKind::Boost(3), content: "2".into(), ..Default::default() }, &mut out);
    push(2, Message { kind: MessageKind::OtherSystem, type_id: 12, content: "Phoenix #annonces".into(), ..Default::default() }, &mut out);
    push(2, Message { kind: MessageKind::OtherSystem, type_id: 16, ..Default::default() }, &mut out);
    push(6, Message { kind: MessageKind::StageStart, content: "Office hours".into(), ..Default::default() }, &mut out);
    push(7, Message { kind: MessageKind::OtherSystem, type_id: 30, ..Default::default() }, &mut out);
    let sys = |type_id: u8, data: SysData| Message { kind: MessageKind::OtherSystem, type_id, sys: Some(Box::new(data)), ..Default::default() };
    push(5, sys(25, SysData { tier_name: Some("Gold".into()), months: 3, ..Default::default() }), &mut out);
    push(6, sys(32, SysData { app_name: Some("Phoenix Bot".into()), ..Default::default() }), &mut out);
    push(6, sys(33, SysData { app_name: Some("Phoenix Bot".into()), ..Default::default() }), &mut out);
    push(6, sys(34, SysData::default()), &mut out);
    push(4, Message { content: (chrono::Utc::now() + chrono::Duration::hours(2)).to_rfc3339().into(), ..sys(36, SysData::default()) }, &mut out);
    push(4, sys(38, SysData::default()), &mut out);
    push(4, sys(39, SysData::default()), &mut out);
    push(5, sys(44, SysData { product: Some("Wallpaper pack".into()), ..Default::default() }), &mut out);
    push(2, sys(52, SysData::default()), &mut out);
    push(2, sys(53, SysData::default()), &mut out);
    push(3, sys(61, SysData { mention: Some(Id(7)), ..Default::default() }), &mut out);
    push(3, sys(58, SysData::default()), &mut out);
    let am = |kind: &str, fields: &[(&str, &str)], desc: &str| Message {
        kind: MessageKind::OtherSystem,
        type_id: 24,
        embeds: vec![Embed {
            kind: Some(kind.to_owned().into()),
            description: (!desc.is_empty()).then(|| desc.to_owned().into()),
            fields: fields.iter().map(|(n, v)| EmbedField { name: (*n).into(), value: v.to_string().into(), inline: false }).collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let oc = other_channel.0.to_string();
    let raid_at = (chrono::Utc::now() - chrono::Duration::minutes(25)).to_rfc3339();
    push(5, am("auto_moderation_message", &[("rule_name", "Block mentions and invite links"), ("channel_id", &oc), ("keyword", r"(?:https?://)?(?:www\.|ptb\.|canary\.)?(?:discord(?:app)?\.com/invite|discord\.gg)/([a-zA-Z0-9-_]+) free nitro"), ("keyword_matched_content", "free nitro"), ("decision_outcome", "blocked")], "get your free nitro here"), &mut out);
    push(6, am("auto_moderation_message", &[("rule_name", "Flag invite links"), ("channel_id", &oc), ("flagged_message_id", "42"), ("decision_outcome", "flagged")], "<@3> join my **server** 🔥 https://discord.gg/example ||now||"), &mut out);
    push(7, am("auto_moderation_message", &[("rule_name", "Mention spam"), ("channel_id", &oc), ("keyword", "@everyone"), ("timeout_duration", "600"), ("decision_outcome", "blocked")], "@everyone look at this"), &mut out);
    push(8, am("auto_moderation_message", &[("rule_name", "Member names"), ("quarantine_user", "nickname"), ("quarantine_user_action", "quarantine_user"), ("quarantine_event", "username_update")], ""), &mut out);
    for (cb, outcome) in [("MODAL", "flagged"), ("MODAL", "blocked"), ("CHANNEL_MESSAGE_WITH_SOURCE", "flagged"), ("CHANNEL_MESSAGE_WITH_SOURCE", "blocked")] {
        let fields = [("rule_name", "Block spam words"), ("channel_id", &*oc), ("application_name", "Phoenix Bot"), ("interaction_callback_type", cb), ("interaction_user_id", "7"), ("keyword", "nitro"), ("keyword_matched_content", "nitro"), ("decision_outcome", outcome)];
        push(6, am("auto_moderation_message", &fields, "Claim your *free* nitro, <@7>"), &mut out);
    }
    push(4, am("auto_moderation_notification", &[("notification_type", "raid"), ("join_attempts", "120"), ("raid_datetime", &raid_at), ("raid_type", "JOIN_RAID")], ""), &mut out);
    push(4, am("auto_moderation_notification", &[("notification_type", "mention_raid"), ("raid_datetime", &raid_at)], ""), &mut out);
    push(4, am("auto_moderation_notification", &[("notification_type", "activity_alerts_enabled"), ("action_by_user_id", "3")], ""), &mut out);
    push(2, Message { kind: MessageKind::OtherSystem, type_id: 48, content: "Your server boost will expire soon.".into(), ..Default::default() }, &mut out);
    push(6, sys(49, SysData { app_name: Some("Phoenix Lobby".into()), ..Default::default() }), &mut out);
    push(6, sys(51, SysData { app_name: Some("Phoenix Quest".into()), ..Default::default() }), &mut out);
    push(7, sys(65, SysData::default()), &mut out);
    push(7, Message { call: Some(CallInfo { participants: vec![Id(7), Id(3), Id(4), Id(5)], duration_ms: Some(95 * 60_000) }), ..sys(65, SysData::default()) }, &mut out);
    push(2, text("<a:a_Kanna1:1572196395941892188><a:a_Kanna2:1572196427612815391><a:a_Kanna3:1572196459565158461>\n<a:a_Kanna1:1572196395941892188><a:a_Kanna2:1572196427612815391><a:a_Kanna3:1572196459565158461>\n<a:a_Kanna1:1572196395941892188><a:a_Kanna2:1572196427612815391><a:a_Kanna3:1572196459565158461>"), &mut out);
    push(2, text("🟦🟦🟦\n🟦🟨🟦\n🟦🟦🟦"), &mut out);
    push(3, text("<https://example.com/no-embed> · [docs **Phoenix**](https://example.com/docs) · https://en.wikipedia.org/wiki/Rust_(programming_language)"), &mut out);
    out.into_iter()
        .enumerate()
        .map(|(i, (author, m))| Message { id: Id(*next_id + 1 + i as u64), channel, author: Id(author), timestamp: ts + 60 * (i as i64 + 1), ..m })
        .collect::<Vec<_>>()
        .tap(|v| *next_id += v.len() as u64)
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl<T> Tap for T {}

use gpui::SharedString;

fn media(name: &str) -> SharedString {
    let png = name.rsplit_once('.').map_or(name.to_owned(), |(b, _)| format!("{b}.png"));
    match std::env::var("PHX_MOCK_MEDIA_DIR").map(|d| format!("{d}/{png}")) {
        Ok(p) if std::path::Path::new(&p).exists() => format!("local/{p}").into(),
        _ => format!("https://example.invalid/{name}").into(),
    }
}

pub const WUMPUS_WAVE: u64 = 749054660769218631;

pub fn sticker_json(sticker: u64, guild: bool) -> serde_json::Value {
    match (sticker, guild) {
        (WUMPUS_WAVE, false) => serde_json::json!({"id": WUMPUS_WAVE.to_string(), "name": "Wumpus wave", "description": "Hi from the demo server", "tags": "wave", "format_type": 3, "guild_id": "9002"}),
        (WUMPUS_WAVE, true) => serde_json::json!({"id": "9002", "name": "Secret Garden", "icon": null, "features": [], "stickers": []}),
        _ => serde_json::Value::Null,
    }
}

pub fn emoji_source(emoji: u64) -> serde_json::Value {
    let kanna = |a: bool| {
        serde_json::json!([
            {"id": "1572196395941892188", "name": "a_Kanna1", "animated": a},
            {"id": "1572196427612815391", "name": "a_Kanna2", "animated": a},
            {"id": "1572196459565158461", "name": "a_Kanna3", "animated": a},
        ])
    };
    match emoji {
        1572196395941892188 => serde_json::json!({"type": "GUILD", "guild": {"id": "102", "name": "Discord Phoenix", "icon": null, "features": [], "emojis": kanna(true)}}),
        1572196427612815391 => serde_json::json!({"type": "GUILD", "guild": {"id": "9001", "name": "Kanna Club", "icon": null, "features": ["DISCOVERABLE", "COMMUNITY"], "approximate_presence_count": 1284, "approximate_member_count": 9120, "emojis": kanna(true)}}),
        1572196459565158461 => serde_json::json!({"type": "GUILD", "guild": {"id": "9002", "name": "Secret Garden", "icon": null, "features": [], "emojis": kanna(true)}}),
        _ => serde_json::Value::Null,
    }
}

pub fn a11y_messages(channel: Id, next_id: &mut u64, ts: i64) -> Vec<Message> {
    let mut id = || {
        *next_id += 1;
        Id(*next_id)
    };
    let message = |id: Id, content: &str| Message { id, channel, author: Id(3), timestamp: ts, content: content.to_owned().into(), ..Default::default() };
    let button = |custom: &str, label: &str| serde_json::json!({"type": 2, "style": 1, "custom_id": custom, "label": label});
    let row = |custom: &str, label: &str| serde_json::json!({"type": 1, "components": [button(custom, label)]});
    let text = |content: &str| serde_json::json!({"type": 10, "content": content});
    let section = || serde_json::json!({"type": 9, "components": [text("section")], "accessory": {"type": 11, "media": {"url": media("thumb.png")}}});

    let v2 = message(id(), "");
    let raw = serde_json::json!({
        "id": v2.id.0.to_string(), "channel_id": channel.0.to_string(), "flags": 32768,
        "author": {"id": "3", "username": "bot", "discriminator": "0"},
        "content": "", "timestamp": "2026-01-01T00:00:00+00:00", "type": 0,
        "components": [
            {"type": 17, "components": [text("\u{1F389} <@1> twice"), row("zorg-inner", "Inner row"), section()]},
            row("zorg-outer", "Outer row"),
            section(),
            text("\u{1F389} <@1> twice"),
            {"type": 17, "spoiler": true, "components": [row("zorg-covered", "zorglub-component")]},
            {"type": 13, "spoiler": true, "file": {"url": media("zorglub-file.bin")}},
        ]
    });
    if let Ok(m) = serde_json::from_value::<phoenix_api::models::Message>(raw) {
        phoenix_discord::message_store::record(&m);
    }

    let linked = Embed { title: Some("||zorglub-linked||".into()), url: Some("https://example.com/linked".into()), ..Default::default() };
    let secret = Message { embeds: vec![linked], ..message(id(), "zorg secret ||zorglub-content||") };
    let reply = Message { reply_to: Some(secret.id), ..message(id(), "zorg reply") };
    let embed = Embed { title: Some("||zorglub-title||".into()), description: Some("||zorglub-description||".into()), ..Default::default() };
    let attachment = |kind: AttachmentKind, filename: &str, url: &str| Attachment {
        filename: filename.to_owned().into(),
        url: media(url),
        width: 64,
        height: 64,
        is_image: kind == AttachmentKind::Image,
        size: 12,
        kind,
        ..Default::default()
    };
    let twice = Message {
        attachments: vec![
            attachment(AttachmentKind::File, "zorg-twice.bin", "zorg-twice.bin"),
            attachment(AttachmentKind::File, "zorg-twice.bin", "zorg-twice.bin"),
            attachment(AttachmentKind::Image, "thumb.png", "thumb.png"),
            attachment(AttachmentKind::Image, "thumb.png", "thumb.png"),
        ],
        embeds: vec![embed.clone(), embed],
        ..message(id(), "zorgdup")
    };
    let link = "https://example.com/covered";
    let covered = Message {
        embeds: vec![Embed { title: Some("zorglub-covered".into()), url: Some(link.into()), ..Default::default() }],
        ..message(id(), &format!("||{link}||"))
    };
    vec![v2, twice, secret, reply, covered]
}

