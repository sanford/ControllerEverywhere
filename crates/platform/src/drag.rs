//! Dragging this app out of a window of ours, as Finder would, into the lists in
//! System Settings. GPUI's own way says it's a folder, and shows one.

use std::ffi::c_void;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSPasteboardItem, NSPasteboardWriting, NSView, NSWorkspace};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, NSURL};

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CEAppDrag"]
    struct Source;

    unsafe impl NSObjectProtocol for Source {}

    unsafe impl NSDraggingSource for Source {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn may(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy | NSDragOperation::Link | NSDragOperation::Generic
        }
    }
);

/// Starts dragging `app`, from a mouse press that's still held. Whether it did.
///
/// # Safety
/// `view` is a live NSView of ours, on the main thread.
pub unsafe fn drag_app(view: *mut c_void, app: &Path, side: f64) -> bool {
    let Some(main) = MainThreadMarker::new() else { return false };
    let Some(path) = app.to_str() else { return false };
    let Some(event) = NSApplication::sharedApplication(main).currentEvent() else { return false };
    let path = NSString::from_str(path);
    let link = NSURL::fileURLWithPath_isDirectory(&path, true);
    let Some(text) = link.absoluteString() else { return false };
    // As Finder writes it: the link, and the older list of paths.
    let item = NSPasteboardItem::new();
    item.setString_forType(&text, &NSString::from_str("public.file-url"));
    let paths = NSArray::from_slice(&[&*path]);
    // SAFETY: a list of text is a property list.
    unsafe { item.setPropertyList_forType(&paths, &NSString::from_str("NSFilenamesPboardType")) };
    let writer: &ProtocolObject<dyn NSPasteboardWriting> = ProtocolObject::from_ref(&*item);
    let dragged = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
    let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
    icon.setSize(NSSize::new(side, side));
    let at = event.locationInWindow();
    let frame = NSRect::new(NSPoint::new(at.x - side / 2.0, at.y - side / 2.0), NSSize::new(side, side));
    // SAFETY: an NSImage is one of the things it draws.
    unsafe { dragged.setDraggingFrame_contents(frame, Some(&icon)) };
    // SAFETY: a plain init.
    let source: Retained<Source> = unsafe { msg_send![Source::alloc(main), init] };
    // SAFETY: the caller's promise.
    let view = unsafe { &*(view as *const NSView) };
    let session = view.beginDraggingSessionWithItems_event_source(&NSArray::from_retained_slice(&[dragged]), &event, ProtocolObject::from_ref(&*source));
    session.setAnimatesToStartingPositionsOnCancelOrFail(true);
    // AppKit doesn't keep it, and it's needed until the drag ends. It's tiny.
    std::mem::forget(source);
    true
}
