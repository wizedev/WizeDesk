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
use tiny_skia::{
    Color, FillRule, GradientStop, LineJoin, LinearGradient, Paint, Path, PathBuilder, Point,
    SpreadMode, Stroke, Transform,
};

mod layered;
use layered::LayeredSurface;

#[derive(serde_derive::Deserialize)]
struct CursorShape {
    id: u32,
    outline: Vec<Vec<f32>>,
    details: Vec<Vec<Vec<f32>>>,
}

fn cursor_shapes() -> &'static [CursorShape] {
    static SHAPES: std::sync::OnceLock<Vec<CursorShape>> = std::sync::OnceLock::new();
    SHAPES.get_or_init(|| match serde_json::from_str(super::POINTER_SHAPES) {
        Ok(shapes) => shapes,
        Err(err) => {
            log::error!("Invalid WizeDesk pointer geometry: {err}");
            Vec::new()
        }
    })
}

fn cursor_path(commands: &[Vec<f32>], closed: bool, x: f32, y: f32, size: f32) -> Option<Path> {
    let mut path = PathBuilder::new();
    let px = |dx| x + size * dx;
    let py = |dy| y + size * dy;
    for (index, command) in commands.iter().enumerate() {
        match command.as_slice() {
            &[dx, dy] if index == 0 => path.move_to(px(dx), py(dy)),
            &[dx, dy] => path.line_to(px(dx), py(dy)),
            &[x1, y1, x2, y2, dx, dy] => {
                path.cubic_to(px(x1), py(y1), px(x2), py(y2), px(dx), py(dy))
            }
            _ => return None,
        }
    }
    if closed {
        path.close();
    }
    path.finish()
}

fn surface_color(argb: u32) -> Color {
    // The Windows layered surface stores BGRA.
    let (red, green, blue, alpha) = super::argb_to_rgba(argb);
    Color::from_rgba8(blue, green, red, alpha)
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

                    let shapes = cursor_shapes();
                    let Some(shape) = shapes
                        .iter()
                        .find(|shape| shape.id == cursor.style)
                        .or_else(|| shapes.first())
                    else {
                        continue;
                    };
                    if let Some(path) = cursor_path(&shape.outline, true, x, y, size) {
                        let mut arrow_paint = Paint::default();
                        arrow_paint.set_color(surface_color(cursor.argb));
                        arrow_paint.anti_alias = true;
                        let mut fill = arrow_paint.clone();
                        if cursor.gradient_end != 0 {
                            let bounds = path.bounds();
                            if let Some(shader) = LinearGradient::new(
                                Point::from_xy(bounds.left(), bounds.top()),
                                Point::from_xy(bounds.right(), bounds.bottom()),
                                vec![
                                    GradientStop::new(0.0, surface_color(cursor.argb)),
                                    GradientStop::new(1.0, surface_color(cursor.gradient_end)),
                                ],
                                SpreadMode::Pad,
                                Transform::identity(),
                            ) {
                                fill.shader = shader;
                            }
                        }
                        pixmap.fill_path(
                            &path,
                            &fill,
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );

                        let mut black_paint = Paint::default();
                        black_paint.set_color_rgba8(0, 0, 0, 255);
                        black_paint.anti_alias = true;
                        let mut stroke = Stroke::default();
                        stroke.width = cursor.scale;
                        if shape.id != 4 {
                            stroke.line_join = LineJoin::Round;
                        }
                        pixmap.stroke_path(
                            &path,
                            &black_paint,
                            &stroke,
                            Transform::identity(),
                            None,
                        );
                        for detail in &shape.details {
                            if let Some(detail) = cursor_path(detail, false, x, y, size) {
                                pixmap.stroke_path(
                                    &detail,
                                    &black_paint,
                                    &stroke,
                                    Transform::identity(),
                                    None,
                                );
                            }
                        }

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
