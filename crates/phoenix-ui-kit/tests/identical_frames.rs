use std::{borrow::Cow, cell::Cell, rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AtlasKey, AtlasTile, Context, DevicePixels, HeadlessAppContext, IntoElement, NoopTextSystem, PlatformAtlas,
    PlatformHeadlessRenderer, Render, Scene, Size, Styled, Window, WindowHandle, div, px, rgb, size,
};

struct Panel(u32);

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(self.0))
    }
}

struct NoAtlas;

impl PlatformAtlas for NoAtlas {
    fn get_or_insert_with<'a>(
        &self,
        _: AtlasKey,
        _: &mut dyn FnMut() -> anyhow::Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> anyhow::Result<Option<AtlasTile>> {
        Ok(None)
    }

    fn remove(&self, _: &AtlasKey) {}
}

#[derive(Clone, Default)]
struct Screen {
    attempts: Rc<Cell<u32>>,
    fail_next: Rc<Cell<bool>>,
}

impl PlatformHeadlessRenderer for Screen {
    fn render_scene_to_image(&mut self, _: &Scene, _: Size<DevicePixels>) -> anyhow::Result<image::RgbaImage> {
        anyhow::bail!("no image")
    }

    fn render_scene(&mut self, _: &Scene, _: Size<DevicePixels>) -> anyhow::Result<()> {
        self.attempts.set(self.attempts.get() + 1);
        anyhow::ensure!(!self.fail_next.replace(false), "surface lost");
        Ok(())
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        Arc::new(NoAtlas)
    }
}

fn open() -> (HeadlessAppContext, WindowHandle<Panel>, Screen) {
    let screen = Screen::default();
    let renderer = screen.clone();
    let mut cx = HeadlessAppContext::with_platform(Arc::new(NoopTextSystem::new()), Arc::new(()), move || {
        Ok(Some(Box::new(renderer.clone()) as Box<dyn PlatformHeadlessRenderer>))
    });
    let win = cx.open_window(size(px(100.), px(100.)), |_, cx| gpui::AppContext::new(cx, |_| Panel(0x101010))).unwrap();
    (cx, win, screen)
}

fn redraw(cx: &mut HeadlessAppContext, win: WindowHandle<Panel>, screen: &Screen, color: u32) -> u32 {
    cx.update_window(win.into(), |root, _, cx| {
        root.downcast::<Panel>().unwrap().update(cx, |p, cx| {
            p.0 = color;
            cx.notify();
        })
    })
    .unwrap();
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(100));
    cx.simulate_frame_request(win.into());
    screen.attempts.get()
}

#[test]
fn a_redraw_that_changes_nothing_is_not_presented() {
    let (mut cx, win, screen) = open();
    let first = redraw(&mut cx, win, &screen, 0x101010);
    assert_eq!(redraw(&mut cx, win, &screen, 0x101010), first);
    assert_eq!(redraw(&mut cx, win, &screen, 0x101010), first);
    assert_eq!(redraw(&mut cx, win, &screen, 0x202020), first + 1);
}

#[test]
fn a_failed_presentation_is_retried_although_the_scene_is_identical() {
    let (mut cx, win, screen) = open();
    let first = redraw(&mut cx, win, &screen, 0x101010);
    screen.fail_next.set(true);
    assert_eq!(redraw(&mut cx, win, &screen, 0x202020), first + 1);
    assert_eq!(redraw(&mut cx, win, &screen, 0x202020), first + 2);
    assert_eq!(redraw(&mut cx, win, &screen, 0x202020), first + 2);
}
