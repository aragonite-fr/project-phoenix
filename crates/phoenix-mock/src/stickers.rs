use phoenix_backend::types::pickers::{StickerData, StickerPackData};
use phoenix_model::{Id, StickerFormat};

const GUILD_STICKER_BASE: u64 = 800_000;
const SPARK: Id = Id(801_001);

pub(crate) fn for_guild(guild: Id) -> Option<StickerData> {
    (100..110).contains(&guild.0).then(|| StickerData {
        id: Id(GUILD_STICKER_BASE + guild.0),
        name: "Phoenix".into(),
        description: "The Phoenix mascot".into(),
        tags: "phoenix, bird".into(),
        format: StickerFormat::Png,
        guild: Some(guild),
    })
}

fn spark() -> StickerData {
    StickerData {
        id: SPARK,
        name: "Spark".into(),
        description: "A twinkling golden star".into(),
        tags: "star, spark, celebrate".into(),
        format: StickerFormat::Lottie,
        guild: None,
    }
}

pub(crate) fn pack() -> StickerPackData {
    StickerPackData {
        id: Id(801_000),
        name: "Demo greetings".into(),
        stickers: vec![spark()],
    }
}

pub(crate) fn by_id(id: Id) -> Option<StickerData> {
    if id == SPARK {
        return Some(spark());
    }
    for_guild(Id(id.0.checked_sub(GUILD_STICKER_BASE)?))
}

pub(crate) fn media(host: &str, path: &str) -> Option<(&'static str, &'static [u8])> {
    let (id, ext) = path.strip_prefix("/stickers/")?.split_once('.')?;
    let sticker = by_id(Id(id.parse().ok()?))?;
    match (host, ext, sticker.format) {
        ("media.discordapp.net", "png", StickerFormat::Png) => Some((
            "image/png",
            include_bytes!("../../../packaging/icons/hicolor/128x128/apps/io.github.RoxasYTB.DiscordPhoenix.png"),
        )),
        ("cdn.discordapp.com", "json", StickerFormat::Lottie) => Some(("application/json", include_bytes!("spark.json"))),
        _ => None,
    }
}
