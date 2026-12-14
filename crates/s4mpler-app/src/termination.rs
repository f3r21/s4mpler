//! The requests of macOS that the app quits: Quit in the Dock menu, logout, restart and
//! shutdown. They arrive as `-[NSApplication terminate:]`, which asks the application
//! delegate. winit's delegate doesn't answer that question and can't be replaced (winit
//! panics without its own), so this module adds the missing method to its class.
//!
//! The only module of the app where `unsafe` is allowed (`CONTRIBUTING.md`).

// The `unsafe` rule of `CONTRIBUTING.md` allows it in the macOS termination module.
#![allow(unsafe_code)]

use std::cell::OnceCell;
use std::sync::mpsc;

use anyhow::Context as _;
use eframe::egui;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, Message as _, ffi, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};

/// Answers one request of macOS that the app quits: `true` lets it quit, `false` stops
/// it, and the logout, restart or shutdown with it.
pub type TerminationReply = Box<dyn FnOnce(bool)>;

/// The signature of `-[NSApplicationDelegate applicationShouldTerminate:]`.
type ShouldTerminate =
    extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> NSApplicationTerminateReply;

thread_local! {
    /// Where the delegate method sends the requests, and the context it wakes for each.
    /// AppKit calls the method on the main thread only, where this is set.
    static REQUESTS: OnceCell<(mpsc::Sender<TerminationReply>, egui::Context)> =
        const { OnceCell::new() };
}

/// Receives the requests of macOS that the app quits, each as the reply it waits for, and
/// wakes `ctx` for each. Call it once, on the main thread, after the window opens.
///
/// # Errors
///
/// When the application delegate is missing or already answers these requests.
pub fn termination_requests(
    ctx: &egui::Context,
) -> anyhow::Result<mpsc::Receiver<TerminationReply>> {
    let mtm = MainThreadMarker::new().context("quit requests arrive on the main thread")?;
    let delegate = NSApplication::sharedApplication(mtm)
        .delegate()
        .context("the application has no delegate")?;
    let delegate: &AnyObject = (*delegate).as_ref();
    // SAFETY: `delegate.class()` is a registered class, and the runtime allows adding
    // methods to one. `ShouldTerminate` is the signature AppKit calls
    // `applicationShouldTerminate:` with, which the type encoding states: it returns an
    // `NSUInteger` (`Q`) and takes the receiver (`@`), the selector (`:`) and the
    // application (`@`). `Imp` is the type every method is passed as; the runtime calls
    // it with the method's own signature.
    let added = unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(delegate.class()).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<ShouldTerminate, Imp>(application_should_terminate),
            c"Q@:@".as_ptr(),
        )
    };
    anyhow::ensure!(
        added.as_bool(),
        "the application delegate already answers quit requests"
    );
    let (sender, receiver) = mpsc::channel();
    REQUESTS.with(|requests| {
        requests
            .set((sender, ctx.clone()))
            .ok()
            .context("quit requests are already received")
    })?;
    Ok(receiver)
}

/// Shows the app, hidden or behind another one, and asks macOS to make it the active app,
/// so that the user sees the question that is about to open on its window. Does nothing
/// off the main thread, where the tests run the app.
pub(crate) fn come_to_front() {
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.unhideWithoutActivation();
        app.activate();
        // macOS may not make the app active: the window comes forward all the same.
        for window in app.windows() {
            if window.canBecomeMainWindow() {
                window.deminiaturize(None);
                window.orderFrontRegardless();
            }
        }
    }
}

/// `-[NSApplicationDelegate applicationShouldTerminate:]`: hands the request to the app,
/// which replies in a later frame. Until then AppKit keeps the run loop, and so the
/// app's frames, going.
extern "C-unwind" fn application_should_terminate(
    _delegate: &AnyObject,
    _selector: Sel,
    app: &NSApplication,
) -> NSApplicationTerminateReply {
    if app.modalWindow().is_some() {
        // A file dialog is open inside a frame: no other frame can run to reply until it
        // closes, and it can't close while AppKit waits for the reply.
        return NSApplicationTerminateReply::TerminateCancel;
    }
    if app
        .windows()
        .iter()
        .any(|window| window.attachedSheet().is_some())
    {
        // The question of an earlier request is still open.
        return NSApplicationTerminateReply::TerminateCancel;
    }
    let app = app.retain();
    let reply: TerminationReply = Box::new(move |quit| app.replyToApplicationShouldTerminate(quit));
    REQUESTS.with(|requests| match requests.get() {
        Some((sender, ctx)) if sender.send(reply).is_ok() => {
            ctx.request_repaint();
            NSApplicationTerminateReply::TerminateLater
        }
        // The app is already gone: nothing is left to save.
        _ => NSApplicationTerminateReply::TerminateNow,
    })
}
