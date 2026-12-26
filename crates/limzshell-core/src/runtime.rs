use tokio::runtime::{Builder, Runtime};

pub const LEAN_WORKER_THREADS: usize = 2;
pub const LEAN_MAX_BLOCKING_THREADS: usize = 4;

/// Builds a bounded Tokio runtime (`2` workers, `4` max blocking threads) to limit thread stack RAM.
pub fn build_lean_tokio_runtime() -> std::io::Result<Runtime> {
    Builder::new_multi_thread()
        .worker_threads(LEAN_WORKER_THREADS)
        .max_blocking_threads(LEAN_MAX_BLOCKING_THREADS)
        .enable_time()
        .thread_name("limzshell-core-rt")
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn lean_tokio_runtime_runs_async_timers_and_blocking_tasks_with_two_workers() {
        let rt = build_lean_tokio_runtime().expect("lean tokio runtime should build");
        assert_eq!(rt.metrics().num_workers(), LEAN_WORKER_THREADS);

        let value = rt.block_on(async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            tokio::task::spawn_blocking(|| 42u32)
                .await
                .expect("blocking task should complete")
        });
        assert_eq!(value, 42);
    }
}
