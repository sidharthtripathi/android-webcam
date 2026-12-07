use gtk4::glib;
use std::path::PathBuf;

fn settings_path() -> PathBuf {
    glib::user_config_dir().join("mintcam").join("studio.ini")
}

pub(super) fn load_camera() -> u32 {
    let key = glib::KeyFile::new();
    let _ = key.load_from_file(settings_path(), glib::KeyFileFlags::NONE);
    key.integer("studio", "camera")
        .ok()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value <= 1)
        .unwrap_or(0)
}

pub(super) fn save_camera(camera: u32) -> Result<(), String> {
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
