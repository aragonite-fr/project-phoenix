use super::*;

pub(super) struct Wiring {
    pub subs: Vec<Subscription>,
    pub message_list: ListState,
    pub logging_in: bool,
}

pub(super) fn wire(
    backend: &Arc<dyn Backend>,
    composer: &Entity<gpui_component::input::TextareaState>,
    [login_email, login_password, login_token, login_mfa, login_phone]: [&Entity<InputState>; 5],
    window: &mut Window,
    cx: &mut Context<PhoenixApp>,
) -> Wiring {
    let mut subs = Vec::new();
    subs.push(cx.observe_self(PhoenixApp::activity_sync));
    subs.push(cx.observe_window_activation(window, |this, window, cx| {
        let active = window.is_window_active();
        this.profile_fx_clock.set_active(active);
        if !active {
            ui::states::blur_all();
        }
        this.set_window_focused(active, cx);
        cx.notify();
    }));
    subs.extend(ui::pickers::install(composer, window, cx));
    subs.push(cx.subscribe_in(composer, window, |this, _, ev: &InputEvent, window, cx| {
        match ev {
            InputEvent::PressEnter { shift: false, .. } if ui::chat::announce::enter_inserts_newline(this, cx) => {
                this.composer.update(cx, |s, cx| s.insert("\n", window, cx));
            }
            InputEvent::PressEnter { shift: false, .. } => this.submit_composer(window, cx),
            InputEvent::Change => this.on_composer_change(cx),
            _ => {}
        }
    }));
    subs.push(cx.observe(composer, |this, area, cx| {
        if ui::chat::rich_input::enabled(this) {
            ui::chat::rich_input::snap_quote_caret(&area, cx);
        }
    }));
    subs.push(cx.subscribe_in(login_mfa, window, |this, _, ev: &InputEvent, window, cx| {
        if let InputEvent::Change = ev {
            crate::auth::on_code_change(this, window, cx);
        }
    }));
    subs.push(cx.subscribe_in(login_phone, window, |this, _, ev: &InputEvent, window, cx| {
        if let InputEvent::Change = ev {
            crate::auth::gate::on_phone_change(this, window, cx);
        }
    }));
    for input in [login_email, login_password, login_token, login_mfa] {
        subs.push(cx.subscribe_in(input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_login(window, cx);
            }
        }));
    }

    let (tx, mut rx) = futures::channel::mpsc::unbounded::<(Option<std::time::Instant>, AppEvent)>();
    let sink: EventSink = Arc::new(move |ev| {
        let _ = tx.unbounded_send((crate::perf::stamp(), ev));
    });
    backend.set_event_sink(crate::demo_account::gated(sink));
    phoenix_captcha::install(cx);
    cx.spawn(async move |this, cx| {
        while let Some(ev) = rx.next().await {
            let mut batch = vec![ev];
            while let Ok(ev) = rx.try_recv() {
                batch.push(ev);
            }
            if this
                .update(cx, |this, cx| {
                    batch.into_iter().for_each(|(at, ev)| {
                        this.handle_event(ev, cx);
                        crate::perf::event_handled(at);
                    })
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();

    if !crate::paths::is_sandboxed() {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |this, cx| {
                let include_beta = this.prefs.local.beta_channel;
                crate::updater::spawn_check(include_beta, cx);
            });
        })
        .detach();
        crate::local_update::spawn(cx);
    }

    let message_list = ListState::new(0, ListAlignment::Bottom, px(800.));
    let message_list = if ui::chat::rows::measure_everything() { message_list.measure_all() } else { message_list };
    let weak = cx.entity().downgrade();
    message_list.set_scroll_handler(move |ev: &gpui::ListScrollEvent, _w, cx: &mut App| {
        let ev = gpui::ListScrollEvent {
            visible_range: ev.visible_range.clone(),
            count: ev.count,
            is_scrolled: ev.is_scrolled,
            is_following_tail: ev.is_following_tail,
        };
        let weak = weak.clone();
        cx.defer(move |cx| {
            if ev.visible_range.start == 0 {
                let _ = weak.update(cx, |this, cx| this.load_older(cx));
            }
            let _ = weak.update(cx, |this, cx| this.detached_on_scroll(&ev, cx));
            let _ = weak.update(cx, |this, cx| this.chat_on_scroll(&ev, cx));
        });
    });

    let restore = backend.restore_session();
    let logging_in = restore.is_some();
    if let Some(fut) = restore.is_some().then(|| backend.restore_cached()).flatten() {
        cx.spawn(async move |this, cx| {
            if let Ok(ready) = fut.await {
                let _ = this.update(cx, |this, cx| {
                    if this.login.busy && this.screen == Screen::Login {
                        let t0 = std::time::Instant::now();
                        this.apply_ready(ready, cx);
                        crate::perf::span("snapshot_applied", t0);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
    if let Some(fut) = restore {
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |this, cx| {
                let t0 = std::time::Instant::now();
                this.login.busy = false;
                match res {
                    Ok(ready) if this.screen == Screen::Main => {
                        crate::commands::on_resync(this, crate::commands::Resync(ready), cx)
                    }
                    Ok(ready) => this.apply_ready(ready, cx),
                    Err(e) if e.is_superseded() => {}
                    Err(e) => {
                        if this.screen == Screen::Main {
                            this.clear_session();
                            this.screen = Screen::Login;
                        }
                        if !e.0.is_empty() {
                            this.login.error = Some(e.user_message().to_owned().into());
                        }
                    }
                }
                crate::perf::span("ready_applied", t0);
                cx.notify();
            });
        })
        .detach();
    }


    Wiring { subs, message_list, logging_in }
}
