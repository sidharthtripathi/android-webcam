use crate::adb::wifi::{self, Discovery, Target};
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::net::SocketAddr;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

enum Request {
    Refresh,
    Pair(SocketAddr, String),
}

enum Update {
    Phones(Discovery),
    Paired(SocketAddr, Discovery),
    Error(String),
}

fn discover_in_background(requests: mpsc::Receiver<Request>, updates: mpsc::Sender<Update>) {
    if updates.send(Update::Phones(wifi::discover())).is_err() {
        return;
    }
    loop {
        let update = match requests.recv_timeout(Duration::from_secs(2)) {
            Ok(Request::Refresh) | Err(mpsc::RecvTimeoutError::Timeout) => {
                Update::Phones(wifi::discover())
            }
            Ok(Request::Pair(endpoint, code)) => match wifi::pair(endpoint, &code) {
                Ok(()) => Update::Paired(endpoint, wifi::discover()),
                Err(error) => Update::Error(error),
            },
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if updates.send(update).is_err() {
            break;
        }
    }
}

fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label
}

fn address_field() -> gtk::Entry {
    let field = gtk::Entry::new();
    field.set_placeholder_text(Some("IP address and port"));
    field.set_hexpand(true);
    field
}

fn options(picker: &gtk::DropDown, choices: &[&str], selected: Option<usize>) {
    let model = gtk::StringList::new(choices);
    picker.set_model(Some(&model));
    picker.set_selected(
        selected
            .or_else(|| (choices.len() == 1).then_some(0))
            .map_or(gtk::INVALID_LIST_POSITION, |index| index as u32),
    );
}

fn update_options(
    state: &RefCell<Discovery>,
    found: Discovery,
    phones: &gtk::DropDown,
    pairing: &gtk::DropDown,
    paired: Option<SocketAddr>,
) {
    let old = state.borrow();
    if old.phones != found.phones || paired.is_some() {
        let selected = paired
            .and_then(|paired| {
                let mut matches = found.phones.iter().enumerate().filter(|(_, phone)| {
                    phone
                        .address
                        .is_some_and(|address| address.ip() == paired.ip())
                });
                match (matches.next(), matches.next()) {
                    (Some((index, _)), None) => Some(index),
                    _ => None,
                }
            })
            .or_else(|| {
                let previous = old.phones.get(phones.selected() as usize)?;
                found.phones.iter().position(|phone| {
                    phone.target == previous.target
                        || (phone.address.is_some() && phone.address == previous.address)
                })
            });
        let labels = found
            .phones
            .iter()
            .map(|phone| phone.label.as_str())
            .collect::<Vec<_>>();
        options(phones, &labels, selected);
        phones.set_visible(!found.phones.is_empty());
    }
    if old.pairing != found.pairing {
        let selected = old
            .pairing
            .get(pairing.selected() as usize)
            .and_then(|previous| {
                found
                    .pairing
                    .iter()
                    .position(|endpoint| endpoint == previous)
            });
        let labels = found
            .pairing
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        options(
            pairing,
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            selected,
        );
        pairing.set_visible(!found.pairing.is_empty());
    }
    drop(old);
    *state.borrow_mut() = found;
}

pub fn show(parent: &gtk::ApplicationWindow, start_camera: impl Fn(Target) + 'static) {
    let window = gtk::Window::builder()
        .title("Start over Wi-Fi")
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(480)
        .build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
    root.set_margin_top(18);
    root.set_margin_bottom(18);
    root.set_margin_start(18);
    root.set_margin_end(18);
    root.append(&label(
        "Put both devices on the same network. On your phone, turn on Wireless debugging in Developer options.",
    ));

    let phones = gtk::DropDown::from_strings(&[]);
    phones.set_visible(false);
    root.append(&phones);

    let pair_setup = gtk::Expander::new(Some("Pair a new phone"));
    let pair_fields = gtk::Box::new(gtk::Orientation::Vertical, 8);
    pair_fields.append(&label(
        "On your phone, tap Pair device with pairing code. Leave that screen open.",
    ));
    let pairing = gtk::DropDown::from_strings(&[]);
    pairing.set_visible(false);
    pair_fields.append(&pairing);
    let manual_pair = address_field();
    manual_pair.set_placeholder_text(Some("Pairing address, if the phone is missing above"));
    pair_fields.append(&manual_pair);
    let code = gtk::Entry::builder()
        .visibility(false)
        .input_purpose(gtk::InputPurpose::Digits)
        .max_length(6)
        .placeholder_text("Six-digit pairing code")
        .build();
    pair_fields.append(&code);
    let pair = gtk::Button::with_label("Pair phone");
    pair_fields.append(&pair);
    pair_setup.set_child(Some(&pair_fields));
    root.append(&pair_setup);

    let manual_setup = gtk::Expander::new(Some("Enter address manually"));
    let manual_fields = gtk::Box::new(gtk::Orientation::Vertical, 6);
    manual_fields.append(&label(
        "Use IP address & port from the main Wireless debugging screen.",
    ));
    let manual = address_field();
    manual_fields.append(&manual);
    manual_setup.set_child(Some(&manual_fields));
    root.append(&manual_setup);

    let status = label("Looking for Android phones…");
    root.append(&status);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let refresh = gtk::Button::with_label("Refresh");
    let start = gtk::Button::with_label("Start camera");
    start.add_css_class("suggested-action");
    actions.append(&refresh);
    actions.append(&start);
    root.append(&actions);
    window.set_child(Some(&root));

    let state = Rc::new(RefCell::new(Discovery::default()));
    let closed = Rc::new(Cell::new(false));
    let (jobs, requests) = mpsc::sync_channel(1);
    let (updates, incoming) = mpsc::channel();
    thread::spawn(move || discover_in_background(requests, updates));

    let refresh_jobs = jobs.clone();
    refresh.connect_clicked(move |_| {
        let _ = refresh_jobs.try_send(Request::Refresh);
    });

    let pair_state = Rc::clone(&state);
    let pair_status = status.clone();
    let pair_picker = pairing.clone();
    let start_after_pair = start.clone();
    pair.connect_clicked(move |button| {
        let manual = manual_pair.text();
        let endpoint = if manual.trim().is_empty() {
            pair_state.borrow().pairing.get(pair_picker.selected() as usize).copied()
                .ok_or_else(|| "Open the pairing screen on your phone, then select it or enter its pairing address.".to_owned())
        } else {
            wifi::address(&manual)
        };
        let endpoint = match endpoint {
            Ok(endpoint) => endpoint,
            Err(error) => {
                pair_status.set_text(&error);
                return;
            }
        };
        let entered = code.text();
        if jobs.try_send(Request::Pair(endpoint, entered.to_string())).is_ok() {
            code.set_text("");
            button.set_sensitive(false);
            start_after_pair.set_sensitive(false);
            pair_status.set_text("Pairing with your phone…");
        } else {
            pair_status.set_text("Still looking for phones. Try Pair phone again in a moment.");
        }
    });

    let start_state = Rc::clone(&state);
    let start_phones = phones.clone();
    let start_status = status.clone();
    let start_window = window.downgrade();
    let start_manual = manual_setup.clone();
    start.connect_clicked(move |_| {
        let target = if start_manual.is_expanded() && !manual.text().trim().is_empty() {
            wifi::address(&manual.text()).map(Target::Address)
        } else {
            start_state
                .borrow()
                .phones
                .get(start_phones.selected() as usize)
                .map(|phone| phone.target.clone())
                .ok_or_else(|| "Select a phone, pair a new phone, or enter its address.".to_owned())
        };
        match target {
            Ok(target) => {
                if let Some(window) = start_window.upgrade() {
                    window.close();
                }
                start_camera(target);
            }
            Err(error) => start_status.set_text(&error),
        }
    });

    let gone = Rc::clone(&closed);
    window.connect_visible_notify(move |window| {
        if !window.is_visible() {
            gone.set(true);
        }
    });
    window.present();
    let initial = Cell::new(true);
    glib::timeout_add_local(Duration::from_millis(100), move || {
        if closed.get() {
            return glib::ControlFlow::Break;
        }
        for update in incoming.try_iter() {
            match update {
                Update::Phones(found) => {
                    if initial.replace(false) {
                        status.set_text(if found.phones.is_empty() {
                            "No phones found yet. Check Wireless debugging or enter an address."
                        } else {
                            "Select your phone. Pair it first if you haven’t used it with this computer."
                        });
                    } else if pair.is_sensitive()
                        && !found.phones.is_empty()
                        && status.text().starts_with("No phones found")
                    {
                        status.set_text("Select your phone. Pair it first if needed.");
                    }
                    update_options(&state, found, &phones, &pairing, None);
                }
                Update::Paired(endpoint, found) => {
                    let selected = found.phones.iter().any(|phone| {
                        phone
                            .address
                            .is_some_and(|address| address.ip() == endpoint.ip())
                    });
                    update_options(&state, found, &phones, &pairing, Some(endpoint));
                    pair.set_sensitive(true);
                    start.set_sensitive(true);
                    pair_setup.set_expanded(false);
                    if !selected {
                        manual_setup.set_expanded(true);
                    }
                    status.set_text(if selected {
                        "Phone paired. Select it and start the camera."
                    } else {
                        "Phone paired. Enter the address from the main Wireless debugging screen."
                    });
                }
                Update::Error(error) => {
                    pair.set_sensitive(true);
                    start.set_sensitive(true);
                    status.set_text(&error);
                }
            }
        }
        glib::ControlFlow::Continue
    });
}
