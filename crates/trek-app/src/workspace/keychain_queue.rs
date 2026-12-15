//! What Trek writes to the Keychain for the user's MCP servers and added agents: off the main
//! thread, since the Keychain can take seconds to answer, and one at a time in the order it was
//! asked for. A server that's removed and one by the same name added straight after use the same
//! entries, so the removal has to land first.

use gpui_kit::{App, AppContext as _};

type Job = Box<dyn FnOnce() + Send>;

pub(super) struct KeychainQueue(async_channel::Sender<Job>);

impl KeychainQueue {
    pub(super) fn new(cx: &App) -> Self {
        let (jobs, queued) = async_channel::unbounded::<Job>();
        cx.background_spawn(async move {
            while let Ok(job) = queued.recv().await {
                // One that panicked (the panic hook has said so) doesn't end the ones after it.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            }
        })
        .detach();
        Self(jobs)
    }

    /// Queue `work`, from this call on.
    pub(super) fn push(&self, work: impl FnOnce() + Send + 'static) {
        let _ = self.0.try_send(Box::new(work));
    }

    /// Queue `work`, from this call on (not from when the answer is first waited for), and
    /// answer with what it gave.
    pub(super) fn run<T: Send + 'static, F: FnOnce() -> anyhow::Result<T> + Send + 'static>(
        &self,
        work: F,
    ) -> impl Future<Output = anyhow::Result<T>> + Send + use<T, F> {
        let (tx, rx) = async_channel::bounded(1);
        self.push(move || {
            let _ = tx.try_send(work());
        });
        async move {
            rx.recv()
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Trek stopped before it was saved")))
        }
    }

    /// Everything queued so far is done.
    pub(super) fn settled(&self) -> impl Future<Output = ()> + Send + use<> {
        let done = self.run(|| Ok(()));
        async move {
            let _ = done.await;
        }
    }
}
