//! Concurrency helpers for batched GQL calls.

use std::future::Future;

use futures_util::StreamExt;
use futures_util::stream;

/// Runs `jobs` with at most `limit` in flight and returns their results in input order,
/// whatever order they finish in.
pub async fn run_ordered<T, F>(jobs: Vec<F>, limit: usize) -> Vec<T>
where
    F: Future<Output = T>,
{
    // `buffered` keeps the input order; a limit of 0 would never poll a job.
    stream::iter(jobs).buffered(limit.max(1)).collect().await
}
