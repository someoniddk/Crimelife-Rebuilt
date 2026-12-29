//! The game's name and icon. Pictures: `tools/make_brand.py`.

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy::winit::WINIT_WINDOWS;
use winit::window::Icon;

pub const NAME: &str = "Crimelife: Rebuilt";
/// What the desktop knows the window by: the name of the program.
pub const PROGRAM: &str = env!("CARGO_PKG_NAME");

fn icon() -> Option<Icon> {
    let picture = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?.into_rgba8();
    let (width, height) = picture.dimensions();
    Icon::from_rgba(picture.into_raw(), width, height).ok()
}

/// Puts the icon on the window as soon as there is one. Only the main thread
/// may touch windows, hence the marker.
pub fn set_icon(window: Query<Entity, With<PrimaryWindow>>, mut done: Local<bool>, _main_thread: NonSendMarker) {
    if *done {
        return;
    }
    let Ok(window) = window.single() else { return };
    WINIT_WINDOWS.with_borrow(|windows| {
        let Some(window) = windows.get_window(window) else { return };
        *done = true;
        let icon = icon();
        #[cfg(windows)]
        winit::platform::windows::WindowExtWindows::set_taskbar_icon(&**window, icon.clone());
        window.set_window_icon(icon);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_can_be_shown() {
        assert!(icon().is_some());
    }

    /// `build.rs` hands this file to the linker for Windows only, where a
    /// broken one would be noticed late.
    #[test]
    fn the_windows_program_has_an_icon_and_a_name() {
        let file = include_bytes!("../packaging/windows.res");
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let mut kinds = Vec::new();
        let mut at = 0;
        while at < file.len() {
            let (size, head) = (number(at), number(at + 4));
            kinds.push(number(at + 8) >> 16);
            at += (head + size).next_multiple_of(4);
        }
        assert_eq!(at, file.len());
        assert_eq!(kinds, [0, 3, 3, 3, 3, 3, 3, 3, 14, 16]);
        let name: Vec<u8> = NAME.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(file.windows(name.len()).any(|part| part == name));
    }
}
