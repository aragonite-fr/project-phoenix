use std::path::Path;

use phoenix_activity::protocol::{Command, Launch};
use phoenix_activity::url::{launch_url, navigation_allowed};
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::{NewWindowResponse, PermissionResponse, WebContext, WebView, WebViewBuilder};

use crate::Inbox;

pub struct Engine(WebView, #[allow(dead_code)] WebContext);

impl Engine {
    pub fn open(window: &Window, launch: &Launch, dir: &Path, mut inbox: Inbox, _: EventLoopProxy<Command>, _: bool) -> Result<Self, String> {
        let app_id = launch.app_id;
        let mut context = WebContext::new(Some(dir.to_path_buf()));
        let inbox_script = phoenix_activity::shim(&inbox.secret);
        let inbox = std::cell::RefCell::new(move |uri: &str, body: &str| inbox.receive(uri, body));
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_initialization_script(inbox_script)
            .with_devtools(false)
            .with_clipboard(false)
            .with_hotkeys_zoom(false)
            .with_navigation_handler(move |target| navigation_allowed(app_id, &target))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_ipc_handler(move |request| (inbox.borrow_mut())(&request.uri().to_string(), request.body()))
            .with_url(launch_url(launch))
            .build(window)
            .map_err(|e| e.to_string())?;
        Ok(Self(view, context))
    }

    pub fn eval(&self, script: &str) -> Result<(), String> {
        self.0.evaluate_script(script).map_err(|e| e.to_string())
    }
}
