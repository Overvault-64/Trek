//! One text, through Messages. Sending only: Messages' scripting gives no message's words, and
//! reading its database would take Full Disk Access, which Trek never asks for.
//!
//! The number and the words are the script's arguments, never part of its source, so nothing in
//! them can be run.

use super::ns;
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::{AnyThread, ClassType};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleScript, NSDictionary, NSString};
use std::ffi::c_void;
use std::process::Command;
use std::time::{Duration, Instant};
use trek_apple::{Failure, Permission, Text};

const MESSAGES: &str = "com.apple.MobileSMS";

const SCRIPT: &str = r#"
on deliver(who, what, kind)
    tell application id "com.apple.MobileSMS"
        if kind is "sms" then
            set how to first account whose service type is SMS and enabled is true
        else
            set how to first account whose service type is iMessage and enabled is true
        end if
        send what to participant who of how
    end tell
end deliver
"#;

/// An Apple event descriptor, only ever handed from Foundation to CoreServices by pointer.
#[repr(C, packed(2))]
struct AEDesc {
    kind: u32,
    handle: *mut c_void,
}

// SAFETY: how AEDataModel.h declares it.
unsafe impl RefEncode for AEDesc {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct(
        "AEDesc",
        &[
            Encoding::UInt,
            Encoding::Pointer(&Encoding::Pointer(&Encoding::Struct(
                "OpaqueAEDataStorageType",
                &[],
            ))),
        ],
    ));
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn AEDeterminePermissionToAutomateTarget(
        target: *const AEDesc,
        class: u32,
        id: u32,
        ask: u8,
    ) -> i32;
}

const fn code(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

/// Whether this may script Messages. `ask`: have macOS ask the owner, and wait for their answer.
fn allowed(ask: bool) -> Permission {
    let target = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&ns(MESSAGES));
    // SAFETY: the descriptor outlives the call, which reads it; every event there is (`****`).
    let said = unsafe {
        let desc: *const AEDesc = objc2::msg_send![&*target, aeDesc];
        AEDeterminePermissionToAutomateTarget(desc, code(b"****"), code(b"****"), ask.into())
    };
    match said {
        0 => Permission::Allowed,
        // errAEEventNotPermitted, errAEEventWouldRequireUserConsent.
        -1743 => Permission::Denied,
        -1744 => Permission::NotAsked,
        // procNotFound: Messages isn't running.
        _ => Permission::Unknown,
    }
}

pub fn permission() -> Permission {
    allowed(false)
}

pub fn ask() {
    open();
    allowed(true);
}

/// Have Messages running, behind whatever the owner is doing.
pub fn open() {
    let _ = Command::new("/usr/bin/open")
        .args(["-g", "-j", "-b", MESSAGES])
        .status();
    let started = Instant::now();
    while allowed(false) == Permission::Unknown && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn send(text: &Text) -> Result<(), Failure> {
    let to = trek_apple::address(&text.to)
        .ok_or_else(|| Failure::Other("That isn't one phone number or email address.".into()))?;
    let how = if text.sms { "sms" } else { "imessage" };
    deliver(SCRIPT, [&to, &text.text, how]).map(|_| ())
}

/// Run `source`'s `deliver` handler with `arguments` as its arguments.
fn deliver(source: &str, arguments: [&str; 3]) -> Result<Option<String>, Failure> {
    let script = NSAppleScript::initWithSource(NSAppleScript::alloc(), &ns(source))
        .ok_or_else(|| Failure::Other("The script didn't load.".into()))?;
    let list = NSAppleEventDescriptor::listDescriptor();
    for (i, a) in arguments.iter().enumerate() {
        list.insertDescriptor_atIndex(
            &NSAppleEventDescriptor::descriptorWithString(&ns(a)),
            i as isize + 1,
        );
    }
    let nobody = NSAppleEventDescriptor::nullDescriptor();
    // The "subroutine" event of a script's own suite, for any reply and no transaction.
    // SAFETY: the method's own types, and it returns a retained-for-us object.
    let event: Retained<NSAppleEventDescriptor> = unsafe {
        objc2::msg_send![
            NSAppleEventDescriptor::class(),
            appleEventWithEventClass: code(b"ascr"),
            eventID: code(b"psbr"),
            targetDescriptor: &*nobody,
            returnID: -1i16,
            transactionID: 0i32,
        ]
    };
    let name = NSAppleEventDescriptor::descriptorWithString(&ns("deliver"));
    // SAFETY: live descriptors, with the method's own types.
    unsafe {
        let _: () =
            objc2::msg_send![&*event, setParamDescriptor: &*name, forKeyword: code(b"snam")];
        let _: () =
            objc2::msg_send![&*event, setParamDescriptor: &*list, forKeyword: code(b"----")];
    }
    let mut error: Option<Retained<NSDictionary<NSString, objc2::runtime::AnyObject>>> = None;
    // SAFETY: the event is live, and `error` is written only on failure.
    let said = unsafe { script.executeAppleEvent_error(&event, Some(&mut error)) };
    match error {
        None => Ok(said.stringValue().map(|s| s.to_string())),
        Some(e) => Err(Failure::Other(
            e.objectForKey(&ns("NSAppleScriptErrorMessage"))
                .and_then(|m| m.downcast::<NSString>().ok())
                .map(|m| m.to_string())
                .unwrap_or_else(|| "Messages didn't take it.".into()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What's sent is the script's arguments and can't become part of it: run with a script that
    /// only hands them back, so nothing is sent.
    #[test]
    fn arguments_reach_the_handler_as_they_are() {
        let source =
            "on deliver(who, what, kind)\nreturn who & \"|\" & what & \"|\" & kind\nend deliver";
        let nasty = "\" & (do shell script \"id\") & \"\nline two — ünïcode 👋";
        assert_eq!(
            deliver(source, ["+15550101234", nasty, "sms"]),
            Ok(Some(format!("+15550101234|{nasty}|sms")))
        );
    }

    /// Asking what's allowed never asks the owner (and the descriptor is read without harm).
    #[test]
    fn a_permission_is_read_without_a_prompt() {
        let _ = permission();
    }
}
