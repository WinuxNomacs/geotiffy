//! The 3D view of a map: the heights of one raster layer, with the pictures of the layers of the 2D map over them and
//! vector layers at their heights. The window draws it with the device it has; the command line and Python ask for one.

pub mod gpu;
mod picture;
mod scene;
mod seen;
mod tiles;

use std::future::Future;
use std::pin::pin;
use std::sync::OnceLock;
use std::task::{Context, Poll, Waker};

pub use picture::picture_on;
pub use scene::{
    Draped, Frame, Key, LabelAt, Lifting, Made, MadeOf, NotMade, OnCard, OpenGround, Scene, Text3d,
    grid, make_shapes,
};
pub use seen::{MOST_LABELS, Seen, place_labels};
pub use tiles::{Drawn, Look, TILE, TileKey, Version, Wanted, draw_raster_tiles};
pub use wgpu;

/// A graphics adapter, with what draws on it.
pub struct Card {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
}

/// Asks for a graphics adapter: a software one first where there is one and `software` is true, else a graphics card
/// first. The name in `WGPU_ADAPTER_NAME`, when it is set, chooses among them. On Windows, only DirectX 12 is started,
/// as in the window: starting the others can crash inside a driver. Elsewhere Vulkan is started first, alone, and the
/// others only when it has no adapter: a fork of a process that started Mesa's OpenGL damaged its memory when it
/// started it again, and Vulkan's drivers started again in a fork drew.
pub fn card(software: bool) -> Result<Card, String> {
    if UNFORKABLE_IN
        .get()
        .is_some_and(|&process| process != std::process::id())
    {
        return Err(FORKED.to_owned());
    }
    let every = match cfg!(windows) {
        true => wgpu::Backends::DX12,
        false => wgpu::Backends::all() - wgpu::Backends::BROWSER_WEBGPU,
    };
    let named = std::env::var("WGPU_ADAPTER_NAME").ok();
    let named = named
        .as_deref()
        .filter(|name| !name.is_empty())
        .map(str::to_lowercase);
    let is_asked_for = |adapter: &wgpu::Adapter| {
        (adapter.get_info().device_type == wgpu::DeviceType::Cpu) == software
    };
    let (mut instances, mut adapters) = (Vec::new(), Vec::new());
    for backends in [
        every & wgpu::Backends::VULKAN,
        every - wgpu::Backends::VULKAN,
    ] {
        if backends.is_empty() || !adapters.is_empty() {
            continue;
        }
        if backends != wgpu::Backends::VULKAN {
            UNFORKABLE_IN.get_or_init(std::process::id);
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
        });
        let mut found = now(instance.enumerate_adapters(backends));
        if let Some(name) = &named {
            found.retain(|adapter| adapter.get_info().name.to_lowercase().contains(name));
        }
        adapters.extend(found);
        instances.push(instance);
    }
    adapters.sort_by_key(|adapter| !is_asked_for(adapter));
    let Some(adapter) = adapters.into_iter().next() else {
        return Err(NO_ADAPTER.to_owned());
    };
    let descriptor = wgpu::DeviceDescriptor {
        label: Some("geotiffy 3D"),
        required_limits: adapter.limits(),
        ..Default::default()
    };
    let (device, queue) = now(adapter.request_device(&descriptor))
        .map_err(|error| format!("the graphics adapter cannot be used: {error}"))?;
    Ok(Card {
        device,
        queue,
        info: adapter.get_info(),
    })
}

/// What is said when there is no graphics adapter.
pub const NO_ADAPTER: &str = "the 3D view needs a graphics adapter, and none was found: on Linux without a graphics card, \
                              install Mesa, whose software drivers draw without one";

/// The process that started graphics drivers other than Vulkan's, which a fork of it does not start again. On macOS, the
/// one that called [`loaded`].
static UNFORKABLE_IN: OnceLock<u32> = OnceLock::new();

/// To be called where processes can be forked, once this library is loaded and before any fork. On macOS, a fork cannot count
/// on Metal even when its parent never drew: of several forks that drew at once, all but the last lost their device, and one
/// was ended by the Objective-C runtime (seen on macOS 26.7.3). So [`card`] refuses there in every fork.
pub fn loaded() {
    if cfg!(target_os = "macos") {
        UNFORKABLE_IN.get_or_init(std::process::id);
    }
}

/// What is said in a fork of such a process.
#[cfg(target_os = "macos")]
pub const FORKED: &str = "this process was forked, and macOS has graphics drivers that cannot start again in a fork: draw \
                          in 3D in processes started with multiprocessing's \"spawn\"";
#[cfg(not(target_os = "macos"))]
pub const FORKED: &str = "this process was forked from one that had drawn in 3D with graphics drivers that cannot start \
                          again in a fork: draw in 3D in processes started with multiprocessing's \"spawn\" or \
                          \"forkserver\", or only after forking";

/// What a future of wgpu gives. Without a browser, they are ready when they are made, or soon after.
fn now<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::yield_now();
    }
}
