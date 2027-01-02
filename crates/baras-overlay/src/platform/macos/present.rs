//! Hands finished frames to Core Animation as IOSurfaces: one copy, no resampling, and the compositor
//! converts the colors on the GPU.

use std::ptr;
use std::sync::{Arc, Mutex, Once};

use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceSRGB};
use objc2_io_surface::{
    IOSurfaceLockOptions, IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceBytesPerRow, kIOSurfaceColorSpace,
    kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth,
};
use objc2_quartz_core::CATransaction;

use super::MainUi;
use crate::platform::copy_rgba_as_bgra;

/// On screen, waiting for the main thread, and being drawn. The compositor can hold on to surfaces while the
/// window is on another Space, so without a limit the pool would keep growing
const MAX_SURFACES: usize = 3;

/// 'BGRA'
const PIXEL_FORMAT: i32 = 0x4247_5241;

#[derive(Clone)]
struct Surface(CFRetained<IOSurfaceRef>);

// SAFETY: IOSurfaces are made to be shared between threads and processes. Only the overlay's thread writes to
// one, and never while it is queued, shown or in use.
unsafe impl Send for Surface {}

impl Surface {
    fn new((width, height): (u32, u32)) -> Option<Self> {
        // SAFETY: constants of the framework; the dictionary holds the value types IOSurfaceCreate documents
        let surface = unsafe {
            let stride = IOSurfaceRef::align_property(kIOSurfaceBytesPerRow, width as usize * 4);
            let values = [width as i32, height as i32, 4, stride as i32, PIXEL_FORMAT].map(CFNumber::new_i32);
            let properties = CFDictionary::<CFString, CFNumber>::from_slices(
                &[
                    kIOSurfaceWidth,
                    kIOSurfaceHeight,
                    kIOSurfaceBytesPerElement,
                    kIOSurfaceBytesPerRow,
                    kIOSurfacePixelFormat,
                ],
                &values.each_ref().map(|value| &**value),
            );
            IOSurfaceRef::new((*properties).as_ref())
        }?;

        // Untagged, a wide-gamut display would show our colors more saturated than they are
        // SAFETY: constants of the frameworks; the key takes a color space's property list
        unsafe {
            if let Some(list) = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).and_then(|srgb| srgb.property_list()) {
                surface.set_value(kIOSurfaceColorSpace, &list);
            }
        }
        Some(Self(surface))
    }

    fn write(&self, rgba: &[u8], (width, height): (u32, u32)) -> bool {
        // SAFETY: the memory is valid between lock and unlock, and holds `height` rows of `stride` bytes
        unsafe {
            if self.0.lock(IOSurfaceLockOptions::empty(), ptr::null_mut()) != 0 {
                return false;
            }
            let stride = self.0.bytes_per_row();
            let bgra = self.0.base_address().cast::<u8>().as_ptr();
            let bgra = std::slice::from_raw_parts_mut(bgra, stride * height as usize);
            let rows = rgba.chunks_exact(width as usize * 4);
            for (source, target) in rows.zip(bgra.chunks_exact_mut(stride)) {
                copy_rgba_as_bgra(source, target);
            }
            self.0.unlock(IOSurfaceLockOptions::empty(), ptr::null_mut());
        }
        true
    }

    fn is(&self, other: &Surface) -> bool {
        ptr::eq(&*self.0, &*other.0)
    }
}

#[derive(Default)]
struct Frames {
    /// The newest frame and its scale, until the main thread takes it
    queued: Option<(Surface, f32)>,
    shown: Option<Surface>,
}

#[derive(Default)]
pub(super) struct Presenter {
    pool: Vec<Surface>,
    size: (u32, u32),
    frames: Arc<Mutex<Frames>>,
}

impl Presenter {
    /// False when every surface is still in use: try again later
    pub fn present(&mut self, rgba: &[u8], size: (u32, u32), scale: f32, ui: &MainUi) -> bool {
        if self.size != size {
            self.pool.clear();
            self.size = size;
        }
        let Some(surface) = self.free_surface() else {
            return false;
        };
        if !surface.write(rgba, size) {
            return false;
        }

        let replaced = self
            .frames
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .queued
            .replace((surface, scale));
        // Otherwise the main thread has yet to take the last frame, and takes this one instead
        if replaced.is_none() {
            let frames = self.frames.clone();
            ui.run(move |ui| {
                let (surface, scale) = {
                    let mut frames = frames.lock().unwrap_or_else(|p| p.into_inner());
                    let Some((surface, scale)) = frames.queued.take() else {
                        return;
                    };
                    frames.shown = Some(surface.clone());
                    (surface, scale)
                };
                let contents: &CFType = &surface.0;
                let contents: &AnyObject = contents.as_ref();
                // Core Animation would cross-fade to the new contents
                CATransaction::begin();
                CATransaction::setDisableActions(true);
                // With the frame it belongs to: the layer shows its contents at their own size
                ui.layer.setContentsScale(f64::from(scale));
                // SAFETY: a layer takes an IOSurface as its contents
                unsafe { ui.layer.setContents(Some(contents)) };
                CATransaction::commit();
            });
        }
        true
    }

    fn free_surface(&mut self) -> Option<Surface> {
        let taken = {
            let frames = self.frames.lock().unwrap_or_else(|p| p.into_inner());
            [frames.queued.as_ref().map(|(s, _)| s.clone()), frames.shown.clone()]
        };
        // `is_in_use` turns true only once the compositor has the surface, and stays true until it lets go
        let is_free = |s: &&Surface| !taken.iter().flatten().any(|t| t.is(s)) && !s.0.is_in_use();
        if let Some(free) = self.pool.iter().find(is_free) {
            return Some(free.clone());
        }
        if self.pool.len() == MAX_SURFACES {
            return None;
        }
        let Some(surface) = Surface::new(self.size) else {
            static WARNED: Once = Once::new();
            WARNED.call_once(|| tracing::error!(size = ?self.size, "Could not create an overlay surface"));
            return None;
        };
        self.pool.push(surface.clone());
        Some(surface)
    }
}
