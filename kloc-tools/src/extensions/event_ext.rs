//! Port of `Klocman.Extensions.EventExtensions` (C# `EventExtensions.cs`).

/// Invoke handlers in order; stop at the first handler that sets `cancel`.
/// Returns `!cancel` (i.e. false when cancelled). C# `CancellableInvoke`.
pub fn cancellable_invoke<T: Copy>(
    handlers: &[fn(&mut T)],
    event_args: &mut T,
    is_cancelled: impl Fn(&T) -> bool,
) -> bool {
    for handler in handlers {
        handler(event_args);
        if is_cancelled(event_args) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Default)]
    struct Args {
        cancel: bool,
    }

    fn noop(_: &mut Args) {}

    #[test]
    fn invokes_until_cancelled() {
        fn cancel_it(a: &mut Args) {
            a.cancel = true;
        }
        fn after(a: &mut Args) {
            assert!(!a.cancel);
        }
        let mut args = Args::default();
        let ok = cancellable_invoke(&[noop, cancel_it, after], &mut args, |a| a.cancel);
        assert!(!ok);
        assert!(args.cancel);
        let gone_ok = cancellable_invoke(&[noop, after], &mut Args::default(), |a| a.cancel);
        assert!(gone_ok);
    }
}
