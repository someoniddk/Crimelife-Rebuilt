//! What a phone needs before the game can start, and what the system does for
//! it there. How the app is built: `packaging/android/README.md`.

use bevy::android::android_activity::ndk_sys::ANativeActivity;
use bevy::android::android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent, WindowManagerFlags};
use bevy::android::ANDROID_APP;
use jni::objects::{JBooleanArray, JIntArray, JObject, JObjectArray, JString, JValue};
use jni::sys::jsize;
use jni::{JNIEnv, JavaVM};
use std::ffi::{c_void, CString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::pad::bluetooth::{axis, Facts};

/// The list of all files of the game in the app, its first line a fingerprint
/// of them. Written by `packaging/android/build.sh`.
const LIST: &str = "files.txt";
/// Left for the next start, which goes straight to the main menu.
const AGAIN: &str = "again";
/// Everything but the game is hidden, until somebody swipes from the edge.
const ALONE: i32 = 0x1000 | 0x0800 | 0x0400 | 0x0200 | 0x0100 | 0x0004 | 0x0002;
const NEW_TASK: i32 = 0x1000_0000;
const CLEAR_TASK: i32 = 0x0000_8000;

static FILES: OnceLock<PathBuf> = OnceLock::new();

/// The folder with the game's files, which are read like on a computer.
pub fn asset_root() -> PathBuf {
    FILES.get().cloned().unwrap_or_else(|| PathBuf::from("assets"))
}

unsafe extern "C" {
    /// Of the library `android-activity`; starts `android_main` on a thread.
    fn ANativeActivity_onCreate(activity: *mut ANativeActivity, saved: *mut c_void, size: usize);
    fn _exit(status: i32) -> !;
}

/// The first thing that the system calls, by its name in the manifest.
#[unsafe(no_mangle)]
unsafe extern "C" fn crimelife_on_create(activity: *mut ANativeActivity, saved: *mut c_void, size: usize) {
    // SAFETY: the system passes a valid activity, and its table of callbacks
    // is there to be filled in here.
    unsafe {
        ANativeActivity_onCreate(activity, saved, size);
        (*(*activity).callbacks).onDestroy = Some(on_destroy);
    }
}

/// The system closes the window for good. The library would wait here for the
/// end of the window loop, which never comes, and the app would hang. That
/// also happens when the system only wants to make a new window, after a new
/// wallpaper with other colours for example; then the game starts anew.
unsafe extern "C" fn on_destroy(activity: *mut ANativeActivity) {
    // SAFETY: this is the thread of the activity, which is valid until this
    // function returns. Nothing is cleaned up, as the game is still running.
    unsafe {
        if let Ok(mut env) = JNIEnv::from_raw((*activity).env.cast()) {
            let activity = JObject::from_raw((*activity).clazz.cast());
            let again = env.call_method(&activity, "isChangingConfigurations", "()Z", &[]);
            if again.and_then(|again| again.z()).unwrap_or(false) {
                let _ = start_activity(&mut env, &activity);
            }
        }
        _exit(0)
    }
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        // The system kept the process of a game that was closed. A window
        // loop exists once in a process, so a new one is needed.
        let _ = with_activity(&app, start_activity);
        std::process::exit(0);
    }
    let own = app.internal_data_path().expect("the app has a folder");
    // Saved games and mods go where a computer can get at them by cable.
    let shared = app.external_data_path().unwrap_or_else(|| own.clone());
    // SAFETY: the game has not started any other thread yet.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", &shared);
        std::env::set_var("HOME", &shared);
        std::env::set_var("TMPDIR", &own);
        if std::fs::remove_file(own.join(AGAIN)).is_ok() {
            std::env::set_var(crate::menu::BACK_TO_MENU, "1");
        }
    }
    let _ = ANDROID_APP.set(app.clone());
    let files = own.join("assets");
    if !unpacked(&app, &files) {
        unpack_awake(&app, &files);
    }
    let _ = FILES.set(files);
    app.set_window_flags(WindowManagerFlags::KEEP_SCREEN_ON, WindowManagerFlags::empty());
    hide_bars();
    #[cfg(feature = "vr")]
    show_activity(&app);
    crate::run();
    // The process would live on, and could not start the game again.
    std::process::exit(0);
}

/// The headset wants to know the activity; what the library `android-activity`
/// tells everybody else about is only the app around it.
#[cfg(feature = "vr")]
fn show_activity(app: &AndroidApp) {
    // SAFETY: both live as long as the process, and nobody has asked yet.
    unsafe {
        ndk_context::release_android_context();
        ndk_context::initialize_android_context(app.vm_as_ptr(), app.activity_as_ptr());
    }
}

fn read_packed(app: &AndroidApp, name: &str) -> std::io::Result<Vec<u8>> {
    let missing = || std::io::Error::other(format!("{name} is missing in the app"));
    let mut file = app.asset_manager().open(&CString::new(name)?).ok_or_else(missing)?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    Ok(data)
}

/// Whether the files are there, and from this version.
fn unpacked(app: &AndroidApp, folder: &Path) -> bool {
    let there = std::fs::read(folder.join(LIST));
    there.is_ok_and(|there| read_packed(app, LIST).is_ok_and(|list| there == list))
}

/// Unpacks the files, which takes many seconds, and then starts the game anew.
/// Meanwhile it answers the system, which would offer to close the game after
/// five seconds without one. The window loop needs to hear of the window
/// itself, so it cannot take over from here.
fn unpack_awake(app: &AndroidApp, folder: &Path) -> ! {
    let (worker, folder) = (app.clone(), folder.to_path_buf());
    let work = std::thread::spawn(move || unpack(&worker, &folder));
    while !work.is_finished() {
        app.poll_events(Some(Duration::from_millis(50)), |event| match event {
            PollEvent::Main(MainEvent::InputAvailable) => {
                if let Ok(mut events) = app.input_events_iter() {
                    while events.next(|_| InputStatus::Unhandled) {}
                }
            }
            _ => {}
        });
    }
    match work.join() {
        Ok(Ok(())) => {}
        Ok(Err(error)) => panic!("cannot unpack the files of the game: {error}"),
        Err(_) => panic!("cannot unpack the files of the game"),
    }
    let _ = with_activity(app, start_activity);
    std::process::exit(0);
}

/// Copies the files out of the app. The list is written last, so half a copy
/// does not count.
fn unpack(app: &AndroidApp, folder: &Path) -> std::io::Result<()> {
    let read = |name: &str| read_packed(app, name);
    let list = read(LIST)?;
    if folder.exists() {
        std::fs::remove_dir_all(folder)?;
    }
    let text = String::from_utf8_lossy(&list);
    for name in text.lines().skip(1) {
        let path = folder.join(name);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, read(name)?)?;
    }
    std::fs::write(folder.join(LIST), &list)
}

/// Does something with the app's activity in Java.
fn with_activity<T>(
    app: &AndroidApp,
    deed: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    // SAFETY: both pointers are valid as long as the app runs.
    let java = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.map_err(|error| error.to_string())?;
    let mut env = java.attach_current_thread().map_err(|error| error.to_string())?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    // This thread stays with Java for good, so what it gets from there has to
    // be given back each time.
    let done = env.with_local_frame(32, |env| deed(env, &activity));
    if done.is_err() {
        // Nothing else works in Java until somebody has looked at it.
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    done.map_err(|error| error.to_string())
}

/// Hides the bars of the system, which come back with every other app.
pub fn hide_bars() {
    let Some(app) = ANDROID_APP.get() else { return };
    let same = app.clone();
    // Java allows it on its main thread only.
    app.run_on_java_main_thread(Box::new(move || {
        let done = with_activity(&same, |env, activity| {
            let window = env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?.l()?;
            let view = env.call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?.l()?;
            env.call_method(&view, "setSystemUiVisibility", "(I)V", &[JValue::Int(ALONE)])?.v()
        });
        if let Err(error) = done {
            bevy::log::warn!("cannot hide the bars: {error}");
        }
    }));
}

/// Opens an address in the browser of the phone.
pub fn open_site(address: &str) -> Result<(), String> {
    let app = ANDROID_APP.get().ok_or("the app is not there")?;
    with_activity(app, |env, activity| {
        let address = env.new_string(address)?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&address)],
            )?
            .l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&action), JValue::Object(&uri)],
        )?;
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?.v()
    })
}

/// Which controllers there are, and about those not in `known` what the system
/// knows of them.
pub fn controllers(known: &[i32]) -> Result<(Vec<i32>, Vec<(i32, Facts)>), String> {
    /// `InputDevice.SOURCE_...`. With sticks it is a controller for sure. Some
    /// fingerprint readers say they are a gamepad, but have no button A.
    const JOYSTICK: i32 = 0x0100_0010;
    const GAMEPAD: i32 = 0x0000_0401;
    const BUTTON_A: i32 = 96;
    const DEVICE: &str = "android/view/InputDevice";
    let app = ANDROID_APP.get().ok_or("the app is not there")?;
    with_activity(app, |env, _| {
        let ids: JIntArray = env.call_static_method(DEVICE, "getDeviceIds", "()[I", &[])?.l()?.into();
        let mut all = vec![0; env.get_array_length(&ids)? as usize];
        env.get_int_array_region(&ids, 0, &mut all)?;
        let (mut there, mut new) = (Vec::new(), Vec::new());
        for id in all {
            if known.contains(&id) {
                there.push(id);
                continue;
            }
            let facts = env.with_local_frame(16, |env| -> jni::errors::Result<Option<Facts>> {
                let get = "(I)Landroid/view/InputDevice;";
                let device = env.call_static_method(DEVICE, "getDevice", get, &[JValue::Int(id)])?.l()?;
                if device.is_null() {
                    return Ok(None);
                }
                let sources = env.call_method(&device, "getSources", "()I", &[])?.i()?;
                if sources & JOYSTICK != JOYSTICK {
                    if sources & GAMEPAD != GAMEPAD {
                        return Ok(None);
                    }
                    let keys = env.new_int_array(1)?;
                    env.set_int_array_region(&keys, 0, &[BUTTON_A])?;
                    let has = env.call_method(&device, "hasKeys", "([I)[Z", &[JValue::Object(&keys)])?.l()?;
                    let mut found = [0];
                    env.get_boolean_array_region(JBooleanArray::from(has), 0, &mut found)?;
                    if found[0] == 0 {
                        return Ok(None);
                    }
                }
                let name = JString::from(env.call_method(&device, "getName", "()Ljava/lang/String;", &[])?.l()?);
                let name = String::from(env.get_string(&name)?);
                let vendor = env.call_method(&device, "getVendorId", "()I", &[])?.i()? as u16;
                let mut has = |axis: i32| -> jni::errors::Result<bool> {
                    let range = "(I)Landroid/view/InputDevice$MotionRange;";
                    Ok(!env.call_method(&device, "getMotionRange", range, &[JValue::Int(axis)])?.l()?.is_null())
                };
                let has_rx = has(axis::RX)? && has(axis::RY)?;
                let has_triggers = has(axis::LEFT_TRIGGER)? || has(axis::BRAKE)?;
                Ok(Some(Facts { name, vendor, has_rx, has_triggers }))
            })?;
            if let Some(facts) = facts {
                there.push(id);
                new.push((id, facts));
            }
        }
        Ok((there, new))
    })
}

/// Asks the player whether the game may read the music of the phone, unless
/// they have said yes before. Waits for the answer, so not on the main thread.
pub fn may_read_music() -> Result<bool, String> {
    let app = ANDROID_APP.get().ok_or("the app is not there")?;
    let version = with_activity(app, |env, _| {
        env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()
    })?;
    let permission = match version {
        33.. => "android.permission.READ_MEDIA_AUDIO",
        _ => "android.permission.READ_EXTERNAL_STORAGE",
    };
    let allowed = || {
        with_activity(app, |env, activity| {
            let name = env.new_string(permission)?;
            let check = "(Ljava/lang/String;)I";
            Ok(env.call_method(activity, "checkSelfPermission", check, &[JValue::Object(&name)])?.i()? == 0)
        })
    };
    let in_front = || {
        with_activity(app, |env, activity| env.call_method(activity, "hasWindowFocus", "()Z", &[])?.z())
    };
    if allowed()? {
        return Ok(true);
    }
    let same = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        let done = with_activity(&same, |env, activity| {
            let name = env.new_string(permission)?;
            let names = env.new_object_array(1, "java/lang/String", &name)?;
            let ask = "([Ljava/lang/String;I)V";
            env.call_method(activity, "requestPermissions", ask, &[JValue::Object(&names), JValue::Int(1)])?.v()
        });
        if let Err(error) = done {
            bevy::log::warn!("cannot ask for the music: {error}");
        }
    }));
    // The question is a window in front of the game. Whoever has said no twice
    // is not asked again: then there is none.
    let wait = |long: Duration, until: &dyn Fn() -> Result<bool, String>| -> Result<bool, String> {
        let end = Instant::now() + long;
        while Instant::now() < end {
            if until()? {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(false)
    };
    if wait(Duration::from_secs(3), &|| Ok(!in_front()?))? {
        wait(Duration::from_secs(600), &|| Ok(in_front()?))?;
    }
    wait(Duration::from_secs(1), &allowed)
}

/// The folders of the phone and of its memory card that songs are in.
pub fn music_folders() -> Vec<PathBuf> {
    let Some(app) = ANDROID_APP.get() else { return Vec::new() };
    let found = with_activity(app, |env, activity| {
        // The app has a folder of its own in each memory, a few levels down.
        let get = "(Ljava/lang/String;)[Ljava/io/File;";
        let own = env.call_method(activity, "getExternalFilesDirs", get, &[JValue::Object(&JObject::null())])?;
        let own = JObjectArray::from(own.l()?);
        let count: jsize = env.get_array_length(&own)?;
        let mut paths = Vec::new();
        for number in 0..count {
            let file = env.get_object_array_element(&own, number)?;
            // A card that is being taken out.
            if file.is_null() {
                continue;
            }
            let path = JString::from(env.call_method(&file, "getPath", "()Ljava/lang/String;", &[])?.l()?);
            paths.push(String::from(env.get_string(&path)?));
        }
        Ok(paths)
    });
    let paths = found.unwrap_or_else(|error| {
        bevy::log::warn!("cannot find the memory of the phone: {error}");
        Vec::new()
    });
    let memories = paths.iter().filter_map(|path| Some(path.split_once("/Android/")?.0));
    memories.flat_map(|memory| ["Music", "Download"].map(|name| Path::new(memory).join(name))).collect()
}

/// Asks the system for the game once more, in a task of its own.
fn start_activity(env: &mut JNIEnv, activity: &JObject) -> jni::errors::Result<()> {
    let name = env.call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
    let manager = env
        .call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?
        .l()?;
    let intent = env
        .call_method(
            &manager,
            "getLaunchIntentForPackage",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&name)],
        )?
        .l()?;
    let flags = JValue::Int(NEW_TASK | CLEAR_TASK);
    env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[flags])?;
    env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?.v()
}

/// A fresh game in a fresh process, which begins with the main menu.
pub fn start_again() -> std::io::Result<()> {
    let app = ANDROID_APP.get().ok_or_else(|| std::io::Error::other("the app is not there"))?;
    let own = app.internal_data_path().ok_or_else(|| std::io::Error::other("no folder"))?;
    std::fs::write(own.join(AGAIN), "")?;
    with_activity(app, start_activity).map_err(std::io::Error::other)
}
