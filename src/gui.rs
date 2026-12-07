use crate::studio::{self, Event, Options, Session, PREVIEW_HEIGHT, PREVIEW_WIDTH};
use crate::tray::Tray;
use crate::{wifi, wifi_window};
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[derive(Clone, Copy, Default)]
struct Drag {
    start: (f64, f64),
    end: (f64, f64),
}

struct View {
    window: gtk::ApplicationWindow,
    picture: gtk::Picture,
    preview: gtk::CheckButton,
    preview_area: gtk::Overlay,
    crop: gtk::Button,
    placeholder: gtk::Label,
    status: gtk::Label,
    start: gtk::Button,
    wifi: gtk::Button,
    setup: gtk::Button,
    stop: gtk::Button,
    camera: gtk::DropDown,
    controls: gtk::Box,
    session: RefCell<Option<Session>>,
    pending_zoom: Cell<Option<f64>>,
    wireless_session: Cell<bool>,
    source_size: Cell<[i32; 2]>,
    tray: RefCell<Option<Tray>>,
    tray_available: Cell<bool>,
    closing: Cell<bool>,
    closed: Cell<bool>,
    synthetic: bool,
}

pub fn run(synthetic: bool) -> Result<(), String> {
    let application = gtk::Application::builder()
        .application_id("local.mintcam.Studio")
        .build();
    application.connect_activate(move |application| build(application, synthetic));
    let status = application.run_with_args::<&str>(&[]);
    if status != glib::ExitCode::SUCCESS {
        return Err("The MintCam desktop application could not start.".into());
    }
    Ok(())
}

fn build(application: &gtk::Application, synthetic: bool) {
    if let Some(window) = application.windows().first() {
        window.present();
        return;
    }
    let window = gtk::ApplicationWindow::builder()
        .application(application)
        .title("MintCam")
        .default_width(1024)
        .default_height(700)
        .build();
    let toolbar = gtk::HeaderBar::new();
    let start = gtk::Button::with_label(if synthetic {
        "Start test preview"
    } else {
        "Start USB"
    });
    start.add_css_class("suggested-action");
    let stop = gtk::Button::with_label("Stop");
    stop.set_sensitive(false);
    toolbar.pack_start(&start);
    let wifi = gtk::Button::with_label("Wi-Fi…");
    wifi.set_visible(!synthetic);
    toolbar.pack_start(&wifi);
    toolbar.pack_start(&stop);
    let quit = gtk::Button::with_label("Quit");
    toolbar.pack_end(&quit);
    let hide = gtk::Button::with_label("Hide to tray");
    hide.set_visible(false);
    toolbar.pack_end(&hide);
    let setup = gtk::Button::with_label("Set up webcam");
    setup
        .set_visible(!synthetic && std::path::Path::new("/usr/lib/mintcam/setup-webcam").is_file());
    toolbar.pack_end(&setup);
    window.set_titlebar(Some(&toolbar));

    let root = gtk::Box::new(gtk::Orientation::Vertical, 14);
    root.set_margin_start(18);
    root.set_margin_end(18);
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    let capture = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let camera = gtk::DropDown::from_strings(&["Rear camera", "Front camera"]);
    camera.set_selected(load_camera());
    capture.append(&camera);
    camera.set_sensitive(!synthetic);
    let preview = gtk::CheckButton::with_label("Show preview");
    preview.set_active(true);
    capture.append(&preview);
    root.append(&capture);

    let overlay = gtk::Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_vexpand(true);
    overlay.set_size_request(320, 240);
    overlay.add_css_class("mintcam-preview");
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        ".mintcam-preview { background: #10141c; color: #e2e8f0; border-radius: 10px; }",
    );
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    overlay.set_child(Some(&picture));
    let placeholder = gtk::Label::new(Some(if synthetic {
        "Start the test preview"
    } else {
        "Connect a phone by USB or select Wi-Fi"
    }));
    overlay.add_overlay(&placeholder);
    let selection = gtk::DrawingArea::new();
    selection.set_hexpand(true);
    selection.set_vexpand(true);
    selection.set_can_target(false);
    overlay.add_overlay(&selection);
    root.append(&overlay);

    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let crop = gtk::Button::with_label("Select crop");
    let reset = gtk::Button::with_label("Reset");
    let rotate = gtk::DropDown::from_strings(&["0°", "90°", "180°", "270°"]);
    let flip = gtk::DropDown::from_strings(&["No flip", "Horizontal", "Vertical", "Both"]);
    let fit = gtk::DropDown::from_strings(&["Fit", "Fill"]);
    let zoom = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 4.0, 0.1);
    zoom.set_value(1.0);
    zoom.set_draw_value(false);
    zoom.set_size_request(96, -1);
    zoom.set_tooltip_text(Some("Centered digital zoom"));
    for button in [&crop, &reset] {
        controls.append(button);
    }
    controls.append(&rotate);
    controls.append(&flip);
    controls.append(&fit);
    controls.append(&gtk::Label::new(Some("Zoom")));
    controls.append(&zoom);
    controls.set_sensitive(false);
    root.append(&controls);
    let status = gtk::Label::new(Some("Idle"));
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_selectable(true);
    root.append(&status);
    window.set_child(Some(&root));

    let view = Rc::new(View {
        window,
        picture,
        preview,
        preview_area: overlay.clone(),
        crop: crop.clone(),
        placeholder,
        status,
        start,
        wifi,
        setup,
        stop,
        camera,
        controls,
        session: RefCell::new(None),
        pending_zoom: Cell::new(None),
        wireless_session: Cell::new(false),
        source_size: Cell::new([1920, 1080]),
        tray: RefCell::new(None),
        tray_available: Cell::new(false),
        closing: Cell::new(false),
        closed: Cell::new(false),
        synthetic,
    });

    let weak = Rc::downgrade(&view);
    view.stop.connect_clicked(move |_| {
        if let Some(view) = weak.upgrade() {
            view.stop();
        }
    });
    let weak = Rc::downgrade(&view);
    view.setup.connect_clicked(move |button| {
        let Some(view) = weak.upgrade() else { return };
        button.set_sensitive(false);
        view.start.set_sensitive(false);
        view.wifi.set_sensitive(false);
        view.status.set_text("Setting up the virtual webcam…");
        let weak = Rc::downgrade(&view);
        glib::MainContext::default().spawn_local(async move {
            let setup = gtk::gio::spawn_blocking(|| {
                crate::process::run(
                    "/usr/bin/pkexec",
                    &["/usr/lib/mintcam/setup-webcam", "--persist"],
                    120,
                )
            })
            .await;
            if let Some(view) = weak.upgrade() {
                view.setup.set_sensitive(true);
                view.start.set_sensitive(true);
                view.wifi.set_sensitive(true);
                let message = match setup {
                    Ok(Ok(output)) if output.code == 0 => {
                        "Webcam ready. Choose USB or Wi-Fi.".into()
                    }
                    Ok(Ok(output)) if !output.stderr.trim().is_empty() => {
                        output.stderr.trim().chars().take(280).collect::<String>()
                    }
                    _ => "Webcam setup did not finish.".into(),
                };
                view.status.set_text(&message);
            }
        });
    });
    let weak = Rc::downgrade(&view);
    quit.connect_clicked(move |_| {
        if let Some(view) = weak.upgrade() {
            view.closing.set(true);
            view.window.close();
        }
    });
    let weak = Rc::downgrade(&view);
    hide.connect_clicked(move |_| {
        if let Some(view) = weak.upgrade() {
            view.window.set_visible(false);
        }
    });
    let weak = Rc::downgrade(&view);
    view.preview.connect_toggled(move |_| {
        if let Some(view) = weak.upgrade() {
            view.update_preview();
        }
    });
    let weak = Rc::downgrade(&view);
    view.window.connect_visible_notify(move |_| {
        if let Some(view) = weak.upgrade() {
            view.update_preview();
        }
    });
    let weak = Rc::downgrade(&view);
    view.window.connect_close_request(move |_| {
        let Some(view) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if view.tray_available.get() && !view.closing.get() {
            view.window.set_visible(false);
            glib::Propagation::Stop
        } else if view.session.borrow().is_some() {
            view.closing.set(true);
            view.stop();
            glib::Propagation::Stop
        } else {
            view.closed.set(true);
            view.tray.borrow_mut().take();
            glib::Propagation::Proceed
        }
    });
    let weak = Rc::downgrade(&view);
    view.camera.connect_selected_notify(move |_| {
        if let Some(view) = weak.upgrade() {
            view.save_profile();
        }
    });
    let weak = Rc::downgrade(&view);
    rotate.connect_selected_notify(move |widget| {
        if let Some(view) = weak.upgrade() {
            view.send(format!("rotate {}", widget.selected() * 90));
        }
    });
    let weak = Rc::downgrade(&view);
    flip.connect_selected_notify(move |widget| {
        if let (Some(view), Some(mode)) = (
            weak.upgrade(),
            ["off", "horizontal", "vertical", "both"].get(widget.selected() as usize),
        ) {
            view.send(format!("flip {mode}"));
        }
    });
    let weak = Rc::downgrade(&view);
    fit.connect_selected_notify(move |widget| {
        if let Some(view) = weak.upgrade() {
            view.send(
                if widget.selected() == 0 {
                    "fit"
                } else {
                    "fill"
                }
                .into(),
            );
        }
    });
    let weak = Rc::downgrade(&view);
    zoom.connect_value_changed(move |scale| {
        if let Some(view) = weak.upgrade() {
            view.pending_zoom.set(Some(scale.value()));
        }
    });
    let reset_controls = {
        let weak = Rc::downgrade(&view);
        move || {
            rotate.set_selected(0);
            flip.set_selected(0);
            fit.set_selected(0);
            zoom.set_value(1.0);
            if let Some(view) = weak.upgrade() {
                view.pending_zoom.set(None);
                view.send("reset".into());
            }
        }
    };
    let start_defaults = reset_controls.clone();
    let weak = Rc::downgrade(&view);
    view.start.connect_clicked(move |_| {
        if let Some(view) = weak.upgrade() {
            start_defaults();
            view.start(None);
        }
    });
    let wifi_defaults = reset_controls.clone();
    let weak = Rc::downgrade(&view);
    view.wifi.connect_clicked(move |_| {
        if let Some(view) = weak.upgrade() {
            let weak = Rc::downgrade(&view);
            let reset_controls = wifi_defaults.clone();
            wifi_window::show(&view.window, move |target| {
                if let Some(view) = weak.upgrade() {
                    reset_controls();
                    view.start(Some(target));
                }
            });
        }
    });
    let reset_action = reset_controls.clone();
    reset.connect_clicked(move |_| reset_action());
    install_crop(&view, &overlay, &selection, &crop, reset_controls);

    if let Some(connection) = application.dbus_connection() {
        let open = Rc::downgrade(&view);
        let status = Rc::downgrade(&view);
        let tray = Tray::register(
            &connection,
            move || {
                if let Some(view) = open.upgrade() {
                    view.window.present();
                }
            },
            move |available| {
                if let Some(view) = status.upgrade() {
                    view.tray_available.set(available);
                    hide.set_visible(available);
                    if !available && !view.window.is_visible() && !view.closed.get() {
                        view.window.present();
                    }
                }
            },
        );
        *view.tray.borrow_mut() = tray.ok();
    }
    view.window.present();
    glib::timeout_add_local(Duration::from_millis(33), move || view.tick());
}

fn install_crop(
    view: &Rc<View>,
    overlay: &gtk::Overlay,
    selection: &gtk::DrawingArea,
    button: &gtk::Button,
    reset: impl Fn() + 'static,
) {
    let choosing = Rc::new(Cell::new(false));
    let drag = Rc::new(Cell::new(None::<Drag>));
    let hidden_choice = Rc::clone(&choosing);
    let hidden_drag = Rc::clone(&drag);
    overlay.connect_visible_notify(move |overlay| {
        if !overlay.is_visible() {
            hidden_choice.set(false);
            hidden_drag.set(None);
        }
    });
    let active = Rc::clone(&choosing);
    let weak = Rc::downgrade(view);
    button.connect_clicked(move |_| {
        reset();
        active.set(true);
        if let Some(view) = weak.upgrade() {
            view.status
                .set_text("Drag a rectangle on the full preview to crop.");
        }
    });

    let drawn = Rc::clone(&drag);
    selection.set_draw_func(move |_, context, _, _| {
        if let Some(rect) = drawn.get() {
            let (x, y) = (rect.start.0.min(rect.end.0), rect.start.1.min(rect.end.1));
            let w = (rect.start.0 - rect.end.0).abs();
            let h = (rect.start.1 - rect.end.1).abs();
            context.rectangle(x, y, w, h);
            context.set_source_rgba(0.2, 0.75, 1.0, 0.25);
            let _ = context.fill_preserve();
            context.set_source_rgb(0.3, 0.8, 1.0);
            context.set_line_width(2.0);
            let _ = context.stroke();
        }
    });
    let gesture = gtk::GestureDrag::new();
    let start_drag = Rc::clone(&drag);
    let start_active = Rc::clone(&choosing);
    gesture.connect_drag_begin(move |gesture, x, y| {
        if start_active.get() {
            start_drag.set(Some(Drag {
                start: (x, y),
                end: (x, y),
            }));
        } else {
            gesture.set_state(gtk::EventSequenceState::Denied);
        }
    });
    let move_drag = Rc::clone(&drag);
    let drawing = selection.clone();
    gesture.connect_drag_update(move |_, dx, dy| {
        if let Some(mut rect) = move_drag.get() {
            rect.end = (rect.start.0 + dx, rect.start.1 + dy);
            move_drag.set(Some(rect));
            drawing.queue_draw();
        }
    });
    let weak = Rc::downgrade(view);
    let drawing = selection.clone();
    gesture.connect_drag_end(move |gesture, dx, dy| {
        if let Some(mut rect) = drag.take() {
            rect.end = (rect.start.0 + dx, rect.start.1 + dy);
            if let Some(view) = weak.upgrade() {
                let widget = gesture.widget();
                if let Some(command) = crop_command(
                    rect,
                    widget.width(),
                    widget.height(),
                    view.source_size.get(),
                ) {
                    choosing.set(false);
                    view.send(command);
                    view.status
                        .set_text("Crop applied. Use Select crop to choose another area.");
                }
            }
        }
        drawing.queue_draw();
    });
    overlay.add_controller(gesture);
}

fn crop_command(
    drag: Drag,
    width: i32,
    height: i32,
    [source_width, source_height]: [i32; 2],
) -> Option<String> {
    let (source_width, source_height) = (f64::from(source_width), f64::from(source_height));
    let scale = (f64::from(width) / source_width).min(f64::from(height) / source_height);
    if scale <= 0.0 {
        return None;
    }
    let x_offset = (f64::from(width) - source_width * scale) / 2.0;
    let y_offset = (f64::from(height) - source_height * scale) / 2.0;
    let point = |(x, y): (f64, f64)| {
        (
            ((x - x_offset) / scale).clamp(0.0, source_width) as i32 & !1,
            ((y - y_offset) / scale).clamp(0.0, source_height) as i32 & !1,
        )
    };
    let (x1, y1) = point(drag.start);
    let (x2, y2) = point(drag.end);
    let w = (x2 - x1).abs();
    let h = (y2 - y1).abs();
    (w >= 16 && h >= 16).then(|| format!("crop {} {} {w} {h}", x1.min(x2), y1.min(y2)))
}

impl View {
    fn update_preview(&self) {
        let enabled = self.preview.is_active() && self.window.is_visible();
        self.preview_area.set_visible(self.preview.is_active());
        self.crop.set_sensitive(enabled);
        if let Some(session) = self.session.borrow().as_ref() {
            session.preview.store(enabled, Ordering::Relaxed);
            if !enabled {
                session.frame.lock().expect("preview slot").take();
            }
        }
        if !enabled {
            self.picture.set_paintable(gdk::Paintable::NONE);
            self.placeholder.set_visible(true);
        }
    }

    fn start(&self, wifi: Option<wifi::Target>) {
        if self.session.borrow().is_some() || self.closing.get() {
            return;
        }
        let Ok(project) = std::env::current_dir() else {
            self.status
                .set_text("Cannot read the current project directory.");
            return;
        };
        self.wireless_session.set(wifi.is_some());
        let options = Options {
            project,
            synthetic: self.synthetic,
            camera: if self.camera.selected() == 1 {
                "front"
            } else {
                "back"
            }
            .into(),
            preview: self.preview.is_active() && self.window.is_visible(),
            wifi,
        };
        self.start.set_sensitive(false);
        self.wifi.set_sensitive(false);
        self.setup.set_sensitive(false);
        self.stop.set_sensitive(true);
        self.camera.set_sensitive(false);
        self.status.set_text(if self.wireless_session.get() {
            "Starting camera over Wi-Fi…"
        } else {
            "Starting camera…"
        });
        *self.session.borrow_mut() = Some(studio::start(options));
    }

    fn send(&self, command: String) -> bool {
        if let Some(session) = self.session.borrow().as_ref() {
            if session.commands.try_send(command).is_ok() {
                return true;
            }
            self.status
                .set_text("The camera is busy. Try again in a moment.");
        }
        false
    }

    fn stop(&self) {
        if self.send("quit".into()) {
            self.controls.set_sensitive(false);
            self.stop.set_sensitive(false);
            self.status.set_text("Stopping camera…");
        }
    }

    fn tick(&self) -> glib::ControlFlow {
        if self.closed.get() {
            return glib::ControlFlow::Break;
        }
        if let Some(zoom) = self.pending_zoom.take() {
            if self.controls.is_sensitive() {
                let [source_width, source_height] = self.source_size.get();
                let width = (f64::from(source_width) / zoom) as i32 & !1;
                let height = (f64::from(source_height) / zoom) as i32 & !1;
                let x = ((source_width - width) / 2) & !1;
                let y = ((source_height - height) / 2) & !1;
                if self.send(format!("crop {x} {y} {width} {height}")) {
                    if zoom > 1.0 {
                        self.status
                            .set_text(&format!("Digital zoom {zoom:.1}× · upscaled to 1080p"));
                    } else {
                        self.status.set_text("Digital zoom 1×");
                    }
                }
            }
        }
        let mut ended = None;
        {
            let session = self.session.borrow();
            if let Some(session) = session.as_ref() {
                let frame = session.frame.lock().expect("preview slot").take();
                if let Some(frame) = frame.filter(|_| session.preview.load(Ordering::Relaxed)) {
                    let bytes = glib::Bytes::from_owned(frame);
                    let texture = gdk::MemoryTexture::new(
                        PREVIEW_WIDTH,
                        PREVIEW_HEIGHT,
                        gdk::MemoryFormat::R8g8b8a8,
                        &bytes,
                        PREVIEW_WIDTH as usize * 4,
                    );
                    self.picture.set_paintable(Some(&texture));
                    self.placeholder.set_visible(false);
                }
                for event in session.events.try_iter() {
                    match event {
                        Event::Ready(size) => {
                            self.source_size.set(size);
                            let transport = if self.wireless_session.get() {
                                "Wi-Fi"
                            } else {
                                "USB"
                            };
                            let source = if size == [1280, 720] {
                                " · 720p source"
                            } else {
                                ""
                            };
                            let text = if self.synthetic {
                                "Test preview active".into()
                            } else {
                                format!("Live · {transport} · MintCam Webcam · 1080p30{source}")
                            };
                            self.status.set_text(&text);
                            self.controls.set_sensitive(!self.synthetic);
                        }
                        Event::Status(message) => self.status.set_text(&message),
                        Event::Ended(result) => ended = Some(result),
                    }
                }
            }
        }
        if let Some(result) = ended {
            *self.session.borrow_mut() = None;
            self.picture.set_paintable(gdk::Paintable::NONE);
            self.placeholder.set_visible(true);
            self.start.set_sensitive(true);
            self.wifi.set_sensitive(true);
            self.setup.set_sensitive(true);
            self.stop.set_sensitive(false);
            self.camera.set_sensitive(!self.synthetic);
            self.controls.set_sensitive(false);
            self.status
                .set_text(&result.err().unwrap_or_else(|| "Camera stopped".into()));
            if self.closing.get() {
                self.window.close();
            }
        }
        glib::ControlFlow::Continue
    }

    fn save_profile(&self) {
        if let Err(error) = save_camera(self.camera.selected()) {
            self.status.set_text(&error);
        }
    }
}

fn settings_path() -> PathBuf {
    glib::user_config_dir().join("mintcam").join("studio.ini")
}

fn load_camera() -> u32 {
    let key = glib::KeyFile::new();
    let _ = key.load_from_file(settings_path(), glib::KeyFileFlags::NONE);
    key.integer("studio", "camera")
        .ok()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value <= 1)
        .unwrap_or(0)
}

fn save_camera(camera: u32) -> Result<(), String> {
    let path = settings_path();
    let parent = path
        .parent()
        .ok_or("Could not find the webcam settings directory.")?;
    std::fs::create_dir_all(parent).map_err(|error| format!("Could not save settings: {error}"))?;
    let key = glib::KeyFile::new();
    key.set_integer("studio", "camera", camera as i32);
    key.save_to_file(path)
        .map_err(|error| format!("Could not save settings: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_maps_letterboxed_preview_to_even_source_pixels() {
        let drag = Drag {
            start: (800.0, 520.0),
            end: (160.0, 160.0),
        };
        assert_eq!(
            crop_command(drag, 960, 680, [1920, 1080]).as_deref(),
            Some("crop 320 180 1280 720")
        );
        let border = Drag {
            start: (0.0, 0.0),
            end: (960.0, 60.0),
        };
        assert_eq!(crop_command(border, 960, 680, [1920, 1080]), None);
        assert_eq!(
            crop_command(drag, 960, 680, [1280, 720]).as_deref(),
            Some("crop 212 120 854 480")
        );
    }
}
