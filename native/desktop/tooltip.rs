// AppKit controls the fade of system tooltips. Use a nonactivating panel so
// leaving the status item can dismiss it synchronously, even during a refresh.
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::{rc::Retained, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSBox, NSBoxType, NSColor, NSEvent, NSPanel,
    NSPopUpMenuWindowLevel, NSTextField, NSWindowAnimationBehavior, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect};
use std::{cell::Cell, time::Duration};
use tauri::tray::{TrayIcon, TrayIconEvent};

thread_local! {
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static VISIBLE: Cell<Option<Retained<NSPanel>>> = const { Cell::new(None) };
}

pub(super) fn handle(tray: &TrayIcon, event: &TrayIconEvent) {
    let enter = match event {
        TrayIconEvent::Enter { .. } => true,
        TrayIconEvent::Leave { .. } | TrayIconEvent::Click { .. } => false,
        _ => return,
    };
    let handle = tray.clone();
    let _ = tray.app_handle().run_on_main_thread(move || {
        // Invalidate pending callbacks, including those from a previous hover.
        let token = GENERATION.get().wrapping_add(1);
        GENERATION.set(token);
        if let Some(panel) = VISIBLE.take() {
            panel.orderOut(None);
        }
        if enter {
            let when = DispatchTime::try_from(Duration::from_millis(480)).unwrap();
            let _ = DispatchQueue::main().after(when, move || {
                if GENERATION.get() == token {
                    show(&handle);
                }
            });
        }
    });
}

fn show(tray: &TrayIcon) {
    let _ = tray.with_inner_tray_icon(|inner| {
        let mtm = MainThreadMarker::new()?;
        let button = inner.ns_status_item()?.button(mtm)?;
        let window = button.window()?;
        let anchor = window.frame();
        let mouse = NSEvent::mouseLocation();
        if !objc2_foundation::NSPointInRect(mouse, anchor) {
            return None;
        }
        let screen = window.screen()?.visibleFrame();
        let text = button.accessibilityLabel()?;
        let label = NSTextField::wrappingLabelWithString(&text, mtm);
        label.setPreferredMaxLayoutWidth(480.);
        label.sizeToFit();
        label.setFrameOrigin(NSPoint::new(7., 4.));
        let mut size = label.frame().size;
        size.width += 14.;
        size.height += 8.;
        let x = (mouse.x + 10.)
            .min(screen.origin.x + screen.size.width - size.width - 4.)
            .max(screen.origin.x + 4.);
        let y = anchor.origin.y - size.height - 4.;
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            NSRect::new(NSPoint::new(x, y), size),
            NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(NSPopUpMenuWindowLevel);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        let view = panel.contentView()?;
        let background = NSBox::initWithFrame(NSBox::alloc(mtm), view.bounds());
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
        background.setBorderWidth(0.);
        background.setCornerRadius(6.);
        background.setFillColor(&NSColor::windowBackgroundColor());
        view.addSubview(&background);
        view.addSubview(&label);
        panel.orderFrontRegardless();
        VISIBLE.set(Some(panel));
        Some(())
    });
}
