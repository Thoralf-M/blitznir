//! The touchpad's pinch: winit sees it, Freya drops it, so a local NSEvent
//! monitor (our app's own events, on the main thread) hands it on.

use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSEvent, NSEventMask};
use std::ptr::NonNull;

/// The monitor, removed on drop.
struct Monitor(Retained<AnyObject>);

impl Drop for Monitor {
    fn drop(&mut self) {
        // SAFETY: the object addLocalMonitor returned, removed once
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}

pub fn watch(on: Box<dyn Fn(f32)>) -> Box<dyn std::any::Any> {
    let block = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit hands the handler a live event
        on(unsafe { e.as_ref() }.magnification() as f32);
        e.as_ptr() // passed on: the window still gets it
    });
    // SAFETY: the block returns the event it was given, a valid pointer
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::Magnify, &block)
    };
    match monitor {
        Some(m) => Box::new(Monitor(m)),
        None => {
            log::warn!("no pinch monitor");
            Box::new(())
        }
    }
}
