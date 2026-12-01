//! The screen: the swapchain of the window and the thread that presents on it.
//! It is the one seam between a session and the window.

mod presenter;
mod swapchain;

use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use spectrifex_domain::draw::DrawList;
use spectrifex_domain::layout::{PixelSize, Rect};
use spectrifex_domain::media::MediaTime;
use spectrifex_domain::ports::Surface;
use spectrifex_domain::{log_error, log_warn};

use self::presenter::{Order, Presenter};
use self::swapchain::Swapchain;
use crate::gpu::Gpu;
use crate::overlay::Overlay;
use crate::session::{FfmpegOpener, Screen, Shared, Waker};
use crate::win::{Event, Timer};

/// The way to the present thread.
#[derive(Clone)]
struct Link {
    orders: Sender<Order>,
    bell: Arc<Event>,
}

impl Link {
    fn send(&self, order: Order) {
        // A thread that ended has already said why.
        let _ = self.orders.send(order);
        self.bell.set();
    }
}

impl Screen for Link {
    fn attach(&self, session: Arc<Shared>) {
        self.send(Order::Attach(session));
    }

    fn detach(&self, session: Arc<Shared>) {
        self.send(Order::Detach(session));
    }
}

/// The surface of a window. Dropping it ends the present thread.
pub struct D3dSurface {
    link: Link,
    thread: Option<JoinHandle<()>>,
}

/// What shows video in a window: its surface, and the opener whose sessions
/// play on it. `window` is the handle of a window that outlives both; `waker`
/// is called, from any thread, when a session has news. `icons` is the bytes of
/// the icon font, which live as long as the program.
pub fn create(
    window: isize,
    size: PixelSize,
    waker: Waker,
    icons: &'static [u8],
) -> Result<(D3dSurface, FfmpegOpener), String> {
    let gpu = Arc::new(Gpu::new()?);
    let swapchain = Swapchain::new(&gpu, window, (size.width, size.height))?;
    // Without it the video still plays, only without the card.
    let overlay = Overlay::new(Arc::clone(&gpu), icons)
        .map_err(|error| log_error!("the card cannot be drawn: {error}"))
        .ok();
    let presenter = Presenter::new(Arc::clone(&gpu), swapchain, overlay);
    let (orders, received) = channel();
    let bell = Arc::new(Event::new()?);
    let timer = Timer::new()?;
    let link = Link {
        orders,
        bell: Arc::clone(&bell),
    };
    let thread = thread::Builder::new()
        .name("present".into())
        .spawn(move || presenter.run(&received, &bell, &timer))
        .map_err(|e| format!("no se pudo crear el hilo present: {e}"))?;
    let opener = FfmpegOpener::on_screen(gpu, Arc::new(link.clone()), waker);
    let surface = D3dSurface {
        link,
        thread: Some(thread),
    };
    Ok((surface, opener))
}

impl Surface for D3dSurface {
    fn resize(&mut self, size: PixelSize, _scale: f32) {
        self.link.send(Order::Resize(size));
    }

    fn set_overlay(&mut self, list: DrawList, _revision: u64) {
        self.link.send(Order::Overlay(list));
    }

    fn set_video_area(&mut self, area: Rect) {
        self.link.send(Order::VideoArea(area));
    }

    fn set_refresh(&mut self, period: MediaTime) {
        self.link.send(Order::Refresh(period));
    }
}

impl Drop for D3dSurface {
    fn drop(&mut self) {
        self.link.send(Order::Stop);
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                log_warn!("the present thread ended badly");
            }
        }
    }
}
