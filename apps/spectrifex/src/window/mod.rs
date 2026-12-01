//! The window: winit's events go to the application, and the real adapters are
//! handed to it. No decisions.

mod keys;
mod mouse;
mod overlay;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use spectrifex_app::{Core, Ports};
use spectrifex_domain::action::Action;
use spectrifex_domain::events::AppEvent;
use spectrifex_domain::layout::PixelSize;
use spectrifex_domain::media::MediaTime;
use spectrifex_domain::ports::Clock;
use spectrifex_domain::{log_error, texts};
use spectrifex_platform::{create_screen, FileSettingsStore, SystemClock};
use spectrifex_ui::pointer::Pointer;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

use crate::os::WindowHost;

const APP_NAME: &str = "Spectrifex";
/// In logical pixels.
const FIRST_SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 720.0);
const SMALLEST_SIZE: LogicalSize<f64> = LogicalSize::new(480.0, 270.0);

/// What the threads of a session tell the window: that there is news.
#[derive(Debug, Clone, Copy)]
struct Woken;

/// Opens the window, with `file` if one is given, and stays until it is
/// closed.
pub fn run(file: Option<PathBuf>, data_folder: PathBuf) -> Result<(), String> {
    let events = EventLoop::<Woken>::with_user_event()
        .build()
        .map_err(|e| format!("no hay bucle de eventos: {e}"))?;
    let mut app = App {
        file,
        data_folder,
        proxy: events.create_proxy(),
        clock: SystemClock::new(),
        modifiers: ModifiersState::empty(),
        player: None,
        error: None,
    };
    events
        .run_app(&mut app)
        .map_err(|e| format!("el bucle de eventos se paró: {e}"))?;
    app.error.map_or(Ok(()), Err)
}

struct App {
    file: Option<PathBuf>,
    data_folder: PathBuf,
    proxy: EventLoopProxy<Woken>,
    clock: SystemClock,
    /// The keys such as Control that are down.
    modifiers: ModifiersState,
    player: Option<Player>,
    /// Why the window could not be opened.
    error: Option<String>,
}

/// The window and the player in it. Fields drop in this order: the player lets
/// go of the screen before the window goes.
struct Player {
    core: Core,
    window: Arc<Window>,
    pointer: Pointer,
    /// The button is down on one of the bars of the card.
    dragging: bool,
    last_bar_press: Option<Instant>,
    shown: overlay::Shown,
    /// Why the last file could not be opened. It goes in the title until the
    /// interface draws it (task 5.4).
    failure: Option<String>,
    title: String,
}

impl App {
    fn open_player(&self, events: &ActiveEventLoop) -> Result<Player, String> {
        let attributes = Window::default_attributes()
            .with_title(APP_NAME)
            .with_inner_size(FIRST_SIZE)
            .with_min_inner_size(SMALLEST_SIZE)
            // The title bar is ours (`spectrifex-ui`).
            .with_decorations(false)
            .with_undecorated_shadow(true);
        let window = events
            .create_window(attributes)
            .map_err(|e| format!("no se pudo crear la ventana: {e}"))?;
        let window = Arc::new(window);
        let handle = handle(&window)?;
        let proxy = self.proxy.clone();
        let waker = Arc::new(move || {
            // It only fails once the loop is over: nobody is left to tell.
            let _ = proxy.send_event(Woken);
        });
        let size = pixels(window.inner_size());
        let (surface, opener) = create_screen(handle, size, waker, spectrifex_ui::LUCIDE_FONT)?;
        let mut core = Core::new(Ports {
            opener: Box::new(opener),
            surface: Box::new(surface),
            host: Box::new(WindowHost::new(Arc::clone(&window), handle)),
            settings: Box::new(FileSettingsStore::new(self.data_folder.clone())),
            clock: Box::new(self.clock),
        });
        core.resize(size, window.scale_factor() as f32);
        let mut player = Player {
            core,
            window,
            pointer: Pointer::default(),
            dragging: false,
            last_bar_press: None,
            shown: overlay::Shown::default(),
            failure: None,
            title: APP_NAME.into(),
        };
        player.follow_monitor();
        Ok(player)
    }
}

impl Player {
    fn apply(&mut self, action: Action) {
        if matches!(action, Action::Open(_)) {
            self.failure = None;
        }
        self.core.apply(action);
    }

    /// The pace of the screen the window is on.
    fn follow_monitor(&mut self) {
        let rate = self
            .window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .filter(|rate| *rate > 0);
        if let Some(rate) = rate {
            let period = MediaTime::from_secs_f64(1_000.0 / f64::from(rate));
            self.core.set_refresh(period);
        }
    }

    /// Takes the news and says when to be woken again.
    fn tick(&mut self, now: MediaTime) -> Option<MediaTime> {
        let wake = self.core.tick_at(now);
        for event in self.core.take_events() {
            let AppEvent::OpenFailed { name, reason } = event;
            let failure = format!("{}: {reason}", texts::cannot_open(&name));
            log_error!("{failure}");
            self.failure = Some(failure);
        }
        self.name_window();
        wake
    }

    fn name_window(&mut self) {
        let file = &self.core.model().title;
        let shown = match &self.failure {
            Some(failure) => failure,
            None => file,
        };
        let title = if shown.is_empty() {
            APP_NAME.to_string()
        } else {
            format!("{shown} · {APP_NAME}")
        };
        if title != self.title {
            self.window.set_title(&title);
            self.title = title;
        }
    }

    fn key(&mut self, event: &KeyEvent, modifiers: ModifiersState) {
        if event.state != ElementState::Pressed {
            return;
        }
        let written = event.key_without_modifiers();
        let Some(key) = keys::key(&written, event.physical_key) else {
            return;
        };
        if !(event.repeat && keys::acts_once(key)) {
            self.core.on_key(key, keys::mods(modifiers));
        }
    }
}

impl ApplicationHandler<Woken> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.player.is_some() {
            return;
        }
        match self.open_player(events) {
            Ok(mut player) => {
                if let Some(file) = self.file.take() {
                    player.apply(Action::Open(file));
                }
                self.player = Some(player);
            }
            Err(error) => {
                self.error = Some(error);
                events.exit();
            }
        }
    }

    // The news are taken in `about_to_wait`, which follows.
    fn user_event(&mut self, _: &ActiveEventLoop, _: Woken) {}

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(player) = &mut self.player else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                player.apply(Action::Close);
                events.exit();
            }
            WindowEvent::Resized(size) => {
                let scale = player.window.scale_factor() as f32;
                player.core.resize(pixels(size), scale);
            }
            WindowEvent::Moved(_) => player.follow_monitor(),
            WindowEvent::HoveredFile(_) => player.file_over(true),
            WindowEvent::HoveredFileCancelled => player.file_over(false),
            WindowEvent::DroppedFile(path) => {
                player.file_over(false);
                player.apply(Action::Open(path));
            }
            WindowEvent::CursorLeft { .. } => player.pointer_left(),
            WindowEvent::MouseWheel { delta, .. } => player.wheel(delta),
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                if player.mouse_button(button, pressed) {
                    events.exit();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } => player.key(&event, self.modifiers),
            WindowEvent::CursorMoved { position, .. } => player.pointer_moved(position),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(player) = &mut self.player else {
            return;
        };
        let now = self.clock.monotonic();
        let wake = player.tick(now);
        player.refresh_overlay();
        let flow = match wake {
            Some(wake) => {
                let wait = (wake - now).as_secs_f64().max(0.0);
                ControlFlow::WaitUntil(Instant::now() + std::time::Duration::from_secs_f64(wait))
            }
            None => ControlFlow::Wait,
        };
        events.set_control_flow(flow);
    }
}

/// The number Windows knows the window by.
fn handle(window: &Window) -> Result<isize, String> {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Ok(handle.hwnd.get()),
        _ => Err("la ventana no es de Win32".into()),
    }
}

fn pixels(size: PhysicalSize<u32>) -> PixelSize {
    PixelSize {
        width: size.width,
        height: size.height,
    }
}
