//! Stop claiming work on TERM. Keep requests, lease heartbeats and the statistics
//! writer alive while in-flight operations finish.
use std::{future::Future, sync::{LazyLock, Mutex}, time::Duration};
use tokio::{sync::watch, task::JoinHandle, time::Interval};

static STOP: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);
static FINISHED: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);
static TASKS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

pub fn spawn(work: impl Future<Output = ()> + Send + 'static) {
    TASKS.lock().unwrap().push(tokio::spawn(work));
}
pub fn stopping() -> bool { *STOP.borrow() }
async fn signalled(signal: &watch::Sender<bool>) {
    let mut rx = signal.subscribe();
    let _ = rx.wait_for(|v| *v).await;
}
pub async fn tick(timer: &mut Interval) -> bool {
    tokio::select! {
        biased;
        _ = signalled(&STOP) => false,
        _ = timer.tick() => !stopping(),
    }
}
pub async fn pause(seconds: u64) -> bool {
    tokio::select! {
        biased;
        _ = signalled(&STOP) => false,
        _ = tokio::time::sleep(Duration::from_secs(seconds)) => !stopping(),
    }
}
pub async fn handoff() {
    signalled(&STOP).await;
    tokio::time::sleep(Duration::from_secs(18)).await;
}
pub async fn requests_done() { signalled(&FINISHED).await }
pub async fn shutdown() {
    crate::request_context::shutdown().await;
    STOP.send_replace(true);
    // Blocking codecs can outlive a cancelled Tokio task. Leave systemd a margin.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(28));
        tracing::warn!("shutdown deadline reached; unfinished leases will expire");
        std::process::exit(1);
    });
}
pub async fn join() {
    STOP.send_replace(true);
    FINISHED.send_replace(true);
    let tasks = std::mem::take(&mut *TASKS.lock().unwrap());
    for task in tasks {
        if let Err(error) = task.await { tracing::warn!(%error, "background task stopped"); }
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn stop_before_subscription_is_not_lost() {
        let signal = tokio::sync::watch::channel(false).0;
        signal.send_replace(true);
        tokio::time::timeout(std::time::Duration::from_secs(1), super::signalled(&signal)).await.unwrap();
    }
}
