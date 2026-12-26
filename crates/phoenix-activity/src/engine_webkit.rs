use std::path::Path;

use gtk::gio::Cancellable;
use gtk::prelude::*;
use javascriptcore::ValueExt;
use phoenix_activity::protocol::{Command, Event, Launch};
use phoenix_activity::url::{launch_url, navigation_allowed};
use tao::event_loop::EventLoopProxy;
use tao::platform::unix::WindowExtUnix;
use tao::window::Window;
use webkit2gtk::{
    CookieManagerExt, CookiePersistentStorage, DownloadExt, FileChooserRequestExt, NavigationPolicyDecision, NavigationPolicyDecisionExt, PermissionRequestExt,
    PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt, Settings, URIRequestExt, UserContentInjectedFrames,
    UserContentManager, UserContentManagerExt, UserScript, UserScriptInjectionTime, WebContext, WebContextExt, WebView, WebViewExt, WebsiteDataManager,
};

use crate::{Inbox, emit};

#[cfg(debug_assertions)]
const TEST_PAGE: &str = include_str!("test_page.html");

pub struct Engine(WebView);

fn sandboxed_context(dir: &Path) -> Result<WebContext, String> {
    let path = dir.to_str().ok_or("the data directory is not valid UTF-8")?;
    let data = WebsiteDataManager::builder().base_data_directory(path).base_cache_directory(path).build();
    let context = WebContext::with_website_data_manager(&data);
    context.set_sandbox_enabled(true);
    if !context.is_sandbox_enabled() {
        return Err("the web process sandbox could not be enabled".into());
    }
    if let Some(cookies) = context.cookie_manager() {
        cookies.set_persistent_storage(&format!("{path}/cookies"), CookiePersistentStorage::Text);
    }
    context.connect_download_started(|_, download| download.cancel());
    Ok(context)
}

fn create_view(context: &WebContext, mut inbox: Inbox) -> Result<WebView, String> {
    let manager = UserContentManager::new();
    let shim = phoenix_activity::shim(&inbox.secret);
    manager.add_script(&UserScript::new(&shim, UserContentInjectedFrames::TopFrame, UserScriptInjectionTime::Start, &[], &[]));
    let settings = Settings::builder()
        .enable_developer_extras(false)
        .enable_media_stream(false)
        .enable_webrtc(false)
        .javascript_can_access_clipboard(false)
        .javascript_can_open_windows_automatically(false)
        .enable_webgl(true)
        .enable_webaudio(true)
        .build();
    let view = WebView::builder().web_context(context).user_content_manager(&manager).settings(&settings).build();

    let source = view.downgrade();
    let inbox = std::cell::RefCell::new(move |uri: &str, body: &str| inbox.receive(uri, body));
    manager.connect_script_message_received(Some("ipc"), move |_, result| {
        let Some(uri) = source.upgrade().and_then(|v| v.uri()) else { return };
        let Some(value) = result.js_value() else { return };
        (inbox.borrow_mut())(&uri, &value.to_str());
    });
    if !manager.register_script_message_handler("ipc") {
        return Err("the page message handler could not be registered".into());
    }
    Ok(view)
}

fn restrict(view: &WebView, app_id: u64) {
    view.connect_decide_policy(move |_, decision, kind| {
        let allowed = match kind {
            PolicyDecisionType::NavigationAction => decision
                .downcast_ref::<NavigationPolicyDecision>()
                .and_then(|d| d.navigation_action())
                .and_then(|a| a.request())
                .and_then(|r| r.uri())
                .is_some_and(|uri| navigation_allowed(app_id, &uri)),
            PolicyDecisionType::Response => decision.downcast_ref::<ResponsePolicyDecision>().is_some_and(|d| d.is_mime_type_supported()),
            _ => false,
        };
        if allowed {
            decision.use_();
        } else {
            decision.ignore();
        }
        true
    });
    view.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    view.connect_run_file_chooser(|_, request| {
        request.cancel();
        true
    });
}

impl Engine {
    pub fn open(window: &Window, launch: &Launch, dir: &Path, inbox: Inbox, proxy: EventLoopProxy<Command>, test_page: bool) -> Result<Self, String> {
        let context = sandboxed_context(dir)?;
        let view = create_view(&context, inbox)?;
        restrict(&view, launch.app_id);
        let closing = proxy.clone();
        view.connect_close(move |_| {
            let _ = closing.send_event(Command::Close);
        });
        view.connect_web_process_terminated(move |_, _| {
            emit(&Event::Error { reason: "web process terminated".into() });
            let _ = proxy.send_event(Command::Close);
        });

        let container = window.default_vbox().ok_or("no window container")?;
        container.pack_start(&view, true, true, 0);
        view.show_all();
        view.grab_focus();

        let url = launch_url(launch);
        #[cfg(debug_assertions)]
        if test_page {
            view.load_html(TEST_PAGE, Some(&url));
            return Ok(Self(view));
        }
        let _ = test_page;
        view.load_uri(&url);
        Ok(Self(view))
    }

    pub fn eval(&self, script: &str) -> Result<(), String> {
        self.0.run_javascript(script, None::<&Cancellable>, |_| {});
        Ok(())
    }
}
