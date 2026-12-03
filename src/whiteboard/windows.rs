use super::{
    server::{Ripple, EVENT_PROXY},
    win_linux::{create_font_face, draw_text},
    Cursor, CustomEvent,
};
use hbb_common::{log, tokio::sync::mpsc::unbounded_channel, ResultType};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use tao::{
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::WindowBuilderExtWindows,
    window::WindowBuilder,
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Stroke, Transform};

mod layered;
use layered::LayeredSurface;

fn cursor_outline(style: u32) -> &'static [(f32, f32)] {
    match style {
        1 => &[
            (0., 0.), (2., 0.), (2., 2.), (4., 2.), (4., 4.), (6., 4.),
            (6., 6.), (8., 6.), (8., 8.), (10., 8.), (10., 10.), (13., 10.),
            (13., 12.), (8., 12.), (8., 15.), (10., 15.), (10., 18.),
            (7., 18.), (7., 16.), (5., 16.), (5., 13.), (3., 13.), (3., 16.), (0., 16.),
        ],
        2 => &[
            (0., 0.), (2., 0.), (3., 1.), (3., 8.), (5., 7.), (7., 8.),
            (9., 8.), (10., 10.), (12., 10.), (13., 12.), (13., 16.), (10., 21.),
            (2., 21.), (0., 17.), (-4., 13.), (-4., 11.), (-2., 10.), (0., 12.),
        ],
        3 => &[(0., 0.), (17., 9.), (8., 12.), (4., 21.)],
        4 => &[(0., 0.), (18., 8.), (12., 10.), (16., 15.), (13., 18.), (8., 13.), (6., 19.)],
        _ => &[(0., 0.), (0., 16.), (4., 13.), (7., 20.), (9., 19.), (6., 12.), (11., 12.)],
    }
}

pub(super) fn create_event_loop() -> ResultType<()> {
    let face = match create_font_face() {
        Ok(face) => Some(face),
        Err(err) => {
            log::error!("Failed to create font face: {}", err);
            None
        }
    };

    let event_loop = EventLoopBuilder::<(String, CustomEvent)>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("RustDesk whiteboard")
        .with_skip_taskbar(true)
        .with_focused(false)
        .with_visible(false)
        .with_decorations(false)
        .build::<(String, CustomEvent)>(&event_loop)?;
    let (x, y, width, height) = super::server::get_displays_rect()?;
    let mut surface = LayeredSurface::new(window, x, y, width, height)?;

    let proxy = event_loop.create_proxy();
    EVENT_PROXY.write().unwrap().replace(proxy);
    let _call_on_ret = crate::common::SimpleCallOnReturn {
        b: true,
        f: Box::new(move || {
            let _ = EVENT_PROXY.write().unwrap().take();
        }),
    };
    let (tx_exit, rx_exit) = unbounded_channel();
    std::thread::spawn(move || super::server::start_ipc(rx_exit));

    let mut ripples: Vec<Ripple> = Vec::new();
    let mut last_cursors: HashMap<String, Cursor> = HashMap::new();
    let mut dirty = false;
    let mut last_display_check = Instant::now();

    event_loop.run(move |event, _, control_flow| {
        let _keep_ipc_running = &tx_exit;
        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => {
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            },
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                dirty = true;
            }
            Event::MainEventsCleared if dirty => {
                dirty = false;
                Ripple::retain_active(&mut ripples);
                *control_flow = if ripples.is_empty() {
                    ControlFlow::Wait
                } else {
                    ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16))
                };
                if last_cursors.is_empty() && ripples.is_empty() {
                    surface.hide();
                    return;
                }
                if last_display_check.elapsed() >= Duration::from_millis(500) {
                    last_display_check = Instant::now();
                    if let Err(e) = super::server::get_displays_rect()
                        .and_then(|(x, y, w, h)| surface.set_geometry(x, y, w, h))
                    {
                        log::warn!("Failed to update whiteboard geometry: {}", e);
                    }
                }
                let Some(mut pixmap) = surface.pixmap() else {
                    log::error!("Failed to create pixmap from buffer");
                    return;
                };
                pixmap.fill(Color::TRANSPARENT);

                for ripple in &ripples {
                    let (radius, alpha) = ripple.get_radius_alpha();

                    let mut ripple_paint = Paint::default();
                    // Note: The real color is bgra here.
                    ripple_paint.set_color_rgba8(64, 64, 255, (alpha * 128.0) as u8);
                    ripple_paint.anti_alias = true;

                    let mut ripple_pb = PathBuilder::new();
                    ripple_pb.push_circle(ripple.x, ripple.y, radius);
                    if let Some(path) = ripple_pb.finish() {
                        pixmap.fill_path(
                            &path,
                            &ripple_paint,
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }

                for cursor in last_cursors.values() {
                    let (x, y) = (cursor.x, cursor.y);
                    let size = 1.5f32 * cursor.scale;

                    let mut pb = PathBuilder::new();
                    pb.move_to(x, y);
                    for &(dx, dy) in cursor_outline(cursor.style).iter().skip(1) {
                        pb.line_to(x + dx * size, y + dy * size);
                    }
                    pb.close();

                    if let Some(path) = pb.finish() {
                        let rgba = super::argb_to_rgba(cursor.argb);
                        let mut arrow_paint = Paint::default();
                        // Note: The real color is bgra here.
                        arrow_paint.set_color_rgba8(rgba.2, rgba.1, rgba.0, rgba.3);
                        arrow_paint.anti_alias = true;
                        pixmap.fill_path(
                            &path,
                            &arrow_paint,
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );

                        let mut black_paint = Paint::default();
                        black_paint.set_color_rgba8(0, 0, 0, 255);
                        black_paint.anti_alias = true;
                        let mut stroke = Stroke::default();
                        stroke.width = cursor.scale;
                        pixmap.stroke_path(
                            &path,
                            &black_paint,
                            &stroke,
                            Transform::identity(),
                            None,
                        );

                        face.as_ref().map(|face| {
                            draw_text(
                                &mut pixmap,
                                face,
                                &cursor.text,
                                x + 24.0 * size,
                                y + 24.0 * size,
                                &arrow_paint,
                                14.0f32,
                            );
                        });
                    }
                }

                if let Err(e) = surface.present() {
                    log::warn!("Failed to present whiteboard overlay: {}", e);
                }
            }
            Event::UserEvent((k, evt)) => match evt {
                CustomEvent::Cursor(cursor) => {
                    if cursor.btns != 0 {
                        ripples.push(Ripple {
                            x: cursor.x,
                            y: cursor.y,
                            start_time: Instant::now(),
                        });
                    }
                    last_cursors.insert(k, cursor);
                    dirty = true;
                }
                CustomEvent::Clear => {
                    dirty |= last_cursors.remove(&k).is_some();
                }
                CustomEvent::Exit => {
                    *control_flow = ControlFlow::Exit;
                }
            },
            _ => (),
        }
    });
}
