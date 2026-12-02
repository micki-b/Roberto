//! The support page: the one address Roberto opens, in the browser. And the
//! About panel, made here because Tauri's can't hold a link.

use tauri::AppHandle;

/// Also in web/src/Help.tsx, which links to it.
pub const URL: &str = "https://rupertlibrarian.com/roberto/support/";

#[cfg(target_os = "macos")]
pub fn open() {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};

    if let Some(url) = NSURL::URLWithString(&NSString::from_str(URL)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// The standard panel (name, icon, version and copyright come from the app
/// itself), with what Roberto does and the support link below.
#[cfg(target_os = "macos")]
pub fn about(_: &AppHandle) {
    use objc2::MainThreadMarker;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSAboutPanelOptionCredits, NSApplication, NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
        NSLinkAttributeName, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSTextAlignment,
    };
    use objc2_foundation::{NSDictionary, NSMutableAttributedString, NSRange, NSString, NSURL};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(url) = NSURL::URLWithString(&NSString::from_str(URL)) else {
        return;
    };
    let above = "Removes private information from PDFs. Everything stays on this Mac.\n\n";
    let link = "Roberto Support";
    // Ranges count UTF-16 units.
    let units = |s: &str| s.encode_utf16().count();
    let text = NSMutableAttributedString::from_nsstring(&NSString::from_str(&format!("{above}{link}")));
    let all = NSRange::new(0, units(above) + units(link));
    let center = NSMutableParagraphStyle::new();
    center.setAlignment(NSTextAlignment::Center);
    let font = NSFont::systemFontOfSize(NSFont::smallSystemFontSize());
    // SAFETY: each attribute gets a value of the type it takes, within the text.
    unsafe {
        text.addAttribute_value_range(NSFontAttributeName, &font, all);
        text.addAttribute_value_range(NSForegroundColorAttributeName, &NSColor::labelColor(), all);
        text.addAttribute_value_range(NSParagraphStyleAttributeName, &center, all);
        text.addAttribute_value_range(NSLinkAttributeName, &url, NSRange::new(units(above), units(link)));
    }
    let credits: &AnyObject = &text;
    // SAFETY: the credits option takes an attributed string.
    unsafe {
        let options = NSDictionary::from_slices(&[NSAboutPanelOptionCredits], &[credits]);
        NSApplication::sharedApplication(mtm).orderFrontStandardAboutPanelWithOptions(&options);
    }
}

#[cfg(windows)]
pub fn open() {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};

    // SAFETY: plain strings that live through the call; the browser opens it.
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(URL), None, None, SW_SHOWNORMAL);
    }
}

/// Windows has no standard panel: a dialog, with a button for the support page.
#[cfg(windows)]
pub fn about(app: &AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

    let version = &app.package_info().version;
    app.dialog()
        .message(format!(
            "Roberto {version}\n\nRemoves private information from PDFs. Everything stays on this PC.\n\n© 2026 Micki Braun. MIT License."
        ))
        .title("About Roberto")
        .buttons(MessageDialogButtons::OkCancelCustom("Roberto Support".into(), "OK".into()))
        .show(|support| {
            if support {
                open();
            }
        });
}

// Elsewhere these do nothing.
#[cfg(not(any(target_os = "macos", windows)))]
pub fn open() {}
#[cfg(not(any(target_os = "macos", windows)))]
pub fn about(_: &AppHandle) {}
