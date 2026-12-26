use ::url::Url;

use crate::protocol::Launch;

const DOMAIN: &str = "discordsays.com";

pub fn launch_url(launch: &Launch) -> String {
    let mut url = format!("https://{}.{DOMAIN}/?", launch.app_id);
    let mut query = ::url::form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("instance_id", &launch.instance_id)
        .append_pair("launch_id", &launch.launch_id)
        .append_pair("location_id", &launch.location_id)
        .append_pair("channel_id", &launch.channel_id.to_string());
    if let Some(guild) = launch.guild_id {
        query.append_pair("guild_id", &guild.to_string());
    }
    query.append_pair("frame_id", &launch.frame_id).append_pair("platform", "desktop");
    if let Some(ticket) = &launch.proxy_ticket {
        query.append_pair("discord_proxy_ticket", ticket);
    }
    url.push_str(&query.finish());
    url
}

pub fn navigation_allowed(app_id: u64, target: &str) -> bool {
    let Ok(url) = Url::parse(target) else { return false };
    url.scheme() == "https"
        && url.host_str() == Some(format!("{app_id}.{DOMAIN}").as_str())
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_stays_on_the_application_origin() {
        assert!(navigation_allowed(42, "https://42.discordsays.com/"));
        assert!(navigation_allowed(42, "https://42.discordsays.com/a/b?c=d#e"));
        for refused in [
            "http://42.discordsays.com/",
            "https://42.discordsays.com.evil.fr/",
            "https://user@42.discordsays.com/",
            "https://:pass@42.discordsays.com/",
            "https://42.discordsays.com@evil.fr/",
            "https://43.discordsays.com/",
            "https://discordsays.com/",
            "https://a.42.discordsays.com/",
            "https://42.discordsays.com:8443/",
            "file:///etc/passwd",
            "data:text/html,x",
            "about:blank",
            "",
        ] {
            assert!(!navigation_allowed(42, refused), "{refused}");
        }
    }

    #[test]
    fn launch_url_carries_the_launch_parameters() {
        let mut launch = Launch {
            app_id: 42,
            instance_id: "i-1".into(),
            launch_id: "2".into(),
            location_id: "gc-3-4".into(),
            channel_id: 4,
            guild_id: Some(3),
            frame_id: "f".into(),
            proxy_ticket: None,
            title: String::new(),
        };
        assert_eq!(
            launch_url(&launch),
            "https://42.discordsays.com/?instance_id=i-1&launch_id=2&location_id=gc-3-4&channel_id=4&guild_id=3&frame_id=f&platform=desktop"
        );
        launch.guild_id = None;
        launch.proxy_ticket = Some("a&b=c".into());
        let url = launch_url(&launch);
        assert!(!url.contains("guild_id"));
        assert!(url.ends_with("&platform=desktop&discord_proxy_ticket=a%26b%3Dc"));
        assert!(navigation_allowed(42, &url));
    }
}
