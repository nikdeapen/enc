use core::pin::{Pin, pin};
use core::task::{Context, Poll, Waker};

/// Runs the `future` to its end, for tests of async code with in-memory streams, which never wait.
///
/// # Panics
/// - If the `future` waits.
pub(crate) fn block_on<F>(future: F) -> F::Output
where
    F: Future,
{
    let mut future: Pin<&mut F> = pin!(future);
    let mut context: Context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("the future waits, which an in-memory stream never does"),
    }
}
