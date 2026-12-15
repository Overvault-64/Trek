//! Starting again as a process responsible for itself. macOS gives a permission to the app
//! responsible for a process: for a child of Trek that's Trek, whose permissions every agent's
//! shell inherits. The same call is what browsers and debuggers start their helpers with.

use std::ffi::{CString, c_char, c_int, c_short};
use std::os::unix::ffi::OsStrExt;

type Disclaim = unsafe extern "C" fn(*mut libc::posix_spawnattr_t, c_int) -> c_int;
type Responsible = unsafe extern "C" fn(libc::pid_t) -> libc::pid_t;

const SETEXEC: c_short = 0x0040;
/// The argument the second start has.
const OWN: &str = "--own";

fn function(name: &std::ffi::CStr) -> Option<*mut libc::c_void> {
    // SAFETY: looking a name up in the libraries already loaded.
    let f = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!f.is_null()).then_some(f)
}

/// Whether macOS holds this process responsible for itself.
fn responsible() -> bool {
    let Some(f) = function(c"responsibility_get_pid_responsible_for_pid") else {
        return false;
    };
    // SAFETY: the function has this shape in every macOS Trek runs on (10.14 and later).
    let f: Responsible = unsafe { std::mem::transmute::<*mut libc::c_void, Responsible>(f) };
    // SAFETY: plain calls with this process's own id.
    unsafe {
        let me = libc::getpid();
        f(me) == me
    }
}

/// Be responsible for oneself: already, or by starting again in place (same process, same parent,
/// same standard input), in which case this doesn't return.
pub fn be_responsible() -> Result<(), String> {
    if responsible() {
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some(OWN) {
        return Err("macOS didn't let it run on its own".into());
    }
    let disclaim = function(c"responsibility_spawnattrs_setdisclaim")
        .ok_or("this macOS can't start it on its own")?;
    // SAFETY: as above.
    let disclaim: Disclaim =
        unsafe { std::mem::transmute::<*mut libc::c_void, Disclaim>(disclaim) };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = CString::new(exe.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let own = CString::new(OWN).map_err(|e| e.to_string())?;
    let args: [*mut c_char; 3] = [
        exe.as_ptr().cast_mut(),
        own.as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    // Nothing of the environment goes with it.
    let env: [*mut c_char; 1] = [std::ptr::null_mut()];
    // SAFETY: every pointer is to a live value with its terminator; on success this process is
    // replaced and nothing after runs.
    let error = unsafe {
        let mut attrs: libc::posix_spawnattr_t = std::ptr::null_mut();
        libc::posix_spawnattr_init(&mut attrs);
        libc::posix_spawnattr_setflags(&mut attrs, SETEXEC);
        if disclaim(&mut attrs, 1) != 0 {
            return Err("macOS wouldn't start it on its own".into());
        }
        let mut pid = 0;
        libc::posix_spawn(
            &mut pid,
            exe.as_ptr(),
            std::ptr::null(),
            &attrs,
            args.as_ptr(),
            env.as_ptr(),
        )
    };
    Err(std::io::Error::from_raw_os_error(error).to_string())
}
