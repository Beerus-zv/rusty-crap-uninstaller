//! Port of `UninstallTools/ListGenerationProgress.cs` and
//! `UninstallTools/ThreadedWorkSpreader.cs`.

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// `ListGenerationProgress`.
#[derive(Debug, Clone)]
pub struct ListGenerationProgress {
    pub current_count: i32,
    /// `-1` when unknown.
    pub total_count: i32,
    pub message: String,
    pub inner: Option<Box<ListGenerationProgress>>,
}

impl ListGenerationProgress {
    pub fn new(current_count: i32, total_count: i32, message: impl Into<String>) -> Self {
        Self {
            current_count,
            total_count,
            message: message.into(),
            inner: None,
        }
    }
}

/// Result of a progress callback. The C# callback signals cancellation by
/// throwing `OperationCanceledException`; the Rust port models the same stop
/// with an explicit `Err`.
pub type ProgressCallbackResult = Result<(), WorkCancelled>;

/// Sentinel error type matching `OperationCanceledException`: returned by a
/// progress callback to stop the worker after the item it already reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorkCancelled;

/// `ListGenerationProgress.ListGenerationCallback`.
pub type ListGenerationCallback = Arc<dyn Fn(&ListGenerationProgress) -> ProgressCallbackResult + Send + Sync>;

/// `ThreadedWorkSpreader<TData, TState>`.
///
/// A worker is spawned per batch slice. `start` may be called before `join`;
/// `join` blocks on every worker and returns their states in worker order.
pub struct ThreadedWorkSpreader<TData, TState>
where
    TData: Clone + Send + Sync + 'static,
    TState: Send + 'static,
{
    max_threads_per_bucket: usize,
    work_logic: Arc<dyn Fn(&TData, &mut TState) + Send + Sync>,
    state_generator: Arc<dyn Fn(&[TData]) -> TState + Send + Sync>,
    data_name_getter: Arc<dyn Fn(&TData) -> Option<String> + Send + Sync>,
    workers: Vec<JoinHandle<TState>>,
}

impl<TData, TState> ThreadedWorkSpreader<TData, TState>
where
    TData: Clone + Send + Sync + 'static,
    TState: Send + 'static,
{
    /// Constructor mirroring the C# checks:
    /// `maxThreadsPerBucket <= 0` is rejected, as is a missing delegate
    /// (in Rust the closures are always present, so only the range check
    /// exists as a `Result` instead of `ArgumentOutOfRangeException`).
    pub fn new(
        max_threads_per_bucket: usize,
        work_logic: Arc<dyn Fn(&TData, &mut TState) + Send + Sync>,
        state_generator: Arc<dyn Fn(&[TData]) -> TState + Send + Sync>,
        data_name_getter: Arc<dyn Fn(&TData) -> Option<String> + Send + Sync>,
    ) -> Result<Self, ThreadedWorkSpreaderError> {
        if max_threads_per_bucket == 0 {
            return Err(ThreadedWorkSpreaderError::ArgumentOutOfRange {
                param: "maxThreadsPerBucket",
                value: 0,
                message: "Minimum value is 1".to_string(),
            });
        }
        Ok(Self {
            max_threads_per_bucket,
            work_logic,
            state_generator,
            data_name_getter,
            workers: Vec::new(),
        })
    }

    pub fn max_threads_per_bucket(&self) -> usize {
        self.max_threads_per_bucket
    }

    /// `ThreadedWorkSpreader.Start(IList<IList<TData>>, callback)`.
    ///
    /// Per bucket: `threadCount = min(maxThreadsPerBucket, count / 10 + 1)`,
    /// `threadWorkItemCount = count / threadCount + 1`; worker `i` gets
    /// `skip(i * threadWorkItemCount).take(threadWorkItemCount)`. Each worker
    /// has its own state from `state_generator(bucket)`.
    pub fn start(&mut self, data_buckets: &[Vec<TData>], progress_callback: ListGenerationCallback) {
        let total_count: i32 = data_buckets.iter().map(|b| b.len() as i32).sum();
        let progress = Arc::new(AtomicI32::new(0));

        for bucket in data_buckets {
            let count = bucket.len();
            if count == 0 {
                continue;
            }
            let thread_count = self.max_threads_per_bucket.min(count / 10 + 1);
            let thread_work_item_count = count / thread_count + 1;

            for i in 0..thread_count {
                let first_unique = i * thread_work_item_count;
                let worker_items: Vec<TData> = bucket
                    .iter()
                    .skip(first_unique)
                    .take(thread_work_item_count)
                    .cloned()
                    .collect();

                let state = (self.state_generator)(bucket);
                let work_logic = Arc::clone(&self.work_logic);
                let data_name_getter = Arc::clone(&self.data_name_getter);
                let progress_callback = Arc::clone(&progress_callback);
                let progress = Arc::clone(&progress);

                let handle = std::thread::spawn(move || {
                    let mut state = state;
                    for data in &worker_items {
                        let name = data_name_getter(data)
                            .unwrap_or_else(|| fallback_data_name(data));
                        let current = progress.fetch_add(1, Ordering::SeqCst);
                        let report = ListGenerationProgress::new(current, total_count, name);
                        if progress_callback(&report).is_err() {
                            // OperationCanceledException: stop this worker only.
                            return state;
                        }
                        work_logic(data, &mut state);
                    }
                    state
                });
                self.workers.push(handle);
            }
        }
    }

    /// `ThreadedWorkSpreader.Join()`: join every worker and return the states
    /// in worker order. A panicking worker is skipped (matches the C# trace
    /// and continue).
    pub fn join(self) -> Vec<TState> {
        let mut states = Vec::with_capacity(self.workers.len());
        for handle in self.workers {
            if let Ok(state) = handle.join() {
                states.push(state);
            }
        }
        states
    }
}

fn fallback_data_name<TData>(_data: &TData) -> String {
    std::any::type_name::<TData>().to_string()
}

/// Error returned by [`ThreadedWorkSpreader::new`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ThreadedWorkSpreaderError {
    #[error("{message} (Parameter '{param}')")]
    ArgumentOutOfRange {
        param: &'static str,
        value: usize,
        message: String,
    },
}
