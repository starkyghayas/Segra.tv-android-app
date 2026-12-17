//! Native Android UI for segra.tv, written in Rust with Slint.
//!
//! The UI is drawn natively (Skia via Slint's android-activity backend).
//! There is no WebView: Android starts `android_main` from `libsagra_app.so`
//! through `android.app.NativeActivity`. Video playback is handed to a small
//! Android Media3 ExoPlayer activity in Java (`PlayerActivity`).

slint::include_modules!();

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use segra_core as core;
use slint::Model;

const FEED_PAGE: usize = 12;
const SEARCH_PAGE: usize = 60;
const IMAGE_CACHE_LIMIT: usize = 160;

// ---------- Android JNI bridge ----------

#[cfg(target_os = "android")]
static ANDROID_APP: std::sync::OnceLock<slint::android::AndroidApp> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
fn with_android<T>(
    f: impl for<'a> FnOnce(
        &mut jni::JNIEnv<'a>,
        &jni::objects::JObject<'static>,
    ) -> Result<T, String>,
) -> Result<T, String> {
    use jni::objects::JObject;
    use jni::JavaVM;

    let app = ANDROID_APP.get().ok_or("Android app is not ready")?;
    // Safety: android-activity keeps these pointers valid for the app lifetime.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }
        .map_err(|error| error.to_string())?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|error| error.to_string())?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    f(&mut env, &activity)
}

#[cfg(target_os = "android")]
fn dispatch_intent(
    env: &mut jni::JNIEnv<'_>,
    activity: &jni::objects::JObject<'static>,
    intent: jni::objects::JObject<'_>,
) -> Result<(), String> {
    use jni::objects::JValue;
    env.call_method(
        &intent,
        "addFlags",
        "(I)Landroid/content/Intent;",
        &[JValue::Int(0x1000_0000)],
    )
    .map_err(|error| error.to_string())?;
    env.call_method(
        activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[JValue::Object(&intent)],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(target_os = "android")]
fn android_open_url(url: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    with_android(|env, activity| {
        let action = env
            .new_string("android.intent.action.VIEW")
            .map_err(|error| error.to_string())?;
        let url_string = env.new_string(url).map_err(|error| error.to_string())?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&JObject::from(url_string))],
            )
            .map_err(|error| error.to_string())?
            .l()
            .map_err(|error| error.to_string())?;
        let intent = env
            .new_object(
                "android/content/Intent",
                "(Ljava/lang/String;Landroid/net/Uri;)V",
                &[JValue::Object(&JObject::from(action)), JValue::Object(&uri)],
            )
            .map_err(|error| error.to_string())?;
        dispatch_intent(env, activity, intent)
    })
}

#[cfg(target_os = "android")]
fn android_play_video(url: &str, title: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    with_android(|env, activity| {
        let intent = env
            .new_object("android/content/Intent", "()V", &[])
            .map_err(|error| error.to_string())?;
        let class_name = env
            .new_string("tv.sagra.android.PlayerActivity")
            .map_err(|error| error.to_string())?;
        env.call_method(
            &intent,
            "setClassName",
            "(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;",
            &[
                JValue::Object(activity),
                JValue::Object(&JObject::from(class_name)),
            ],
        )
        .map_err(|error| error.to_string())?;

        let key_url = env.new_string("url").map_err(|error| error.to_string())?;
        let value_url = env.new_string(url).map_err(|error| error.to_string())?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[
                JValue::Object(&JObject::from(key_url)),
                JValue::Object(&JObject::from(value_url)),
            ],
        )
        .map_err(|error| error.to_string())?;

        let key_title = env.new_string("title").map_err(|error| error.to_string())?;
        let value_title = env
            .new_string(title)
            .map_err(|error| error.to_string())?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[
                JValue::Object(&JObject::from(key_title)),
                JValue::Object(&JObject::from(value_title)),
            ],
        )
        .map_err(|error| error.to_string())?;

        dispatch_intent(env, activity, intent)
    })
}

#[cfg(target_os = "android")]
fn android_share_text(text: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    with_android(|env, activity| {
        let action = env
            .new_string("android.intent.action.SEND")
            .map_err(|error| error.to_string())?;
        let intent = env
            .new_object(
                "android/content/Intent",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&JObject::from(action))],
            )
            .map_err(|error| error.to_string())?;
        let mime = env
            .new_string("text/plain")
            .map_err(|error| error.to_string())?;
        env.call_method(
            &intent,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&JObject::from(mime))],
        )
        .map_err(|error| error.to_string())?;
        let key_text = env
            .new_string("android.intent.extra.TEXT")
            .map_err(|error| error.to_string())?;
        let value_text = env.new_string(text).map_err(|error| error.to_string())?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[
                JValue::Object(&JObject::from(key_text)),
                JValue::Object(&JObject::from(value_text)),
            ],
        )
        .map_err(|error| error.to_string())?;
        let label = env
            .new_string("Share clip")
            .map_err(|error| error.to_string())?;
        let chooser = env
            .call_static_method(
                "android/content/Intent",
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[
                    JValue::Object(&intent),
                    JValue::Object(&JObject::from(label)),
                ],
            )
            .map_err(|error| error.to_string())?
            .l()
            .map_err(|error| error.to_string())?;
        dispatch_intent(env, activity, chooser)
    })
}

#[cfg(target_os = "android")]
fn android_copy_text(text: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    with_android(|env, activity| {
        let service_name = env
            .new_string("clipboard")
            .map_err(|error| error.to_string())?;
        let manager = env
            .call_method(
                activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&JObject::from(service_name))],
            )
            .map_err(|error| error.to_string())?
            .l()
            .map_err(|error| error.to_string())?;
        let label = env
            .new_string("Segra link")
            .map_err(|error| error.to_string())?;
        let value_text = env.new_string(text).map_err(|error| error.to_string())?;
        let clip = env
            .call_static_method(
                "android/content/ClipData",
                "newPlainText",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                &[
                    JValue::Object(&JObject::from(label)),
                    JValue::Object(&JObject::from(value_text)),
                ],
            )
            .map_err(|error| error.to_string())?
            .l()
            .map_err(|error| error.to_string())?;
        env.call_method(
            &manager,
            "setPrimaryClip",
            "(Landroid/content/ClipData;)V",
            &[JValue::Object(&clip)],
        )
        .map_err(|error| error.to_string())?;
        Ok(())
    })
}

#[cfg(target_os = "android")]
fn android_files_dir() -> Result<String, String> {
    use jni::objects::JString;
    with_android(|env, activity| {
        let file = env
            .call_method(activity, "getFilesDir", "()Ljava/io/File;", &[])
            .map_err(|error| error.to_string())?
            .l()
            .map_err(|error| error.to_string())?;
        let path_object = env
            .call_method(&file, "getAbsolutePath", "()Ljava/lang/String;", &[])
            .map_err(|error| error.to_string())?
            .l()
            .map_err(|error| error.to_string())?;
        let jpath = JString::from(path_object);
        let path: String = env
            .get_string(&jpath)
            .map_err(|error| error.to_string())?
            .into();
        Ok(path)
    })
}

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

fn play_video(url: &str, title: &str) {
    #[cfg(target_os = "android")]
    {
        if let Err(error) = android_play_video(url, title) {
            eprintln!("Could not start player: {error}");
            open_in_browser(url);
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (url, title);
    }
}

fn share_text(text: &str) {
    #[cfg(target_os = "android")]
    {
        if let Err(error) = android_share_text(text) {
            eprintln!("Could not share text: {error}");
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = text;
    }
}

fn copy_text(text: &str) {
    #[cfg(target_os = "android")]
    {
        if let Err(error) = android_copy_text(text) {
            eprintln!("Could not copy text: {error}");
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = text;
    }
}

// ---------- Image loading with a small worker pool ----------

type ImageJob = Box<dyn FnOnce() + Send>;

#[derive(Clone)]
struct ImagePool {
    sender: Sender<ImageJob>,
}

impl ImagePool {
    fn new(worker_count: usize) -> Self {
        let (sender, receiver) = mpsc::channel::<ImageJob>();
        let receiver: Arc<Mutex<Receiver<ImageJob>>> = Arc::new(Mutex::new(receiver));
        for _ in 0..worker_count {
            let receiver = receiver.clone();
            thread::spawn(move || loop {
                let job = {
                    let guard = receiver.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    guard.recv()
                };
                match job {
                    Ok(job) => job(),
                    Err(_) => break,
                }
            });
        }
        ImagePool { sender }
    }

    fn spawn(&self, job: ImageJob) {
        let _ = self.sender.send(job);
    }
}

fn decode_image(bytes: &[u8], max_width: u32, max_height: u32) -> Option<(u32, u32, Vec<u8>)> {
    let image = image::load_from_memory(bytes).ok()?;
    let resized = image.resize(max_width, max_height, image::imageops::FilterType::Triangle);
    let rgba = resized.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height, rgba.into_raw()))
}

// ---------- Application state ----------

struct AppState {
    videos: Mutex<Vec<core::Video>>,
    catalog: Mutex<Vec<core::Game>>,
    games: Mutex<Vec<String>>,
    store: Mutex<Option<core::Store>>,
    seen: Mutex<HashMap<String, core::Video>>,
    creator_videos: Mutex<Vec<core::Video>>,
    image_pool: ImagePool,
    feed_limit: AtomicUsize,
    feed_sort: Mutex<core::VideoSort>,
    feed_game: Mutex<String>,
    search_mode: Mutex<core::SearchScope>,
    show_thumbnails: AtomicBool,
    show_avatars: AtomicBool,
    feed_gen: Arc<AtomicU64>,
    search_gen: Arc<AtomicU64>,
    creator_gen: Arc<AtomicU64>,
    library_gen: Arc<AtomicU64>,
}

impl AppState {
    fn new() -> Self {
        AppState {
            videos: Mutex::new(Vec::new()),
            catalog: Mutex::new(Vec::new()),
            games: Mutex::new(Vec::new()),
            store: Mutex::new(None),
            seen: Mutex::new(HashMap::new()),
            creator_videos: Mutex::new(Vec::new()),
            image_pool: ImagePool::new(3),
            feed_limit: AtomicUsize::new(FEED_PAGE),
            feed_sort: Mutex::new(core::VideoSort::Latest),
            feed_game: Mutex::new(String::new()),
            search_mode: Mutex::new(core::SearchScope::Videos),
            show_thumbnails: AtomicBool::new(true),
            show_avatars: AtomicBool::new(true),
            feed_gen: Arc::new(AtomicU64::new(0)),
            search_gen: Arc::new(AtomicU64::new(0)),
            creator_gen: Arc::new(AtomicU64::new(0)),
            library_gen: Arc::new(AtomicU64::new(0)),
        }
    }
}

fn with_store<T>(state: &AppState, f: impl FnOnce(&core::Store) -> T, fallback: T) -> T {
    match state
        .store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
    {
        Some(store) => f(store),
        None => fallback,
    }
}

fn save_setting(state: &AppState, key: &str, value: &str) {
    with_store(
        state,
        |store| {
            let _ = store.set_setting(key, value);
        },
        (),
    );
}

// Slint images and models must only be touched on the UI thread. They live in
// thread-local storage, not in the shared (Send + Sync) application state.
thread_local! {
    static IMAGE_CACHE: RefCell<HashMap<String, slint::Image>> = RefCell::new(HashMap::new());
    static FEED_MODEL: RefCell<Option<Rc<slint::VecModel<VideoCard>>>> = const { RefCell::new(None) };
    static SEARCH_MODEL: RefCell<Option<Rc<slint::VecModel<VideoCard>>>> = const { RefCell::new(None) };
    static CREATOR_MODEL: RefCell<Option<Rc<slint::VecModel<VideoCard>>>> = const { RefCell::new(None) };
    static FAVORITES_MODEL: RefCell<Option<Rc<slint::VecModel<VideoCard>>>> = const { RefCell::new(None) };
    static HISTORY_MODEL: RefCell<Option<Rc<slint::VecModel<VideoCard>>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
enum ListKind {
    Feed,
    Search,
    Creator,
    Favorites,
    History,
}

fn image_present(url: &str) -> bool {
    if url.is_empty() {
        return false;
    }
    IMAGE_CACHE.with(|cache| cache.borrow().contains_key(url))
}

fn cached_image(url: &str) -> slint::Image {
    if url.is_empty() {
        return slint::Image::default();
    }
    IMAGE_CACHE.with(|cache| cache.borrow().get(url).cloned().unwrap_or_default())
}

fn cache_image(url: &str, image: slint::Image) {
    IMAGE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= IMAGE_CACHE_LIMIT {
            cache.clear();
        }
        cache.insert(url.to_string(), image);
    });
}

fn clear_image_cache() {
    IMAGE_CACHE.with(|cache| cache.borrow_mut().clear());
}

fn store_list_model(kind: ListKind, model: &Rc<slint::VecModel<VideoCard>>) {
    let stored = Some(model.clone());
    match kind {
        ListKind::Feed => FEED_MODEL.with(|slot| *slot.borrow_mut() = stored),
        ListKind::Search => SEARCH_MODEL.with(|slot| *slot.borrow_mut() = stored),
        ListKind::Creator => CREATOR_MODEL.with(|slot| *slot.borrow_mut() = stored),
        ListKind::Favorites => FAVORITES_MODEL.with(|slot| *slot.borrow_mut() = stored),
        ListKind::History => HISTORY_MODEL.with(|slot| *slot.borrow_mut() = stored),
    }
}

fn apply_card_image(
    slot: &RefCell<Option<Rc<slint::VecModel<VideoCard>>>>,
    index: usize,
    id: &str,
    image: slint::Image,
    thumb: bool,
) {
    let model = slot.borrow().clone();
    let Some(model) = model else {
        return;
    };
    let Some(mut row) = model.row_data(index) else {
        return;
    };
    if row.id.as_str() != id {
        return;
    }
    if thumb {
        row.thumb = image;
        row.has_thumb = true;
    } else {
        row.avatar = image;
        row.has_avatar = true;
    }
    model.set_row_data(index, row);
}

fn update_card_image(kind: ListKind, index: usize, id: &str, image: slint::Image, thumb: bool) {
    match kind {
        ListKind::Feed => FEED_MODEL.with(|slot| apply_card_image(slot, index, id, image, thumb)),
        ListKind::Search => {
            SEARCH_MODEL.with(|slot| apply_card_image(slot, index, id, image, thumb))
        }
        ListKind::Creator => {
            CREATOR_MODEL.with(|slot| apply_card_image(slot, index, id, image, thumb))
        }
        ListKind::Favorites => {
            FAVORITES_MODEL.with(|slot| apply_card_image(slot, index, id, image, thumb))
        }
        ListKind::History => {
            HISTORY_MODEL.with(|slot| apply_card_image(slot, index, id, image, thumb))
        }
    }
}

// ---------- Card models ----------

fn build_card(
    video: &core::Video,
    catalog: &[core::Game],
    state: &AppState,
    thumb: slint::Image,
    avatar: slint::Image,
    has_thumb: bool,
    has_avatar: bool,
) -> VideoCard {
    let mut game = video.game_name(catalog);
    if game.is_empty() {
        game = "No game".to_string();
    }
    let favorite = with_store(state, |store| store.is_favorite(&video.id), false);
    VideoCard {
        id: video.id.as_str().into(),
        title: video.display_title().into(),
        creator: video.username().into(),
        creator_id: video.user_id.as_str().into(),
        creator_avatar_url: video.avatar_url().into(),
        game: game.into(),
        duration: core::format_duration(video.duration).into(),
        likes: core::format_count(video.likes()).into(),
        comments: core::format_count(video.comments()).into(),
        date: core::format_date_short(&video.created_at).into(),
        web_url: video.share_url().into(),
        stream_url: video.stream_url().into(),
        favorite,
        has_thumb,
        has_avatar,
        thumb,
        avatar,
    }
}

fn schedule_image(
    ui: &AppWindow,
    image_pool: &ImagePool,
    index: usize,
    id: String,
    url: String,
    thumb: bool,
    kind: ListKind,
    generation: Arc<AtomicU64>,
    expected: u64,
) {
    if url.is_empty() || image_present(&url) {
        return;
    }
    let weak = ui.as_weak();
    let fetch_url = url.clone();
    let (max_width, max_height) = if thumb { (420, 320) } else { (120, 120) };
    image_pool.spawn(Box::new(move || {
        let Ok(bytes) = core::http_get_bytes(&fetch_url) else {
            return;
        };
        let Some((width, height, pixels)) = decode_image(&bytes, max_width, max_height) else {
            return;
        };
        let _ = slint::invoke_from_event_loop(move || {
            if generation.load(Ordering::Relaxed) != expected {
                return;
            }
            let Some(_ui) = weak.upgrade() else {
                return;
            };
            let image = slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
                &pixels, width, height,
            ));
            cache_image(&url, image.clone());
            update_card_image(kind, index, &id, image, thumb);
        });
    }));
}

fn build_model(
    ui: &AppWindow,
    state: &Arc<AppState>,
    videos: &[core::Video],
    kind: ListKind,
    generation: &Arc<AtomicU64>,
    expected: u64,
) -> Rc<slint::VecModel<VideoCard>> {
    let catalog = state
        .catalog
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let want_thumbnails = state.show_thumbnails.load(Ordering::Relaxed);
    let want_avatars = state.show_avatars.load(Ordering::Relaxed);
    {
        let mut seen = state
            .seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for video in videos {
            seen.insert(video.id.clone(), video.clone());
        }
    }
    let mut cards: Vec<VideoCard> = Vec::with_capacity(videos.len());
    for video in videos {
        let thumb_url = video.thumbnail_url();
        let avatar_url = video.avatar_url();
        let thumb = if want_thumbnails {
            cached_image(&thumb_url)
        } else {
            slint::Image::default()
        };
        let avatar = if want_avatars {
            cached_image(&avatar_url)
        } else {
            slint::Image::default()
        };
        let has_thumb = want_thumbnails && image_present(&thumb_url);
        let has_avatar = want_avatars && image_present(&avatar_url);
        cards.push(build_card(
            video,
            &catalog,
            state,
            thumb,
            avatar,
            has_thumb,
            has_avatar,
        ));
    }
    let model = Rc::new(slint::VecModel::from(cards));
    store_list_model(kind, &model);
    for (index, video) in videos.iter().enumerate() {
        if want_thumbnails {
            schedule_image(
                ui,
                &state.image_pool,
                index,
                video.id.clone(),
                video.thumbnail_url(),
                true,
                kind,
                generation.clone(),
                expected,
            );
        }
        if want_avatars {
            schedule_image(
                ui,
                &state.image_pool,
                index,
                video.id.clone(),
                video.avatar_url(),
                false,
                kind,
                generation.clone(),
                expected,
            );
        }
    }
    model
}

fn set_games_model(ui: &AppWindow, names: &[String]) {
    let items: Vec<slint::SharedString> = names
        .iter()
        .map(|name| slint::SharedString::from(name.as_str()))
        .collect();
    ui.set_games(slint::ModelRc::new(slint::VecModel::from(items)));
}

// ---------- View refreshers ----------

fn refresh_recent_searches(ui: &AppWindow, state: &Arc<AppState>) {
    let searches = with_store(state, |store| store.recent_searches(), Vec::new());
    let items: Vec<slint::SharedString> = searches
        .iter()
        .map(|term| slint::SharedString::from(term.as_str()))
        .collect();
    ui.set_recent_searches(slint::ModelRc::new(slint::VecModel::from(items)));
}

fn refresh_games_view(ui: &AppWindow, state: &Arc<AppState>) {
    let query = ui.get_query().to_string();
    let games = state
        .games
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let (page, total) = core::search_games(&games, &query, core::MAX_SEARCH_RESULTS);
    set_games_model(ui, &page);
    ui.set_match_count(total as i32);
    ui.set_showing_count(page.len() as i32);
}

fn rebuild_feed(ui: &AppWindow, state: &Arc<AppState>) {
    let videos = state
        .videos
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if videos.is_empty() && ui.get_feed_loading() {
        return;
    }
    let catalog = state
        .catalog
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let sort = *state
        .feed_sort
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let game = state
        .feed_game
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let filter = if game.is_empty() {
        None
    } else {
        Some(game.as_str())
    };
    let filtered = core::filter_videos(&videos, &catalog, "", filter, sort);
    let limit = state.feed_limit.load(Ordering::Relaxed);
    let shown: Vec<core::Video> = filtered.iter().take(limit).cloned().collect();
    let expected = state.feed_gen.fetch_add(1, Ordering::Relaxed) + 1;
    let model = build_model(ui, state, &shown, ListKind::Feed, &state.feed_gen, expected);
    ui.set_feed(slint::ModelRc::new(model));
    ui.set_feed_total(filtered.len() as i32);
    ui.set_feed_loading(false);
    ui.set_feed_error(slint::SharedString::from(""));
    let label = if filtered.is_empty() {
        "No clips match this filter".to_string()
    } else if shown.len() < filtered.len() {
        format!(
            "Showing {} of {} clips{}",
            core::format_count(shown.len() as u64),
            core::format_count(filtered.len() as u64),
            if game.is_empty() {
                String::new()
            } else {
                format!(" in {game}")
            }
        )
    } else {
        format!(
            "{} clips{}",
            core::format_count(filtered.len() as u64),
            if game.is_empty() {
                String::new()
            } else {
                format!(" in {game}")
            }
        )
    };
    ui.set_feed_count_label(label.into());
}

fn run_search(ui: &AppWindow, state: &Arc<AppState>) {
    let mode = *state
        .search_mode
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match mode {
        core::SearchScope::Games => {
            let query = ui.get_query().to_string();
            let games = state
                .games
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            let (page, total) = core::search_games(&games, &query, core::MAX_SEARCH_RESULTS);
            set_games_model(ui, &page);
            ui.set_match_count(total as i32);
            ui.set_showing_count(page.len() as i32);
            let label = if total > page.len() {
                format!(
                    "Showing {} of {} games",
                    core::format_count(page.len() as u64),
                    core::format_count(total as u64)
                )
            } else {
                format!("{} games", core::format_count(total as u64))
            };
            ui.set_search_label(label.into());
        }
        core::SearchScope::Videos => {
            let query = ui.get_query().to_string();
            let videos = state
                .videos
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            let catalog = state
                .catalog
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            let filtered =
                core::filter_videos(&videos, &catalog, &query, None, core::VideoSort::Latest);
            let total = filtered.len();
            let shown: Vec<core::Video> = filtered.into_iter().take(SEARCH_PAGE).collect();
            let shown_count = shown.len();
            let expected = state.search_gen.fetch_add(1, Ordering::Relaxed) + 1;
            let model = build_model(ui, state, &shown, ListKind::Search, &state.search_gen, expected);
            ui.set_search_results(slint::ModelRc::new(model));
            ui.set_search_total(total as i32);
            let label = if query.trim().is_empty() {
                format!("{} public clips", core::format_count(total as u64))
            } else if total > shown_count {
                format!(
                    "Showing {} of {} clips",
                    core::format_count(shown_count as u64),
                    core::format_count(total as u64)
                )
            } else {
                format!("{} clips found", core::format_count(total as u64))
            };
            ui.set_search_label(label.into());
        }
    }
}

fn reload_library(ui: &AppWindow, state: &Arc<AppState>) {
    let (favorites, history) = with_store(
        state,
        |store| (store.favorites(), store.history()),
        (Vec::new(), Vec::new()),
    );
    let expected = state.library_gen.fetch_add(1, Ordering::Relaxed) + 1;
    let favorites_model =
        build_model(ui, state, &favorites, ListKind::Favorites, &state.library_gen, expected);
    let history_model =
        build_model(ui, state, &history, ListKind::History, &state.library_gen, expected);
    ui.set_favorites(slint::ModelRc::new(favorites_model));
    ui.set_history(slint::ModelRc::new(history_model));
}

fn render_creator(ui: &AppWindow, state: &Arc<AppState>, videos: &[core::Video]) {
    let expected = state.creator_gen.load(Ordering::Relaxed);
    let model = build_model(ui, state, videos, ListKind::Creator, &state.creator_gen, expected);
    ui.set_creator_videos(slint::ModelRc::new(model));
    let label = if videos.is_empty() {
        "No public clips".to_string()
    } else {
        format!("{} public clips on segra.tv", core::format_count(videos.len() as u64))
    };
    ui.set_creator_count_label(label.into());
}

fn refresh_data_views(ui: &AppWindow, state: &Arc<AppState>) {
    let videos_ready = !state
        .videos
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_empty();
    if videos_ready {
        rebuild_feed(ui, state);
        run_search(ui, state);
    }
    reload_library(ui, state);
    if ui.get_view_creator() {
        let videos = state
            .creator_videos
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        render_creator(ui, state, &videos);
    }
}

// ---------- Network loaders ----------

fn load_videos(ui: &AppWindow, state: &Arc<AppState>) {
    ui.set_feed_loading(true);
    ui.set_feed_error(slint::SharedString::from(""));
    let weak = ui.as_weak();
    let state = state.clone();
    thread::spawn(move || {
        let result = core::fetch_videos();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(videos) => {
                    *state
                        .videos
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = videos;
                    rebuild_feed(&ui, &state);
                    run_search(&ui, &state);
                }
                Err(error) => {
                    let has_old = !state
                        .videos
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .is_empty();
                    ui.set_feed_loading(false);
                    if !has_old {
                        ui.set_feed_error(error.into());
                    }
                }
            }
        });
    });
}

fn load_games(ui: &AppWindow, state: &Arc<AppState>) {
    ui.set_games_loading(true);
    ui.set_games_error(slint::SharedString::from(""));
    let weak = ui.as_weak();
    let state = state.clone();
    thread::spawn(move || {
        let result = core::fetch_games_catalog();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            ui.set_games_loading(false);
            match result {
                Ok(catalog) => {
                    let names: Vec<String> = catalog
                        .iter()
                        .map(|game| game.name.clone())
                        .collect();
                    ui.set_total_games_label(
                        format!("{}", core::format_count(names.len() as u64)).into(),
                    );
                    *state
                        .games
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = names;
                    *state
                        .catalog
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = catalog;
                    refresh_games_view(&ui, &state);
                    let videos_ready = !state
                        .videos
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .is_empty();
                    if videos_ready {
                        rebuild_feed(&ui, &state);
                        run_search(&ui, &state);
                    }
                }
                Err(error) => {
                    ui.set_games_error(error.into());
                }
            }
        });
    });
}

fn load_release(ui: &AppWindow, state: &Arc<AppState>) {
    ui.set_release_loading(true);
    ui.set_release_error(slint::SharedString::from(""));
    let weak = ui.as_weak();
    let _ = state;
    thread::spawn(move || {
        let result = core::fetch_release();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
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
            let Some(ui) = weak.upgrade() else {
                return;
            };
            if let Ok(stats) = result {
                ui.set_stars(core::format_count(stats.stars).into());
                ui.set_forks(core::format_count(stats.forks).into());
            }
        });
    });
}

fn refresh_all(ui: &AppWindow, state: &Arc<AppState>) {
    load_games(ui, state);
    load_videos(ui, state);
    load_release(ui, state);
    load_repo(ui);
}

// ---------- Local store ----------

fn init_store(state: &Arc<AppState>) {
    #[cfg(target_os = "android")]
    let dir = android_files_dir().unwrap_or_default();
    #[cfg(not(target_os = "android"))]
    let dir = std::env::temp_dir().to_string_lossy().to_string();
    if dir.is_empty() {
        return;
    }
    let path = format!("{dir}/sagra.db");
    match core::Store::open(&path) {
        Ok(store) => {
            let thumbnails = store
                .get_setting("show_thumbnails")
                .map(|value| value != "0")
                .unwrap_or(true);
            let avatars = store
                .get_setting("show_avatars")
                .map(|value| value != "0")
                .unwrap_or(true);
            state.show_thumbnails.store(thumbnails, Ordering::Relaxed);
            state.show_avatars.store(avatars, Ordering::Relaxed);
            *state
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(store);
        }
        Err(error) => eprintln!("Local storage is not available: {error}"),
    }
}

fn open_creator(
    ui: &AppWindow,
    state: &Arc<AppState>,
    user_id: &str,
    name: &str,
    avatar_url: &str,
) {
    let expected = state.creator_gen.fetch_add(1, Ordering::Relaxed) + 1;
    ui.set_view_creator(true);
    ui.set_creator_name(name.into());
    ui.set_creator_loading(true);
    ui.set_creator_error(slint::SharedString::from(""));
    ui.set_creator_videos(slint::ModelRc::new(slint::VecModel::from(Vec::<VideoCard>::new())));
    ui.set_creator_count_label(slint::SharedString::from("Loading..."));
    *state
        .creator_videos
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Vec::new();

    // Creator avatar
    let avatar = cached_image(avatar_url);
    let has_avatar = !avatar_url.is_empty() && image_present(avatar_url);
    ui.set_creator_avatar(avatar);
    ui.set_creator_has_avatar(has_avatar);
    if !avatar_url.is_empty() && !has_avatar {
        let weak = ui.as_weak();
        let generation = state.creator_gen.clone();
        let url = avatar_url.to_string();
        let fetch_url = url.clone();
        state.image_pool.spawn(Box::new(move || {
            let Ok(bytes) = core::http_get_bytes(&fetch_url) else {
                return;
            };
            let Some((width, height, pixels)) = decode_image(&bytes, 120, 120) else {
                return;
            };
            let _ = slint::invoke_from_event_loop(move || {
                if generation.load(Ordering::Relaxed) != expected {
                    return;
                }
                let Some(ui) = weak.upgrade() else {
                    return;
                };
                let image = slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
                    &pixels, width, height,
                ));
                cache_image(&url, image.clone());
                ui.set_creator_avatar(image);
                ui.set_creator_has_avatar(true);
            });
        }));
    }

    let weak = ui.as_weak();
    let state = state.clone();
    let user_id = user_id.to_string();
    thread::spawn(move || {
        let result = core::fetch_user_videos(&user_id);
        let _ = slint::invoke_from_event_loop(move || {
            if state.creator_gen.load(Ordering::Relaxed) != expected {
                return;
            }
            let Some(ui) = weak.upgrade() else {
                return;
            };
            ui.set_creator_loading(false);
            match result {
                Ok(videos) => {
                    *state
                        .creator_videos
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                        videos.clone();
                    render_creator(&ui, &state, &videos);
                }
                Err(error) => {
                    ui.set_creator_error(error.into());
                    ui.set_creator_count_label(slint::SharedString::from("Could not load clips"));
                }
            }
        });
    });
}

// ---------- App entry ----------

fn run_ui() -> Result<(), slint::PlatformError> {
    let state = Arc::new(AppState::new());
    init_store(&state);

    let ui = AppWindow::new()?;
    ui.set_show_thumbnails(state.show_thumbnails.load(Ordering::Relaxed));
    ui.set_show_avatars(state.show_avatars.load(Ordering::Relaxed));
    ui.set_feed_game(slint::SharedString::from(""));
    refresh_recent_searches(&ui, &state);
    reload_library(&ui, &state);

    // Refresh and navigation
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_refresh(move || {
            if let Some(ui) = weak.upgrade() {
                refresh_all(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_tab_changed(move |tab| {
            if let Some(ui) = weak.upgrade() {
                if tab == 1 {
                    refresh_recent_searches(&ui, &state);
                    run_search(&ui, &state);
                } else if tab == 2 {
                    reload_library(&ui, &state);
                }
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

    // Feed controls
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_set_feed_sort(move |sort| {
            let chosen = match sort {
                1 => core::VideoSort::Popular,
                2 => core::VideoSort::Oldest,
                _ => core::VideoSort::Latest,
            };
            *state
                .feed_sort
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = chosen;
            state.feed_limit.store(FEED_PAGE, Ordering::Relaxed);
            if let Some(ui) = weak.upgrade() {
                ui.set_feed_sort(sort);
                rebuild_feed(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_load_more_feed(move || {
            state.feed_limit.fetch_add(FEED_PAGE, Ordering::Relaxed);
            if let Some(ui) = weak.upgrade() {
                rebuild_feed(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_clear_game_filter(move || {
            *state
                .feed_game
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = String::new();
            state.feed_limit.store(FEED_PAGE, Ordering::Relaxed);
            if let Some(ui) = weak.upgrade() {
                ui.set_feed_game(slint::SharedString::from(""));
                rebuild_feed(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_open_game(move |name| {
            let name = name.to_string();
            if let Some(ui) = weak.upgrade() {
                *state
                    .feed_game
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = name.clone();
                state.feed_limit.store(FEED_PAGE, Ordering::Relaxed);
                ui.set_feed_game(name.into());
                ui.set_tab(0);
                rebuild_feed(&ui, &state);
            }
        });
    }

    // Video actions
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_open_video(move |stream_url, title, id| {
            let url = stream_url.to_string();
            if !url.starts_with("https://cdn.segra.tv/videos/") || !url.ends_with(".mp4") {
                return;
            }
            let id = id.to_string();
            let video = state
                .seen
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&id)
                .cloned();
            if let Some(video) = video {
                with_store(
                    &state,
                    |store| {
                        let _ = store.record_watch(&video);
                    },
                    (),
                );
                if let Some(ui) = weak.upgrade() {
                    reload_library(&ui, &state);
                }
            }
            play_video(&url, &title);
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_toggle_favorite(move |id| {
            let id = id.to_string();
            let video = state
                .seen
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&id)
                .cloned();
            with_store(
                &state,
                |store| {
                    if store.is_favorite(&id) {
                        let _ = store.remove_favorite(&id);
                    } else if let Some(video) = &video {
                        let _ = store.save_favorite(video);
                    }
                },
                (),
            );
            if let Some(ui) = weak.upgrade() {
                refresh_data_views(&ui, &state);
            }
        });
    }
    {
        ui.on_share_video(move |web_url, title| {
            share_text(&format!("{} — {}", title, web_url));
        });
    }
    {
        ui.on_copy_video(move |web_url| {
            copy_text(&web_url);
        });
    }

    // Creator
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_open_creator(move |user_id, name, avatar_url| {
            if let Some(ui) = weak.upgrade() {
                open_creator(&ui, &state, &user_id, &name, &avatar_url);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_close_creator(move || {
            state.creator_gen.fetch_add(1, Ordering::Relaxed);
            if let Some(ui) = weak.upgrade() {
                ui.set_view_creator(false);
            }
        });
    }

    // Search and discover
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_search_changed(move |_query| {
            if let Some(ui) = weak.upgrade() {
                run_search(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_search_submitted(move |query| {
            let query = query.to_string();
            let mode = *state
                .search_mode
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if mode == core::SearchScope::Videos && !query.trim().is_empty() {
                with_store(
                    &state,
                    |store| {
                        let _ = store.add_search(&query);
                    },
                    (),
                );
                if let Some(ui) = weak.upgrade() {
                    refresh_recent_searches(&ui, &state);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_set_search_mode(move |mode| {
            let scope = if mode == 1 {
                core::SearchScope::Games
            } else {
                core::SearchScope::Videos
            };
            *state
                .search_mode
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = scope;
            if let Some(ui) = weak.upgrade() {
                ui.set_search_mode(mode);
                run_search(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_use_search(move |term| {
            if let Some(ui) = weak.upgrade() {
                ui.set_query(term);
                run_search(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_clear_searches(move || {
            with_store(
                &state,
                |store| {
                    let _ = store.clear_searches();
                },
                (),
            );
            if let Some(ui) = weak.upgrade() {
                refresh_recent_searches(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_clear_history(move || {
            with_store(
                &state,
                |store| {
                    let _ = store.clear_history();
                },
                (),
            );
            if let Some(ui) = weak.upgrade() {
                reload_library(&ui, &state);
            }
        });
    }

    // Settings
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_toggle_thumbnails(move |enabled| {
            state.show_thumbnails.store(enabled, Ordering::Relaxed);
            save_setting(&state, "show_thumbnails", if enabled { "1" } else { "0" });
            if let Some(ui) = weak.upgrade() {
                ui.set_show_thumbnails(enabled);
                refresh_data_views(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_toggle_avatars(move |enabled| {
            state.show_avatars.store(enabled, Ordering::Relaxed);
            save_setting(&state, "show_avatars", if enabled { "1" } else { "0" });
            if let Some(ui) = weak.upgrade() {
                ui.set_show_avatars(enabled);
                refresh_data_views(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = state.clone();
        ui.on_clear_image_cache(move || {
            clear_image_cache();
            if let Some(ui) = weak.upgrade() {
                refresh_data_views(&ui, &state);
            }
        });
    }

    refresh_all(&ui, &state);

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
        eprintln!("Sagra.tv stopped with an error: {error}");
    }
}
