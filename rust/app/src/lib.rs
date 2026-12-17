//! Native Android UI for segra.tv, written in Rust with Slint.
//!
//! The UI is rendered natively (Skia via Slint's android-activity backend).
//! There is no WebView and no Java/Kotlin code: Android starts `android_main`
//! from `libsegra_app.so` through `android.app.NativeActivity`.

slint::include_modules!();

use std::sync::{Arc, Mutex};
use std::thread;

use segra_core as core;

// ---------- Opening links in the system browser ----------

#[cfg(target_os = "android")]
static ANDROID_APP: std::sync::OnceLock<slint::android::AndroidApp> = std::sync::OnceLock::new();

fn open_in_browser(url: &str) {
    #[cfg(target_os = "android")]
    {
        if let Err(error) = android_open_url(url) {
            eprintln!("Could not open URL: {error}");
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = url;
    }
}

#[cfg(target_os = "android")]
fn android_open_url(url: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    use jni::JavaVM;

    let app = ANDROID_APP.get().ok_or("Android app is not ready")?;
    // Safety: android-activity documents that the pointers stay valid for the
    // lifetime of the app handle.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }
        .map_err(|error| error.to_string())?;

    let mut env = vm
        .attach_current_thread()
        .map_err(|error| error.to_string())?;

    let result: jni::errors::Result<()> = (|| {
        let action = env.new_string("android.intent.action.VIEW")?;
        let url_string = env.new_string(url)?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&JObject::from(url_string))],
            )?
            .l()?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[
                JValue::Object(&JObject::from(action)),
                JValue::Object(&uri),
            ],
        )?;
        // FLAG_ACTIVITY_NEW_TASK
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(0x1000_0000)],
        )?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
        env.call_method(
            &activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )?;
        Ok(())
    })();
    result.map_err(|error| error.to_string())
}

// ---------- UI state helpers ----------

fn refresh_games_view(ui: &AppWindow, all_games: &Arc<Mutex<Vec<String>>>, query: &str) {
    let games = all_games.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (page, total) = core::search_games(&games, query, core::MAX_SEARCH_RESULTS);
    let items: Vec<slint::SharedString> = page
        .iter()
        .map(|name| slint::SharedString::from(name.as_str()))
        .collect();
    ui.set_games(slint::ModelRc::new(slint::VecModel::from(items)));
    ui.set_match_count(total as i32);
    ui.set_showing_count(page.len() as i32);
}

fn load_games(ui: &AppWindow, all_games: Arc<Mutex<Vec<String>>>) {
    ui.set_games_loading(true);
    ui.set_games_error(slint::SharedString::from(""));
    let weak = ui.as_weak();
    thread::spawn(move || {
        let result = core::fetch_games();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_games_loading(false);
            match result {
                Ok(games) => {
                    ui.set_total_games_label(
                        format!("{}", core::format_count(games.len() as u64)).into(),
                    );
                    *all_games
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = games;
                    let query = ui.get_query().to_string();
                    refresh_games_view(&ui, &all_games, &query);
                }
                Err(error) => {
                    ui.set_games_error(error.into());
                }
            }
        });
    });
}

fn load_release(ui: &AppWindow) {
    ui.set_release_loading(true);
    ui.set_release_error(slint::SharedString::from(""));
    let weak = ui.as_weak();
    thread::spawn(move || {
        let result = core::fetch_release();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_release_loading(false);
            match result {
                Ok(release) => {
                    ui.set_release_version(release.version.into());
                    ui.set_release_date(release.published.into());
                    ui.set_release_size(release.size.into());
                    ui.set_download_url(release.download_url.into());
                }
                Err(error) => {
                    ui.set_release_error(error.into());
                }
            }
        });
    });
}

fn load_repo(ui: &AppWindow) {
    let weak = ui.as_weak();
    thread::spawn(move || {
        let result = core::fetch_repo();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Ok(stats) = result {
                ui.set_stars(core::format_count(stats.stars).into());
                ui.set_forks(core::format_count(stats.forks).into());
            }
        });
    });
}

// ---------- App entry ----------

fn run_ui() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let all_games: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    {
        let weak = ui.as_weak();
        let all_games = all_games.clone();
        ui.on_refresh(move || {
            if let Some(ui) = weak.upgrade() {
                load_games(&ui, all_games.clone());
                load_release(&ui);
                load_repo(&ui);
            }
        });
    }

    {
        let weak = ui.as_weak();
        ui.on_open_url(move |url| {
            let url = url.to_string();
            if url.starts_with("https://") || url.starts_with("http://") {
                open_in_browser(&url);
            }
            let _ = weak;
        });
    }

    {
        let weak = ui.as_weak();
        let all_games = all_games.clone();
        ui.on_search_changed(move |query| {
            if let Some(ui) = weak.upgrade() {
                refresh_games_view(&ui, &all_games, &query.to_string());
            }
        });
    }

    load_games(&ui, all_games);
    load_release(&ui);
    load_repo(&ui);

    ui.run()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    let _ = ANDROID_APP.set(app.clone());
    if let Err(error) = slint::android::init(app) {
        eprintln!("Could not start Slint on Android: {error}");
        return;
    }
    if let Err(error) = run_ui() {
        eprintln!("Segra TV stopped with an error: {error}");
    }
}
