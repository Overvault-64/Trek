//! Trek Bots.app's executable (docs/ground-worker.md): one request of Trek's, answered, and gone.

#[cfg(target_os = "macos")]
mod mac;

fn main() {
    #[cfg(target_os = "macos")]
    mac::run();
    #[cfg(not(target_os = "macos"))]
    {
        eprintln!("trek-apple is a Mac's: Apple's Contacts, Calendar, Reminders and Messages.");
        std::process::exit(1);
    }
}
