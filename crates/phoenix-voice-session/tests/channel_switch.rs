use std::sync::{Arc, Mutex};

use phoenix_api::gateway::GatewayCommand;
use phoenix_api::models::{Channel, ChannelType, Snowflake, VoiceServerUpdate, VoiceState};
use phoenix_api::{Cache, GatewayEvent, GatewayHandle};
use phoenix_backend::backend::AppEvent;
use phoenix_backend::hooks::Emit;
use phoenix_backend::types::voice::{VoiceStatus, VoiceUiEvent};
use phoenix_voice_session::call::manager;

const ME: u64 = 42;

fn own_state(guild: u64, channel: u64) -> GatewayEvent {
    GatewayEvent::VoiceStateUpdate(Box::new(VoiceState {
        user_id: Snowflake(ME),
        guild_id: Some(Snowflake(guild)),
        channel_id: Some(Snowflake(channel)),
        ..Default::default()
    }))
}

fn server_without_endpoint(guild: u64) -> GatewayEvent {
    GatewayEvent::VoiceServerUpdate(VoiceServerUpdate {
        guild_id: Some(Snowflake(guild)),
        channel_id: None,
        endpoint: None,
        token: String::new(),
    })
}

#[test]
fn switching_guilds_ignores_the_previous_voice_server() {
    phoenix_api::paths::sandbox();
    let cache = Cache::default();
    for (guild, channel) in [(1, 100), (2, 200)] {
        assert!(cache.apply(&GatewayEvent::ChannelCreate(Box::new(Channel {
            id: Snowflake(channel),
            guild_id: Some(Snowflake(guild)),
            kind: ChannelType::GuildVoice,
            ..Default::default()
        }))));
    }

    let (gateway, mut receiver) = GatewayHandle::detached();
    let mut commands = || {
        std::iter::from_fn(|| receiver.try_recv().ok())
            .map(|cmd| match cmd {
                GatewayCommand::UpdateVoiceState(v) => (v.guild_id, v.channel_id),
                other => panic!("unexpected gateway command: {other:?}"),
            })
            .collect::<Vec<_>>()
    };
    let statuses = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&statuses);
    let emit: Emit = Arc::new(move |event: AppEvent| {
        if let AppEvent::Voice(VoiceUiEvent::Status(status)) = event {
            recorded.lock().unwrap().push(status);
        }
    });
    let take_statuses = || std::mem::take(&mut *statuses.lock().unwrap());
    let manager = manager();

    manager.join(&emit, &gateway, &cache, Some(100)).unwrap();
    assert_eq!(commands(), [(Some(Snowflake(1)), Some(Snowflake(100)))]);
    assert_eq!(take_statuses(), [VoiceStatus::AwaitingEndpoint]);

    manager.join(&emit, &gateway, &cache, Some(200)).unwrap();
    assert_eq!(commands(), [(Some(Snowflake(2)), Some(Snowflake(200)))]);
    assert_eq!(take_statuses(), [VoiceStatus::AwaitingEndpoint]);

    manager.on_gateway(&emit, ME, &own_state(1, 100));
    assert!(take_statuses().is_empty());
    manager.on_gateway(&emit, ME, &server_without_endpoint(1));
    assert!(take_statuses().is_empty());

    manager.on_gateway(&emit, ME, &own_state(2, 200));
    assert!(take_statuses().is_empty());
    manager.on_gateway(&emit, ME, &server_without_endpoint(2));
    assert_eq!(take_statuses(), [VoiceStatus::AwaitingEndpoint]);
    assert!(commands().is_empty());

    manager.join(&emit, &gateway, &cache, None).unwrap();
    assert_eq!(commands(), [(Some(Snowflake(2)), None)]);
    assert_eq!(take_statuses(), [VoiceStatus::Idle]);
}
