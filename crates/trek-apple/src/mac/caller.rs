//! Who's asking. The helper answers the Trek app that is its parent and nobody else: an agent's
//! shell can start it too, and would otherwise have the owner's contacts and a way to text.
//!
//! The other end of its standard input has to have been used last by its parent (the kernel
//! keeps that, as an audit token: process id and how many programs that process has run, so a
//! process that becomes Trek after writing doesn't pass), and that process has to be Trek, signed
//! by the same team as this helper and with the hardened runtime, so nothing was loaded into it.
//! It has to be one that checks its own files ([`CHECKED`]), too: an older Trek is as signed, and
//! takes whatever bots and phones it finds in them.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSData, NSDictionary, NSNumber, NSString};
use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use trek_apple::{Failure, TREK};

type OSStatus = i32;

/// In the Info.plist of a Trek that goes by its own record of who may say yes
/// (`trek_core::seal`), which its signature covers (`script/bundle.sh`).
const CHECKED: &str = "TrekKeepsItsRecord";

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecGuestAttributeAudit: &'static NSString;
    static kSecCodeInfoTeamIdentifier: &'static NSString;
    static kSecCodeInfoStatus: &'static NSString;
    fn SecCodeCopySelf(flags: u32, code: *mut *mut c_void) -> OSStatus;
    fn SecCodeCopyGuestWithAttributes(
        host: *const c_void,
        attributes: *const c_void,
        flags: u32,
        guest: *mut *mut c_void,
    ) -> OSStatus;
    fn SecCodeCopySigningInformation(
        code: *const c_void,
        flags: u32,
        information: *mut *mut c_void,
    ) -> OSStatus;
    fn SecRequirementCreateWithString(
        text: *const c_void,
        flags: u32,
        requirement: *mut *mut c_void,
    ) -> OSStatus;
    fn SecCodeCheckValidity(
        code: *const c_void,
        flags: u32,
        requirement: *const c_void,
    ) -> OSStatus;
}

/// `kSecCSSigningInformation`, `kSecCSDynamicInformation`.
const SIGNING: u32 = 1 << 1;
const DYNAMIC: u32 = 1 << 3;
/// The kernel's marks on a running program: valid; may be taken over by another (a debugger);
/// was; runs with the hardened runtime.
const VALID: u32 = 0x1;
const GET_TASK_ALLOW: u32 = 0x4;
const RUNTIME: u32 = 0x10000;
const DEBUGGED: u32 = 0x1000_0000;

const SOL_LOCAL: i32 = 0;
const LOCAL_PEERTOKEN: i32 = 0x006;

/// A CoreFoundation object this owns, as the Objective-C one it also is.
fn owned(raw: *mut c_void) -> Option<Retained<AnyObject>> {
    // SAFETY: every caller passes what a Security function with "Copy" or "Create" in its name
    // handed over: a retained object, or null.
    unsafe { Retained::from_raw(raw.cast::<AnyObject>()) }
}

fn pointer(object: &AnyObject) -> *const c_void {
    std::ptr::from_ref(object).cast()
}

/// Whether Trek, this process's parent, used the other end of `socket` last.
pub fn is_trek(socket: &UnixStream) -> Result<(), Failure> {
    let token = peer(socket).ok_or(Failure::NotTrek)?;
    // SAFETY: no arguments, no failure.
    let parent = unsafe { libc::getppid() };
    let team = own_team().ok_or(Failure::NotTrek)?;
    if token[5] as libc::pid_t != parent || !signed_as_trek(&token, &team) {
        return Err(Failure::NotTrek);
    }
    Ok(())
}

/// Whether anything is waiting to be read.
pub fn waiting(socket: &UnixStream) -> bool {
    let mut n: libc::c_int = 0;
    // SAFETY: FIONREAD writes one int.
    let ok = unsafe { libc::ioctl(socket.as_raw_fd(), libc::FIONREAD, &mut n) };
    ok != 0 || n != 0
}

/// The audit token of whoever used the other end last: eight numbers, the sixth its process id
/// and the eighth that id's version.
fn peer(socket: &UnixStream) -> Option<[u32; 8]> {
    let mut token = [0u32; 8];
    let mut size = size_of_val(&token) as libc::socklen_t;
    // SAFETY: the buffer is the size it's said to be.
    let ok = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            SOL_LOCAL,
            LOCAL_PEERTOKEN,
            token.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (ok == 0 && size as usize == size_of_val(&token)).then_some(token)
}

fn information(
    code: &AnyObject,
    flags: u32,
) -> Option<Retained<NSDictionary<NSString, AnyObject>>> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: `code` is a code object; `raw` is written on success.
    let ok = unsafe { SecCodeCopySigningInformation(pointer(code), flags, &mut raw) };
    if ok != 0 {
        return None;
    }
    // SAFETY: the function hands over a dictionary with string keys.
    unsafe { Retained::from_raw(raw.cast()) }
}

/// The team that signed this helper; `None` for a local build.
pub fn own_team() -> Option<String> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: `raw` is written on success.
    if unsafe { SecCodeCopySelf(0, &mut raw) } != 0 {
        return None;
    }
    let me = owned(raw)?;
    // SAFETY: a constant of Security.framework's.
    let key = unsafe { kSecCodeInfoTeamIdentifier };
    let team = information(&me, SIGNING)?
        .objectForKey(key)?
        .downcast::<NSString>()
        .ok()?
        .to_string();
    // It goes into a requirement below, between quotes.
    (!team.is_empty() && team.chars().all(|c| c.is_ascii_alphanumeric())).then_some(team)
}

fn signed_as_trek(token: &[u32; 8], team: &str) -> bool {
    let bytes: Vec<u8> = token.iter().flat_map(|n| n.to_ne_bytes()).collect();
    let data = NSData::with_bytes(&bytes);
    // SAFETY: a constant of Security.framework's.
    let key = unsafe { kSecGuestAttributeAudit };
    let attributes = NSDictionary::from_slices(&[key], &[&*data]);
    let mut raw = std::ptr::null_mut();
    // SAFETY: the dictionary is live for the call; `raw` is written on success.
    let found = unsafe {
        SecCodeCopyGuestWithAttributes(
            std::ptr::null(),
            Retained::as_ptr(&attributes).cast(),
            0,
            &mut raw,
        )
    };
    let Some(code) = owned(raw).filter(|_| found == 0) else {
        return false;
    };
    let text = NSString::from_str(&format!(
        "anchor apple generic and identifier \"{TREK}\" and certificate leaf[subject.OU] = \"{team}\" and info[{CHECKED}] = \"1\""
    ));
    let mut raw = std::ptr::null_mut();
    // SAFETY: as above.
    let made =
        unsafe { SecRequirementCreateWithString(Retained::as_ptr(&text).cast(), 0, &mut raw) };
    let Some(requirement) = owned(raw).filter(|_| made == 0) else {
        return false;
    };
    // SAFETY: both objects are live.
    if unsafe { SecCodeCheckValidity(pointer(&code), 0, pointer(&requirement)) } != 0 {
        return false;
    }
    // SAFETY: a constant of Security.framework's.
    let key = unsafe { kSecCodeInfoStatus };
    let Some(marks) = information(&code, SIGNING | DYNAMIC)
        .and_then(|i| i.objectForKey(key))
        .and_then(|n| n.downcast::<NSNumber>().ok())
        .map(|n| n.as_u32())
    else {
        return false;
    };
    marks & VALID != 0 && marks & RUNTIME != 0 && marks & (GET_TASK_ALLOW | DEBUGGED) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Whoever wrote last is who the kernel says it was, and this test isn't Trek.
    #[test]
    fn a_process_that_isnt_trek_is_refused() {
        let (mut theirs, ours) = UnixStream::pair().unwrap();
        theirs.write_all(b"{\"do\":\"permissions\"}\n").unwrap();
        let token = peer(&ours).expect("the peer's token");
        assert_eq!(token[5], std::process::id());
        assert!(waiting(&ours));
        assert_eq!(is_trek(&ours), Err(Failure::NotTrek));
        // Its signature is looked at and isn't Trek's, whatever team is asked for.
        assert!(!signed_as_trek(&token, "ABCDE12345"));
    }

    #[test]
    fn trek_is_bundled_with_the_mark_this_asks_for() {
        let script = include_str!("../../../../script/bundle.sh");
        let mark = format!("<key>{CHECKED}</key><string>1</string>");
        assert_eq!(script.matches(&mark).count(), 1);
    }

    /// The check itself works: a system program has no team, and a token that's of no process
    /// finds nothing.
    #[test]
    fn a_token_of_no_process_finds_nothing() {
        assert!(!signed_as_trek(
            &[0, 0, 0, 0, 0, 0x7fff_fff0, 0, 1],
            "ABCDE12345"
        ));
        assert_eq!(own_team(), None, "a test has no team's signature");
    }
}
