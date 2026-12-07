use gtk4::gio;
use gtk4::gio::prelude::*;
use gtk4::glib::{self, variant::ToVariant};
use std::rc::Rc;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const ITEM_PATH: &str = "/StatusNotifierItem";
const ITEM_INTERFACE: &str = "org.kde.StatusNotifierItem";

pub struct Tray {
    connection: gio::DBusConnection,
    item: Option<gio::RegistrationId>,
    unwatch: Option<Box<dyn FnOnce()>>,
    cancellation: gio::Cancellable,
}

impl Tray {
    pub fn register(
        connection: &gio::DBusConnection,
        activate: impl Fn() + 'static,
        availability: impl Fn(bool) + 'static,
    ) -> Result<Self, glib::Error> {
        let info = gio::DBusNodeInfo::for_xml(
            r#"<node>
              <interface name="org.kde.StatusNotifierItem">
                <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
                <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
                <property name="Category" type="s" access="read"/>
                <property name="Id" type="s" access="read"/>
                <property name="Title" type="s" access="read"/>
                <property name="Status" type="s" access="read"/>
                <property name="IconName" type="s" access="read"/>
                <property name="ItemIsMenu" type="b" access="read"/>
              </interface>
            </node>"#,
        )?;
        let interface = info
            .lookup_interface(ITEM_INTERFACE)
            .expect("tray interface");
        let item = connection.register_object(
            ITEM_PATH,
            &interface,
            move |_, _, _, _, _, _, invocation| {
                invocation.return_value(None);
                activate();
            },
            |_, _, _, _, property| match property {
                "Category" => "ApplicationStatus".to_variant(),
                "Id" => "mintcam".to_variant(),
                "Title" => "MintCam".to_variant(),
                "Status" => "Active".to_variant(),
                "IconName" => "camera-video".to_variant(),
                "ItemIsMenu" => false.to_variant(),
                _ => unreachable!("unknown tray property"),
            },
            |_, _, _, _, _, _| false,
        )?;

        let availability = Rc::new(availability);
        let on_appear = Rc::clone(&availability);
        let cancellation = gio::Cancellable::new();
        let pending = cancellation.clone();
        let watcher = gio::bus_watch_name_on_connection(
            connection,
            WATCHER,
            gio::BusNameWatcherFlags::NONE,
            move |connection, _, owner| {
                let update = Rc::clone(&on_appear);
                connection.call(
                    Some(owner),
                    "/StatusNotifierWatcher",
                    WATCHER,
                    "RegisterStatusNotifierItem",
                    Some(&(ITEM_PATH,).to_variant()),
                    None,
                    gio::DBusCallFlags::NONE,
                    2_000,
                    Some(&pending),
                    move |result| update(result.is_ok()),
                );
            },
            move |_, _| availability(false),
        );
        Ok(Self {
            connection: connection.clone(),
            item: Some(item),
            unwatch: Some(Box::new(move || gio::bus_unwatch_name(watcher))),
            cancellation,
        })
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.cancellation.cancel();
        if let Some(unwatch) = self.unwatch.take() {
            unwatch();
        }
        if let Some(item) = self.item.take() {
            let _ = self.connection.unregister_object(item);
        }
    }
}
