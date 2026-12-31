mod auth;
mod avatars;
mod catalog;
mod chat;
mod discovery;
mod instance;
mod patcher;
mod runner;
mod session;
mod tray;
mod ui;
mod updates;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, TextureHandle};
use std::{
    process::Child,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
const BG: Color32 = Color32::from_rgb(20, 22, 28);
const PANEL: Color32 = Color32::from_rgb(32, 35, 43);
const MUTED: Color32 = Color32::from_rgb(153, 159, 172);
const BLUE: Color32 = Color32::from_rgb(0, 120, 240);

enum Completed {
    Login(Result<auth::Account, String>),
    Probe(Result<(), String>),
    Authorization(Result<(), String>),
    Logout(Result<(), String>),
    Launch(Result<(runner::Game, Child), String>),
    Picked(discovery::Pick, Result<Option<std::path::PathBuf>, String>),
    Discovered(discovery::Found),
    Uninstall(runner::Game, Result<(), String>),
}
struct ActivePatch {
    game: runner::Game,
    result: Receiver<Result<(), String>>,
    progress: Receiver<patcher::Progress>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    can_cancel: bool,
    cancelling: bool,
    message: String,
    completed: u64,
    total: u64,
    bytes_done: u64,
    bytes_total: u64,
    last_bytes: u64,
    last_sample: Instant,
    speed_bps: f64,
}
impl ActivePatch {
    fn fraction(&self) -> Option<f32> {
        if self.bytes_total > 0 {
            Some((self.bytes_done as f64 / self.bytes_total as f64).clamp(0.0, 1.0) as f32)
        } else if self.total > 0 {
            Some((self.completed as f64 / self.total as f64).clamp(0.0, 1.0) as f32)
        } else {
            None
        }
    }
    fn detail_line(&self) -> String {
        if self.cancelling {
            return "Cancelling…".into();
        }
        if self.bytes_total > 0 {
            let done = ui::format_bytes(self.bytes_done);
            let total = ui::format_bytes(self.bytes_total);
            if self.speed_bps >= 1024.0 {
                format!(
                    "Downloading · {done} / {total} · {}/s",
                    ui::format_bytes(self.speed_bps as u64)
                )
            } else {
                format!("Downloading · {done} / {total}")
            }
        } else {
            self.message.clone()
        }
    }
}
struct Artwork {
    bnet: TextureHandle,
    bnet_wordmark: TextureHandle,
    hero: TextureHandle,
    starcraft: TextureHandle,
    heroes: TextureHandle,

    game_icons: Vec<TextureHandle>,
    game_covers: Vec<TextureHandle>,
    logo: TextureHandle,
    cards: [TextureHandle; 3],
}
fn texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let mut img = image::load_from_memory(bytes).expect("bundled artwork");
    let limit = ctx.input(|i| i.max_texture_side).min(2048) as u32;
    if img.width() > limit || img.height() > limit {
        img = img.thumbnail(limit, limit);
    }
    let img = img.to_rgba8();
    ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            &img,
        ),
        egui::TextureOptions::LINEAR,
    )
}
struct Launcher {
    instance: instance::Instance,
    game: runner::Game,
    discovered: Option<discovery::Found>,
    settings_message: Option<String>,
    art: Artwork,
    children: Vec<(runner::Game, Child, Instant)>,
    tray: tray::Controller,
    close_to_tray: bool,
    close_choice_remembered: bool,
    remember_close_choice: bool,
    close_prompt: bool,
    sidebar_open: bool,
    auto_chat: bool,
    chat_paused: bool,
    next_chat_connect: Instant,
    force_quit: bool,
    browser_job: Option<Receiver<Result<(), String>>>,
    chat: chat::State,
    avatars: avatars::Cache,
    profiles: Vec<runner::Game>,
    existing_game: bool,
    next_process_check: Instant,
    pending: Option<Receiver<Completed>>,
    session_check: Option<(String, Receiver<Result<Option<auth::Account>, String>>)>,
    status: String,
    version_check: Option<Receiver<(String, Result<updates::Status, String>)>>,
    version_status: Option<updates::Status>,
    version_error: Option<String>,
    version_key: String,
    update_requested: Option<String>,
    active_patch: Option<ActivePatch>,
    patch_retry_at: Instant,
    next_version_check: Instant,
    settings: bool,
    app_settings: bool,
    diagnostics: bool,
    uninstall_prompt: Option<runner::Game>,
    log: String,
    signed_in_this_session: bool,
    session_verified: bool,
    login_via_chat: bool,
    next_session_check: Instant,
    session_note: String,
    account: Option<auth::Account>,
    library: bool,
    tab: usize,
    library_filter: usize,
    library_search: String,
    contact_search: String,
    build_label: Option<String>,
}
impl Launcher {
    fn new(
        cc: &eframe::CreationContext<'_>,
        profile: Option<runner::Game>,
        mut instance: instance::Instance,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        instance.attach(ctx.clone());
        let mut style = egui::Style::default();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = PANEL;
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(43, 46, 55);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 63, 76);
        style.visuals.selection.bg_fill = BLUE;
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(14.0, 10.0);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.interact_size.y = 32.0;
        style.spacing.combo_width = 190.0;
        style.visuals.window_corner_radius = egui::CornerRadius::same(8);
        style.visuals.menu_corner_radius = egui::CornerRadius::same(6);
        style.visuals.window_stroke = egui::Stroke::new(1.0, Color32::from_rgb(58, 63, 76));
        style.visuals.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.0, Color32::from_rgb(58, 63, 76));
        style.visuals.popup_shadow = egui::epaint::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };

        ctx.set_global_style(style);
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
        ui::setup(ctx);
        let mut game: runner::Game = profile.unwrap_or_else(|| {
            cc.storage
                .and_then(|s| s.get_string("game"))
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        });
        // Recover a configured local profile when an older GUI save has empty paths.
        if let Ok(bytes) =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/launcher.local.json"))
        {
            if let Ok(local) = serde_json::from_slice::<runner::Game>(&bytes) {
                if local.product_code == game.product_code {
                    if game.executable.is_empty()
                        && std::path::Path::new(&local.executable).is_file()
                    {
                        game.executable = local.executable.clone();
                        game.install_dir = local.install_dir.clone();
                    }
                    if game.prefix.is_empty()
                        && std::path::Path::new(&local.prefix)
                            .join("system.reg")
                            .is_file()
                    {
                        game.prefix = local.prefix.clone();
                        if game.proton.is_empty() {
                            game.proton = local.proton.clone();
                            game.umu = local.umu.clone();
                        }
                    }
                }
            }
        }
        let saved = cc
            .storage
            .and_then(|s| s.get_string("games"))
            .and_then(|s| serde_json::from_str::<Vec<runner::Game>>(&s).ok())
            .unwrap_or_default();
        let mut profiles = catalog::profiles(&game, saved);
        if let Ok(bytes) =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/launcher.local.json"))
        {
            if let Ok(local) = serde_json::from_slice::<runner::Game>(&bytes) {
                for profile in &mut profiles {
                    if profile.product_code == local.product_code
                        && !std::path::Path::new(&profile.executable).is_file()
                        && std::path::Path::new(&local.executable).is_file()
                    {
                        profile.executable = local.executable.clone();
                        profile.install_dir = local.install_dir.clone();
                    }
                    if !std::path::Path::new(&profile.prefix)
                        .join("system.reg")
                        .is_file()
                        && std::path::Path::new(&local.prefix)
                            .join("system.reg")
                            .is_file()
                    {
                        profile.prefix = local.prefix.clone();
                        if profile.runtime_kind == "auto" && profile.proton.is_empty() {
                            profile.proton = local.proton.clone();
                            profile.umu = local.umu.clone();
                        }
                    }
                }
            }
        }

        if let Some(slot) = profiles
            .iter_mut()
            .find(|g| g.product_code == game.product_code)
        {
            if slot.executable.is_empty() {
                slot.executable = game.executable.clone();
                slot.install_dir = game.install_dir.clone();
            }
            if slot.prefix.is_empty() {
                slot.prefix = game.prefix.clone();
            }
            if slot.umu.is_empty() {
                slot.umu = game.umu.clone();
            }
            if slot.proton.is_empty() && slot.runtime_kind == "auto" {
                slot.proton = game.proton.clone();
            }
        }
        let selected = cc
            .storage
            .and_then(|s| s.get_string("selected-product"))
            .unwrap_or_else(|| game.product_code.clone());
        let game = profiles
            .iter()
            .find(|g| g.product_code == selected)
            .cloned()
            .unwrap_or(game);
        let build_label =
            runner::installed_build(&game).map(|b| b.trim_start_matches("Base").to_owned());
        let remembered = runner::remembered_account();
        let has_account = remembered.is_some();
        let mut app = Self {
            instance,
            build_label,
            discovered: None,
            settings_message: None,
            game,
            art: Artwork {
                bnet: texture(
                    ctx,
                    "battlenet-icon",
                    include_bytes!("../assets/battlenet-icon.png"),
                ),
                bnet_wordmark: texture(
                    ctx,
                    "battlenet-wordmark",
                    include_bytes!("../assets/battlenet-horizontal.png"),
                ),
                hero: texture(ctx, "hero", include_bytes!("../assets/hero.png")),
                starcraft: texture(
                    ctx,
                    "starcraft-remastered",
                    include_bytes!("../assets/starcraft-remastered.image"),
                ),
                heroes: texture(ctx, "heroes", include_bytes!("../assets/heroes.image")),
                logo: texture(ctx, "logo", include_bytes!("../assets/logo.png")),
                game_icons: ui::game_icons(ctx),
                game_covers: vec![
                    texture(ctx, "cover-S2", include_bytes!("../assets/game-art/S2.jpg")),
                    texture(ctx, "cover-S1", include_bytes!("../assets/game-art/S1.jpg")),
                    texture(
                        ctx,
                        "cover-Hero",
                        include_bytes!("../assets/game-art/Hero.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-Pro",
                        include_bytes!("../assets/game-art/Pro.jpg"),
                    ),
                    texture(ctx, "cover-W3", include_bytes!("../assets/game-art/W3.jpg")),
                    texture(
                        ctx,
                        "cover-W1R",
                        include_bytes!("../assets/game-art/W1R.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-W2R",
                        include_bytes!("../assets/game-art/W2R.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-WoW",
                        include_bytes!("../assets/game-art/WoW.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-WoWC",
                        include_bytes!("../assets/game-art/WoWC.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-WoWE",
                        include_bytes!("../assets/game-art/WoWE.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-WoWA",
                        include_bytes!("../assets/game-art/WoWA.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-WTCG",
                        include_bytes!("../assets/game-art/WTCG.jpg"),
                    ),
                    texture(ctx, "cover-D3", include_bytes!("../assets/game-art/D3.jpg")),
                    texture(
                        ctx,
                        "cover-Fen",
                        include_bytes!("../assets/game-art/Fen.jpg"),
                    ),
                    texture(
                        ctx,
                        "cover-OSI",
                        include_bytes!("../assets/game-art/OSI.jpg"),
                    ),
                ],
                cards: [
                    texture(ctx, "races", include_bytes!("../assets/races.png")),
                    texture(ctx, "coop", include_bytes!("../assets/coop.png")),
                    texture(
                        ctx,
                        "multiplayer",
                        include_bytes!("../assets/multiplayer.png"),
                    ),
                ],
            },
            children: Vec::new(),
            tray: tray::Controller::start(ctx.clone()),
            close_to_tray: cc
                .storage
                .and_then(|s| s.get_string("close-to-tray"))
                .map(|s| s == "true")
                .unwrap_or(true),
            sidebar_open: cc
                .storage
                .and_then(|s| s.get_string("sidebar-open"))
                .is_none_or(|s| s != "false"),
            auto_chat: cc
                .storage
                .and_then(|s| s.get_string("auto-chat"))
                .is_none_or(|s| s != "false"),
            chat_paused: false,
            next_chat_connect: Instant::now(),
            close_choice_remembered: cc
                .storage
                .and_then(|s| s.get_string("close-choice-remembered"))
                .is_some_and(|s| s == "true"),
            remember_close_choice: false,
            close_prompt: false,
            force_quit: false,
            browser_job: None,
            chat: chat::State::default(),
            avatars: avatars::Cache::default(),
            profiles,
            existing_game: false,
            next_process_check: Instant::now(),
            pending: None,
            session_check: None,
            status: String::new(),
            version_check: None,
            version_status: None,
            version_error: None,
            version_key: String::new(),
            update_requested: None,
            active_patch: None,
            patch_retry_at: Instant::now(),
            next_version_check: Instant::now(),
            settings: false,
            app_settings: false,
            diagnostics: false,
            uninstall_prompt: None,
            log: String::new(),
            signed_in_this_session: has_account,
            session_verified: false,
            login_via_chat: false,
            next_session_check: Instant::now() + Duration::from_secs(3),
            session_note: String::new(),
            account: remembered,
            library: has_account || std::env::args().any(|arg| arg == "--library"),
            tab: 0,
            library_filter: 0,
            library_search: String::new(),
            contact_search: String::new(),
        };
        if has_account {
            app.enter_library(ctx);
        }
        if cfg!(debug_assertions) {
            if std::env::args().any(|arg| arg.starts_with("--preview-")) {
                app.game.auto_update = false;
                for game in &mut app.profiles {
                    game.auto_update = false;
                }
            }
            if std::env::args().any(|arg| arg == "--preview-account-menu") {
                app.auto_chat = false;
                app.account = Some(auth::Account {
                    account_id: "12345".into(),
                    battle_tag: Some("PreviewAccount#1234".into()),
                });
                app.signed_in_this_session = true;
                app.select_game("W3");
            }
            if std::env::args().any(|arg| arg == "--preview-avatars") {
                app.auto_chat = false;
                app.game.install_dir = "/home/player/Games/StarCraft II".into();
                app.game.executable =
                    "/home/player/Games/StarCraft II/Support64/SC2Switcher_x64.exe".into();
                app.game.prefix = "/home/player/Games/battlenet".into();
                app.account = Some(auth::Account {
                    account_id: "12345".into(),
                    battle_tag: Some("Preview#1234".into()),
                });
                app.chat.connected = true;
                app.chat.status = "Connected to Battle.net chat".into();
                app.chat.friends_loaded = true;
                app.chat.avatars.insert((1, 12345), 324);
                for (index, avatar) in [37, 85, 145, 324].into_iter().enumerate() {
                    let id = chat::Entity {
                        high: 1,
                        low: index as u64 + 100,
                    };
                    app.chat.contacts.push(chat::Friend {
                        id,
                        name: format!("Preview friend {}", index + 1),
                    });
                    app.chat.avatars.insert((id.high, id.low), avatar);
                }
            }
            if std::env::args().any(|arg| arg == "--preview-paid-game") {
                app.select_game("W3");
            }
            if std::env::args().any(|arg| arg == "--preview-starcraft") {
                app.select_game("S1");
            }
            if std::env::args().any(|arg| arg == "--preview-collapsed") {
                app.sidebar_open = false;
            }
            if std::env::args().any(|arg| arg == "--preview-ultrawide") {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(3440.0, 1440.0)));
            }
            if std::env::args().any(|arg| arg == "--preview-small") {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(960.0, 700.0)));
            }
            if std::env::args().any(|arg| arg == "--preview-games") {
                app.tab = 1;
            }
            if std::env::args().any(|arg| arg == "--preview-shop") {
                app.tab = 2;
            }
            app.chat.open = std::env::args().any(|arg| arg == "--preview-chat");
            if std::env::args().any(|arg| arg == "--preview-history") {
                if let Some(peer) = app.chat.contacts.first().cloned() {
                    app.chat.selected = Some(peer.id);
                    app.chat.open = true;
                    app.chat.history.insert(
                        (peer.id.high, peer.id.low),
                        chat::HistoryState {
                            loaded: true,
                            continuation: 1,
                            ..Default::default()
                        },
                    );
                    for (index, (outgoing, content)) in [
                        (false, "Sample conversation history"),
                        (true, "Older messages appear in this conversation."),
                        (false, "Ready for another game?"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        app.chat.messages.push(chat::Message {
                            history_id: Some((100, index as u64, 1)),
                            peer: peer.id,
                            name: peer.name.clone(),
                            text: content.into(),
                            outgoing,
                        });
                    }
                }
            }
            app.settings = std::env::args().any(|arg| arg == "--preview-game-settings");
            app.app_settings = std::env::args().any(|arg| arg == "--preview-launcher-settings");
        }
        if std::env::args().any(|arg| arg == "--login") {
            app.login(ctx);
        }
        app
    }
    fn is_owned(&self, code: &str) -> bool {
        self.chat.owned_products.contains(code)
    }
    fn refresh_profiles(&mut self) {
        for profile in &mut self.profiles {
            if let Ok(product) = catalog::product(&profile.product_code) {
                if let Ok(root) = catalog::target_root(profile) {
                    if !std::path::Path::new(&profile.executable).is_file() {
                        if let Some(exe) = discovery::resolve(&root, product.executable) {
                            if exe.is_file() {
                                profile.executable = exe.to_string_lossy().into();
                            }
                        }
                    }
                }
            }
        }
        if let Ok(product) = catalog::product(&self.game.product_code) {
            if let Ok(root) = catalog::target_root(&self.game) {
                if !std::path::Path::new(&self.game.executable).is_file() {
                    if let Some(exe) = discovery::resolve(&root, product.executable) {
                        if exe.is_file() {
                            self.game.executable = exe.to_string_lossy().into();
                        }
                    }
                }
            }
        }
        if let Some(current) = self
            .profiles
            .iter_mut()
            .find(|g| g.product_code == self.game.product_code)
        {
            *current = self.game.clone();
        }
        self.existing_game = runner::game_running(&self.game);
        self.build_label =
            runner::installed_build(&self.game).map(|s| s.trim_start_matches("Base").into());
    }
    fn cancel_connection(&mut self) {
        self.chat_paused = true;
        self.login_via_chat = false;
        if self.chat.connected {
            self.chat.disconnect();
        } else {
            // A cancelled reconnect should preserve the current user's local chat history.
            self.chat.connection.take();
            self.chat.refresh = chat::Refresh::default();
            self.chat.authorizing = false;
            self.chat.status = "Sign-in cancelled.".into();
        }
        self.status = "Disconnected. Press F5 to reconnect.".into();
    }
    fn refresh_all(&mut self, ctx: &egui::Context) {
        if self.chat.refresh.started.is_some() {
            return;
        }
        self.refresh_profiles();
        self.version_status = None;
        self.version_error = None;
        self.version_key.clear();
        self.update_requested = None;
        self.patch_retry_at = Instant::now();
        self.next_version_check = Instant::now();
        self.check_updates();
        if self.settings && self.pending.is_none() {
            self.discover();
        }
        if self.session_check.is_some() {
            self.status = "Checking saved sign-in…".into();
            return;
        }
        if self.chat.connected {
            if self.chat.connection.as_ref().is_some_and(|connection|
                connection.commands.send(chat::Command::RefreshAccount).is_ok())
            {
                self.chat.refresh.begin();
                self.status = "Refreshing account and library…".into();
            } else {
                self.status = "Connection closed. Press F5 to reconnect.".into();
            }
        } else if self.account.is_none() {
            self.status = "Local games scanned. Sign in to sync your library.".into();
        } else if self.login_via_chat || self.chat.connection.is_some() {
            self.status = if self.chat.authorizing {
                "Complete sign-in in the Battle.net window.".into()
            } else {
                "Connecting to Battle.net…".into()
            };
            self.chat.refresh.begin();
        } else if self.pending.is_some() {
            self.status = "Local games scanned. Finish the current task before syncing.".into();
        } else if self.game.region == "CN" {
            self.login(ctx);
        } else if let Some(account) = self.account.clone() {
            self.chat.error = false;
            self.chat_paused = false;
            self.next_chat_connect = Instant::now() + Duration::from_secs(30);
            self.chat.status = "Connecting…".into();
            self.chat.connection = Some(chat::Connection::start(
                self.game.region.clone(), account, ctx.clone(),
            ));
            self.session_note.clear();
            self.chat.refresh.begin();
            self.status = "Connecting to refresh account and library…".into();
        }
        ctx.request_repaint();
    }
    fn patching_selected(&self) -> bool {
        self.active_patch
            .as_ref()
            .is_some_and(|p| p.game.product_code == self.game.product_code)
    }
    fn cancel_patch(&mut self) {
        if let Some(patch) = &mut self.active_patch {
            if patch.can_cancel {
                patch
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                patch.cancelling = true;
            }
        }
    }
    fn selected_running(&self) -> bool {
        self.existing_game
            || self
                .children
                .iter()
                .any(|(game, _, _)| game.product_code == self.game.product_code)
    }
    fn select_game(&mut self, code: &str) {
        if let Some(current) = self
            .profiles
            .iter_mut()
            .find(|g| g.product_code == self.game.product_code)
        {
            *current = self.game.clone();
        }
        let Some(game) = self
            .profiles
            .iter()
            .find(|g| g.product_code == code)
            .cloned()
        else {
            return;
        };
        self.game = game;
        self.discovered = None;
        self.settings_message = None;
        if self.diagnostics {
            self.log = runner::read_log(&self.game).unwrap_or_else(|e| e.to_string());
        }
        self.status.clear();
        self.version_status = None;
        self.version_error = None;
        self.version_key.clear();
        self.next_version_check = Instant::now();
        self.next_process_check = Instant::now();
        self.update_requested = None;
        self.existing_game = runner::game_running(&self.game);
        self.build_label =
            runner::installed_build(&self.game).map(|s| s.trim_start_matches("Base").into());
    }
    fn job(&mut self, work: impl FnOnce() -> Completed + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
    }
    fn enter_library(&mut self, ctx: &egui::Context) {
        self.library = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1440.0, 940.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            960.0, 700.0,
        )));
    }
    fn enter_login(&mut self, ctx: &egui::Context) {
        self.library = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
            420.0, 700.0,
        )));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(460.0, 760.0)));
    }
    fn choose_path(&mut self, kind: discovery::Pick) {
        if self.pending.is_some()
            || self.login_via_chat
            || self.session_check.is_some()
            || self.selected_running()
            || self.patching_selected()
        {
            return;
        }
        let current = match kind {
            discovery::Pick::GameFolder => self.game.install_dir.clone(),
            discovery::Pick::GameExe => self.game.executable.clone(),
            discovery::Pick::Wine => self.game.runtime.clone(),
            discovery::Pick::Prefix => self.game.prefix.clone(),
            discovery::Pick::Proton => self.game.proton.clone(),
            discovery::Pick::Umu => self.game.umu.clone(),
        };
        self.job(move || Completed::Picked(kind, discovery::pick(kind, &current)));
    }
    fn discover(&mut self) {
        if self.pending.is_none() {
            let game = self.game.clone();
            self.settings_message =
                Some("Looking for installations and Wine/Proton runners…".into());
            self.job(move || Completed::Discovered(discovery::scan(&game)));
        }
    }
    fn start_update(&mut self) {
        self.start_patch(false);
    }
    fn start_uninstall(&mut self, game: runner::Game) {
        if self.pending.is_some()
            || self
                .active_patch
                .as_ref()
                .is_some_and(|p| p.game.product_code == game.product_code)
            || runner::game_running(&game)
        {
            return;
        }
        self.uninstall_prompt = None;
        self.status = format!("Uninstalling {}…", game.name);
        self.job(move || {
            let result = patcher::uninstall(&game);
            Completed::Uninstall(game, result)
        });
    }
    fn start_patch(&mut self, repair: bool) {
        if self.active_patch.is_some() || self.selected_running() || self.existing_game {
            return;
        }
        if let Some(status) = &self.version_status {
            self.update_requested = Some(format!(
                "{}|{}|{}",
                self.game.executable, self.game.region, status.latest.build
            ));
        }
        let game = self.game.clone();
        let initial_message = if runner::install_root(&game).is_err() {
            format!("Preparing {} installation…", game.name)
        } else if repair {
            format!("Preparing {} scan & repair…", game.name)
        } else {
            format!("Preparing {} update…", game.name)
        };
        let (ptx, prx) = mpsc::channel();
        let (rtx, rrx) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let worker_game = game.clone();
        std::thread::spawn(move || {
            let outcome = if repair {
                patcher::repair(&worker_game, worker_cancel, |progress| {
                    let _ = ptx.send(progress);
                })
            } else {
                patcher::run(
                    &worker_game,
                    worker_cancel,
                    |progress| {
                        let _ = ptx.send(progress);
                    },
                    false,
                )
            }
            .map(|_| ());
            let _ = rtx.send(outcome);
        });
        self.status.clear();
        self.active_patch = Some(ActivePatch {
            game,
            result: rrx,
            progress: prx,
            cancel,
            can_cancel: true,
            cancelling: false,
            message: initial_message,
            completed: 0,
            total: 0,
            bytes_done: 0,
            bytes_total: 0,
            last_bytes: 0,
            last_sample: Instant::now(),
            speed_bps: 0.0,
        });
    }
    fn check_updates(&mut self) {
        if self.version_check.is_some() || runner::install_root(&self.game).is_err() {
            return;
        }
        let game = self.game.clone();
        let key = updates::installation_key(&game);
        let (tx, rx) = mpsc::channel();
        self.version_check = Some(rx);
        self.next_version_check = Instant::now() + Duration::from_secs(30 * 60);
        std::thread::spawn(move || {
            let _ = tx.send((key, updates::check(&game)));
        });
    }
    fn minimize_launcher(&mut self, ctx: &egui::Context) {
        self.close_prompt = false;
        if self.tray.available() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }
    fn quit_launcher(&mut self, ctx: &egui::Context) {
        self.close_prompt = false;
        self.cancel_patch();
        self.force_quit = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    fn apply_session_result(&mut self, result: Result<Option<auth::Account>, String>) {
        // Website cookies do not determine validity of the native chat account.
        // The website flow is only the fallback for the unsupported CN service.
        if self.game.region != "CN" {
            return;
        }
        match result {
            Ok(Some(account))
                if self
                    .account
                    .as_ref()
                    .is_some_and(|old| old.account_id == account.account_id) =>
            {
                self.account = Some(account);
                self.session_verified = true;
                self.signed_in_this_session = true;
                self.session_note.clear();
            }
            Ok(_) => {
                self.session_verified = false;
                self.signed_in_this_session = false;
                self.chat.disconnect();
                self.session_note = "Session expired. Sign in again to reconnect.".into();
                self.status = self.session_note.clone();
            }
            Err(_) => {
                self.session_verified = false;
                self.session_note = "Session could not be checked. Retry sign-in if needed.".into();
                self.next_session_check = Instant::now() + Duration::from_secs(300);
            }
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if self.instance.activation_requested() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if self.chat.poll() {
            ctx.request_repaint();
        }
        if let Some(mut account) = self.chat.verified_account.take() {
            if account.battle_tag.is_none() {
                account.battle_tag = self
                    .account
                    .as_ref()
                    .filter(|old| old.account_id == account.account_id)
                    .and_then(|old| old.battle_tag.clone());
            }
            let remembered = runner::remember_account(&account);
            self.account = Some(account);
            self.signed_in_this_session = true;
            self.session_verified = true;
            self.session_note.clear();
            if self.login_via_chat {
                self.login_via_chat = false;
                self.status = "Signed in to Battle.net.".into();
                if !self.library {
                    self.enter_library(ctx);
                }
            }
            if let Err(error) = remembered {
                self.status = error;
            }
        }
        if self.login_via_chat && (self.chat.error || self.chat.connection.is_none()) {
            self.login_via_chat = false;
            self.status = self.chat.status.clone();
        }
        if self.chat.refresh.started.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if let Some(result) = self.chat.refresh.result.take() {
            if result.is_err() && !self.chat.connected && self.chat.connection.is_some() {
                self.chat.connection.take();
                self.chat.authorizing = false;
                self.chat.error = true;
                self.login_via_chat = false;
                self.chat.status = "Sign-in timed out. Press F5 to reconnect.".into();
            }
            self.status = match result {
                Ok(()) => "Account and library up to date.".into(),
                Err(error) => error,
            };
        }
        if self.chat.connected && self.account.is_some() {
            // Chat validates the returned account ID before emitting Connected.
            self.session_verified = true;
            self.signed_in_this_session = true;
            self.session_note.clear();
        }
        let checked = self
            .session_check
            .as_ref()
            .and_then(|(id, rx)| match rx.try_recv() {
                Ok(result) => Some((id.clone(), result)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some((id.clone(), Err("Session check stopped.".into())))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some((expected, result)) = checked {
            self.session_check = None;
            if self
                .account
                .as_ref()
                .is_some_and(|account| account.account_id == expected)
                && !self.chat.connected
            {
                self.apply_session_result(result);
            }
        }
        ctx.request_repaint_after(Duration::from_secs(30));
        if self.auto_chat
            && !self.chat_paused
            && self.signed_in_this_session
            && self.session_check.is_none()
            && self.pending.is_none()
            && self.chat.connection.is_none()
            && !self.chat.error
            && Instant::now() >= self.next_chat_connect
        {
            if let Some(account) = self.account.clone() {
                self.next_chat_connect = Instant::now() + Duration::from_secs(30);
                self.chat.status = "Connecting…".into();
                self.chat.connection = Some(chat::Connection::start(
                    self.game.region.clone(),
                    account,
                    ctx.clone(),
                ));
            }
        }
        // With automatic chat enabled, its authenticated connection verifies the
        // session directly. Do not first gate it on the account website.
        if self.game.region == "CN"
            && self.account.is_some()
            && self.session_check.is_none()
            && self.pending.is_none()
            && self.chat.connection.is_none()
            && (!self.auto_chat || self.chat_paused)
            && Instant::now() >= self.next_session_check
        {
            self.next_session_check = Instant::now() + Duration::from_secs(3600);
            if let (Some(helper), Some(account)) = (runner::login_helper(), self.account.as_ref()) {
                self.session_note = "Checking saved session…".into();
                let region = self.game.region.clone();
                let id = account.account_id.clone();
                let (tx, rx) = mpsc::channel();
                self.session_check = Some((id, rx));
                std::thread::spawn(move || {
                    let _ = tx.send(runner::check_account_session(&region, &helper));
                });
            }
        }
        if !self.login_via_chat && self.account.is_none() && self.chat.connection.is_some() {
            self.chat.disconnect();
        }
        if let Some(rx) = &self.browser_job {
            if let Ok(result) = rx.try_recv() {
                self.browser_job = None;
                self.status = match result {
                    Ok(()) => "Opened in your browser.".into(),
                    Err(e) => e,
                };
            }
        }

        while let Ok(action) = self.tray.events.try_recv() {
            match action {
                tray::Action::Show | tray::Action::Unavailable => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                tray::Action::Game(code) => {
                    self.select_game(&code);
                    self.tab = 0;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                tray::Action::Quit => {
                    self.cancel_patch();
                    self.force_quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.force_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.close_choice_remembered {
                if self.close_to_tray {
                    self.minimize_launcher(ctx);
                } else {
                    self.quit_launcher(ctx);
                }
            } else {
                self.close_prompt = true;
                self.remember_close_choice = false;
            }
        }

        if Instant::now() >= self.next_process_check {
            self.existing_game = runner::game_running(&self.game);
            self.next_process_check = Instant::now() + Duration::from_secs(3);
        }
        let mut finished_patch = None;
        if let Some(patch) = &mut self.active_patch {
            while let Ok(progress) = patch.progress.try_recv() {
                patch.can_cancel = !progress.message.starts_with("Applying verified patch");
                patch.completed = progress.completed;
                patch.total = progress.total;
                patch.bytes_done = progress.bytes_done;
                patch.bytes_total = progress.bytes_total;
                patch.message = progress.message;
                let elapsed = patch.last_sample.elapsed().as_secs_f64();
                if elapsed >= 0.4 {
                    let delta = patch.bytes_done.saturating_sub(patch.last_bytes) as f64;
                    let instant_rate = delta / elapsed;
                    patch.speed_bps = if patch.speed_bps == 0.0 {
                        instant_rate
                    } else {
                        patch.speed_bps * 0.65 + instant_rate * 0.35
                    };
                    patch.last_bytes = patch.bytes_done;
                    patch.last_sample = Instant::now();
                }
            }
            match patch.result.try_recv() {
                Ok(outcome) => finished_patch = Some(outcome),
                Err(mpsc::TryRecvError::Disconnected) => {
                    finished_patch = Some(Err("Installation stopped unexpectedly.".into()));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(outcome) = finished_patch {
            if let Some(patch) = self.active_patch.take() {
                match outcome {
                    Ok(()) => {
                        self.refresh_profiles();
                        let msg = format!("{} is ready.", patch.game.name);
                        runner::record_patch_log(&patch.game, &msg);
                        if self.game.product_code == patch.game.product_code {
                            self.status = msg;
                            self.next_version_check = Instant::now();
                        } else {
                            self.status = format!("{} finished installing.", patch.game.name);
                        }
                    }
                    Err(error) => {
                        runner::record_patch_log(&patch.game, &error);
                        self.patch_retry_at = Instant::now() + Duration::from_secs(5 * 60);
                        if !error.starts_with("Update cancelled") {
                            self.update_requested = None;
                        }
                        if self.game.product_code == patch.game.product_code {
                            self.status = error;
                        } else {
                            self.status = format!("{}: {error}", patch.game.name);
                        }
                    }
                }
            }
        }
        let key = updates::installation_key(&self.game);
        if key != self.version_key {
            self.version_key = key.clone();
            self.version_status = None;
            self.version_error = None;
            self.next_version_check = Instant::now();
        }
        if let Some(rx) = &self.version_check {
            match rx.try_recv() {
                Ok((checked_key, result)) => {
                    self.version_check = None;
                    if checked_key == key {
                        match result {
                            Ok(status) => {
                                self.build_label =
                                    Some(status.installed.trim_start_matches("Base").into());
                                self.version_status = Some(status);
                                self.version_error = None;
                            }
                            Err(error) => {
                                self.version_error = Some(error);
                                self.next_version_check = Instant::now() + Duration::from_secs(60);
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.version_check = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if Instant::now() >= self.next_version_check {
            self.check_updates();
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    match result {
                            Completed::Discovered(found) => {
                                self.settings_message = Some(format!(
                                    "Found {} game installation(s), {} runner(s), and {} Wine prefix(es).",
                                    found.installations.len(),
                                    found.runtimes.len(),
                                    found.prefixes.len()
                                ));
                                self.discovered = Some(found);
                            }
                            Completed::Picked(kind, result) => {
                                self.settings_message = Some(match result {
                                    Ok(Some(path)) => {
                                        match discovery::apply(&mut self.game, kind, &path) {
                                            Ok(message) => {
                                                if runner::uses_proton(&self.game)
                                                    && self.game.umu.is_empty()
                                                {
                                                    if let Some(umu) = self
                                                        .discovered
                                                        .as_ref()
                                                        .and_then(|d| d.umu.as_ref())
                                                    {
                                                        self.game.umu =
                                                            umu.to_string_lossy().into();
                                                    }
                                                }
                                                self.build_label =
                                                    runner::installed_build(&self.game).map(|s| {
                                                        s.trim_start_matches("Base").into()
                                                    });
                                                self.next_version_check = Instant::now();
                                                message
                                            }
                                            Err(error) => error,
                                        }
                                    }
                                    Ok(None) => "Selection cancelled; paths were kept.".into(),
                                    Err(error) => error,
                                });
                            }


                        Completed::Login(Ok(account)) => {
                            self.chat.disconnect();
                            self.next_chat_connect = Instant::now();
                            self.session_check = None;
                            self.session_verified = true;
                            self.chat_paused = false;
                            self.session_note.clear();
                            self.next_session_check = Instant::now() + Duration::from_secs(3600);
                            self.account = Some(account);
                            self.signed_in_this_session = true;
                            self.status = "Signed in to Battle.net.".into();
                            self.enter_library(ctx);
                        }
                        Completed::Authorization(Ok(())) => {
                            self.status = "Game authorization refreshed. Press Play to start.".into();
                        }
                        Completed::Probe(Ok(())) => {
                            self.status = "Saved game authorization is readable.".into();
                        }
                        Completed::Logout(Ok(())) => {
                            self.chat.disconnect();
                            self.session_check = None;
                            self.session_verified = false;
                            self.session_note.clear();
                            self.account = None;
                            self.signed_in_this_session = false;
                            self.status = "Signed out of Battle.net.".into();
                        }
                        Completed::Launch(Ok((game,child))) => {
                            self.status = format!("{} started.",game.name);
                            self.children.push((game,child,Instant::now()));
                        }
                        Completed::Uninstall(game, Ok(())) => {
                            if game.product_code == self.game.product_code {
                                self.version_status = None;
                                self.version_error = None;
                                self.build_label = None;
                                self.version_key.clear();
                                self.settings = false;
                            }
                            self.discovered = None;
                            self.status = format!("Uninstalled {}.", game.name);
                        }
                        Completed::Uninstall(_, Err(e))
                        | Completed::Login(Err(e))
                        | Completed::Logout(Err(e))
                        | Completed::Launch(Err(e))
                        | Completed::Authorization(Err(e)) => self.status = e,
                        Completed::Probe(Err(_)) => {
                            self.status = "No saved game authorization. It will be requested when you press Play.".into()
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.status = "Background operation stopped unexpectedly.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut index = 0;
        while index < self.children.len() {
            let exit = self.children[index].1.try_wait();
            match exit {
                Ok(Some(exit)) => {
                    let (game, _, started) = self.children.remove(index);
                    runner::record_game_exit(&game, exit);
                    if game.product_code == self.game.product_code {
                        self.status = if exit.success()
                            && started.elapsed() < Duration::from_secs(8)
                        {
                            format!(
                                "{} closed during startup. Open Details for the runtime log.",
                                game.name
                            )
                        } else if exit.success() {
                            format!("{} closed.", game.name)
                        } else {
                            format!(
                                "{} stopped (exit code {}). Open Launch details for its runtime log.",
                                game.name,
                                exit.code()
                                    .map(|c| c.to_string())
                                    .unwrap_or_else(|| "unknown".into())
                            )
                        };
                    }
                }
                Err(error) => {
                    self.status = format!("Process status unavailable: {error}");
                    index += 1;
                }
                _ => index += 1,
            }
        }
        if self.game.auto_update
            && self.active_patch.is_none()
            && self.pending.is_none()
            && !self.selected_running()
            && !self.existing_game
            && Instant::now() >= self.patch_retry_at
        {
            if let Some(version) = &self.version_status {
                let key = format!(
                    "{}|{}|{}",
                    self.game.executable, self.game.region, version.latest.build
                );
                if version.needs_update() && self.update_requested.as_ref() != Some(&key) {
                    self.start_update();
                }
            }
        }
        if self.active_patch.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.pending.is_some()
            || self.login_via_chat
            || self.session_check.is_some()
            || self.selected_running()
        {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
    fn login(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() || self.login_via_chat {
            return;
        }
        if self.chat.connection.is_some() && !self.chat.connected {
            self.status =
                "A sign-in is already in progress. Complete the open Battle.net window.".into();
            return;
        }
        let Some(helper) = runner::login_helper() else {
            self.status =
                "The Battle.net sign-in component is missing. Reinstall the complete launcher."
                    .into();
            return;
        };
        let region = self.game.region.clone();
        if region == "CN" {
            self.status = "Opening Battle.net sign-in…".into();
            self.job(move || Completed::Login(runner::login_account(&region, &helper)));
            return;
        }
        self.chat.disconnect();
        self.chat_paused = false;
        self.session_check = None;
        self.login_via_chat = true;
        self.status = "Signing in to Battle.net…".into();
        self.chat.connection = Some(chat::Connection::login(region, ctx.clone()));
    }
    fn play(&mut self, ctx: &egui::Context) {
        if self.patching_selected() {
            return;
        }
        if self
            .version_status
            .as_ref()
            .is_some_and(|status| status.needs_update())
        {
            self.settings = true;
            self.app_settings = false;
            self.diagnostics = false;
            self.status = format!(
                "Update required: {}. Patch the installation before playing.",
                self.version_status.as_ref().unwrap().latest.name
            );
            return;
        }
        if !self.signed_in_this_session {
            self.enter_login(ctx);
            return;
        }
        if let Err(e) = runner::install_root(&self.game) {
            self.status = e;
            self.settings = true;
            return;
        }
        let Some(account) = self.account.clone() else {
            self.login(ctx);
            return;
        };
        let Some(helper) = runner::login_helper() else {
            self.status = "Battle.net sign-in component is missing.".into();
            return;
        };
        let game = self.game.clone();
        self.status = format!("Starting {}…", game.name);
        self.job(move || {
            Completed::Launch(
                runner::authorize_game(&game, &account, &helper)
                    .and_then(|_| runner::launch(&game))
                    .map(|child| (game, child)),
            )
        });
    }
}
impl eframe::App for Launcher {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("close-to-tray", self.close_to_tray.to_string());
        storage.set_string(
            "close-choice-remembered",
            self.close_choice_remembered.to_string(),
        );
        storage.set_string("sidebar-open", self.sidebar_open.to_string());
        storage.set_string("auto-chat", self.auto_chat.to_string());
        if let Some(current) = self
            .profiles
            .iter_mut()
            .find(|g| g.product_code == self.game.product_code)
        {
            *current = self.game.clone();
        }
        if let Ok(json) = serde_json::to_string(&self.profiles) {
            storage.set_string("games", json);
        }
        storage.set_string("selected-product", self.game.product_code.clone());
        if let Ok(json) = serde_json::to_string(&self.game) {
            storage.set_string("game", json);
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll(ui.ctx());
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG))
            .show(ui, |ui| {
                if self.library {
                    self.library_view(ui);
                } else {
                    self.login_view(ui);
                }
            });
        if self.app_settings {
            self.app_settings_view(ui.ctx());
        }
        if self.settings {
            self.settings_view(ui.ctx());
        }
        if self.chat.open {
            self.chat_view(ui.ctx());
        }
        if self.diagnostics {
            egui::Window::new(format!("Launch details · {}", self.game.name))
                .id(egui::Id::new("launch-details-window"))
                .open(&mut self.diagnostics)
                .default_width(650.0)
                .show(ui.ctx(), |ui| {
                    ui.label(runner::game_log_path(&self.game).display().to_string());
                    if ui.button("Refresh").clicked() {
                        self.log = runner::read_log(&self.game).unwrap_or_else(|e| e.to_string());
                    }
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(egui::RichText::new(&self.log).monospace())
                                    .wrap()
                                    .selectable(true),
                            );
                        });
                });
        }
        if self.close_prompt {
            self.close_confirmation(ui.ctx());
        }
        if self.uninstall_prompt.is_some() {
            self.uninstall_confirmation(ui.ctx());
        }
    }
}
fn brand(p: &egui::Painter, pos: Pos2, full: bool, art: &Artwork) {
    let (texture, size) = if full {
        (&art.bnet_wordmark, egui::vec2(270.0, 45.0))
    } else {
        (&art.bnet, egui::vec2(36.0, 36.0))
    };
    p.image(
        texture.id(),
        Rect::from_min_size(pos, size),
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}
fn cover(p: &egui::Painter, texture: &TextureHandle, rect: Rect) {
    let image = texture.size_vec2();
    let image_ratio = image.x / image.y;
    let ratio = rect.width() / rect.height();
    let uv = if image_ratio > ratio {
        let w = ratio / image_ratio;
        Rect::from_min_max(
            egui::pos2((1.0 - w) / 2.0, 0.0),
            egui::pos2((1.0 + w) / 2.0, 1.0),
        )
    } else {
        let h = image_ratio / ratio;
        Rect::from_min_max(
            egui::pos2(0.0, (1.0 - h) / 2.0),
            egui::pos2(1.0, (1.0 + h) / 2.0),
        )
    };
    p.image(texture.id(), rect, uv, Color32::WHITE);
}
fn shade(p: &egui::Painter, r: Rect) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), Color32::from_black_alpha(190));
    mesh.colored_vertex(r.right_top(), Color32::from_black_alpha(10));
    mesh.colored_vertex(r.right_bottom(), Color32::from_black_alpha(35));
    mesh.colored_vertex(r.left_bottom(), Color32::from_black_alpha(230));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}
fn main() -> eframe::Result {
    if std::env::args().any(|arg| arg == "--check-avatars") {
        match avatars::check() {
            Ok(()) => println!("Public avatar download and decode passed."),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if cfg!(debug_assertions)
        && std::env::args()
            .any(|arg| matches!(arg.as_str(), "--check-chat" | "--check-chat-history"))
    {
        let check_history = std::env::args().any(|arg| arg == "--check-chat-history");
        let mut history_requested = Vec::new();
        let mut history_responses = 0;
        let mut history_messages = 0;
        let mut friends_received = false;
        let Some(account) = runner::remembered_account() else {
            eprintln!("No saved account for chat check.");
            std::process::exit(2);
        };
        let connection = chat::Connection::start("EU".into(), account, egui::Context::default());
        let deadline = Instant::now() + Duration::from_secs(40);
        let mut connected_at = None;
        let mut contacts = 0;
        while Instant::now() < deadline {
            match connection.events.recv_timeout(Duration::from_millis(250)) {
                Ok(chat::Event::Status(status)) => println!("{status}"),
                Ok(chat::Event::SessionRenewed) => {
                    println!("Server-issued session credentials renewed and saved.")
                }
                Ok(chat::Event::Connected) => {
                    connected_at = Some(Instant::now());
                    println!("Chat account authenticated.");
                }
                Ok(chat::Event::Friend(peer)) => {
                    contacts += 1;
                    if check_history
                        && history_requested.len() < 10
                        && !history_requested.contains(&peer.id)
                    {
                        history_requested.push(peer.id);
                        let _ = connection.commands.send(chat::Command::History(peer, 0, 0));
                    }
                }
                Ok(chat::Event::History(_, messages, continuation)) => {
                    history_responses += 1;
                    history_messages += messages.len();
                    println!(
                        "History page received: {} messages; older page available: {}.",
                        messages.len(),
                        continuation != 0
                    );
                }
                Ok(chat::Event::FriendsLoaded) => friends_received = true,
                Ok(chat::Event::HistoryFailed(_, error)) => {
                    eprintln!("History check failed: {error}");
                    std::process::exit(1);
                }
                Ok(chat::Event::Failed(error)) => {
                    eprintln!("Chat check failed: {error}");
                    std::process::exit(1);
                }
                _ => {}
            }
            if check_history
                && friends_received
                && history_responses > 0
                && history_responses == history_requested.len()
            {
                println!(
                    "History check succeeded: {history_responses} contacts, {history_messages} messages. No message contents logged; no messages sent."
                );
                let _ = connection.commands.send(chat::Command::Disconnect);
                return Ok(());
            }
            if !check_history
                && connected_at.is_some_and(|time| time.elapsed() > Duration::from_secs(8))
            {
                let _ = connection.commands.send(chat::Command::Disconnect);
                println!("Friend records received: {contacts}. No messages sent.");
                return Ok(());
            }
        }
        let _ = connection.commands.send(chat::Command::Disconnect);
        eprintln!("Chat check timed out before authentication completed.");
        std::process::exit(1);
    }
    let mut profile = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--profile" {
            let Some(path) = args.next() else {
                eprintln!("--profile requires a JSON file");
                std::process::exit(2);
            };
            let result = std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| {
                    serde_json::from_slice::<runner::Game>(&bytes).map_err(|e| e.to_string())
                });
            match result {
                Ok(game) => profile = Some(game),
                Err(e) => {
                    eprintln!("Cannot load profile: {e}");
                    std::process::exit(2);
                }
            }
        }
    }
    #[cfg(debug_assertions)]
    if let Some(index) = std::env::args().position(|arg| {
        arg == "--exercise-native-update" || arg == "--exercise-native-update-cancel"
    }) {
        let Some(game) = profile else {
            eprintln!("Native update exercise requires --profile");
            std::process::exit(2);
        };
        let Some(directory) = std::env::args().nth(index + 1) else {
            eprintln!("Native update exercise requires a new fixture directory");
            std::process::exit(2);
        };
        let cancel = std::env::args().any(|arg| arg == "--exercise-native-update-cancel");
        if let Err(error) = patcher::exercise(&game, std::path::Path::new(&directory), cancel) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--plan-update") {
        let Some(game) = profile else {
            eprintln!("--plan-update requires --profile");
            std::process::exit(2);
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        match patcher::run(
            &game,
            cancel,
            |progress| println!("{}", progress.message),
            true,
        ) {
            Ok(summary) => println!(
                "Native patch plan: {} · {} storage files · {} loose files · {} bytes",
                summary.version, summary.storage_files, summary.loose_files, summary.download_bytes
            ),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--check-updates") {
        let Some(game) = profile else {
            eprintln!("--check-updates requires --profile");
            std::process::exit(2);
        };
        match updates::check(&game) {
            Ok(status) => println!(
                "Installed: {} · Latest: {} · Update required: {}",
                status.installed.trim_start_matches("Base"),
                status.latest.name,
                status.needs_update()
            ),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--check-login-window") {
        match runner::check_login_window() {
            Ok(()) => println!("Login window startup passed on the desktop backend."),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--launch-game") {
        eprintln!("Direct launch is disabled. Sign in through the launcher, then press Play.");
        std::process::exit(2);
    }
    if std::env::args().any(|arg| arg == "--check-session") {
        let Some(game) = profile else {
            eprintln!("--check-session requires --profile");
            std::process::exit(2);
        };
        let result = runner::install_root(&game).and_then(|_| runner::probe(&game));
        match result {
            Ok(()) => println!(
                "SC2 ticket can be decrypted in the configured runtime. Online acceptance remains unverified."
            ),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let instance = match instance::Instance::acquire() {
        Ok(instance::Start::Primary(instance)) => instance,
        Ok(instance::Start::Activated) => return Ok(()),
        Err(error) => {
            eprintln!("Could not activate the launcher: {error}");
            std::process::exit(1);
        }
    };
    let library = std::env::args().any(|arg| arg == "--library");
    let icon = image::load_from_memory(include_bytes!("../assets/battlenet-icon.png"))
        .expect("bundled icon")
        .to_rgba8();
    let window_icon = egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    };
    eframe::run_native(
        "Battle.net Linux",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(window_icon)
                .with_app_id("io.github.battlenet_linux.Launcher")
                .with_inner_size(if library {
                    [1440.0, 940.0]
                } else {
                    [460.0, 760.0]
                })
                .with_min_inner_size(if library {
                    [960.0, 700.0]
                } else {
                    [420.0, 700.0]
                }),
            ..Default::default()
        },
        Box::new(move |cc| Ok(Box::new(Launcher::new(cc, profile, instance)))),
    )
}
