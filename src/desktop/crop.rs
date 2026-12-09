use super::View;
use crate::media::framing::Update;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, Default)]
struct Drag {
    start: (f64, f64),
    end: (f64, f64),
}

pub(super) fn install(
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
                    let enqueued = view.update_framing(Update::Crop(command));
                    if let Some(message) = crop_status(enqueued) {
                        view.status.set_text(message);
                    }
                }
            }
        }
        drawing.queue_draw();
    });
    overlay.add_controller(gesture);
}

fn crop_status(enqueued: bool) -> Option<&'static str> {
    enqueued.then_some("Crop applied. Use Select crop to choose another area.")
}

fn crop_command(
    drag: Drag,
    width: i32,
    height: i32,
    [source_width, source_height]: [i32; 2],
) -> Option<[i32; 4]> {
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
    (w >= 16 && h >= 16).then_some([x1.min(x2), y1.min(y2), w, h])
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
            crop_command(drag, 960, 680, [1920, 1080]),
            Some([320, 180, 1280, 720])
        );
        let border = Drag {
            start: (0.0, 0.0),
            end: (960.0, 60.0),
        };
        assert_eq!(crop_command(border, 960, 680, [1920, 1080]), None);
        assert_eq!(
            crop_command(drag, 960, 680, [1280, 720]),
            Some([212, 120, 854, 480])
        );
    }

    #[test]
    fn crop_status_does_not_claim_success_when_dropped() {
        assert_eq!(crop_status(false), None);
        assert_eq!(
            crop_status(true),
            Some("Crop applied. Use Select crop to choose another area.")
        );
    }
}
