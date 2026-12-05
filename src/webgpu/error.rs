//! Error scopes (`pushErrorScope` / `popErrorScope`) and the error that a wgpu-core error becomes.

use bun_threading::Guarded;
use wgpu_types::error::{ErrorType, WebGpuError};

/// The error classes of the spec. What a scope captures is one of these too: `GPUErrorFilter`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Validation,
    OutOfMemory,
    Internal,
}

#[derive(Clone, Copy)]
pub enum Filter {
    Validation,
    OutOfMemory,
    Internal,
}

impl Filter {
    fn takes(self, kind: Kind) -> bool {
        matches!(
            (self, kind),
            (Filter::Validation, Kind::Validation)
                | (Filter::OutOfMemory, Kind::OutOfMemory)
                | (Filter::Internal, Kind::Internal)
        )
    }
}

pub struct Error {
    pub kind: Kind,
    pub message: String,
}

impl Error {
    pub fn new<E: WebGpuError>(err: &E) -> Error {
        Error::of(err.webgpu_error_type(), err.to_string())
    }

    pub fn validation(message: String) -> Error {
        Error {
            kind: Kind::Validation,
            message,
        }
    }

    pub fn of(kind: ErrorType, message: String) -> Error {
        let kind = match kind {
            ErrorType::Validation => Kind::Validation,
            ErrorType::OutOfMemory => Kind::OutOfMemory,
            // shortcut: GPUDevice.lost is not wired yet; surface DeviceLost as Internal until it is.
            ErrorType::Internal | ErrorType::DeviceLost => Kind::Internal,
        };
        Error { kind, message }
    }
}

/// The error scope stack of one device.
#[derive(Default)]
pub struct Scopes(Guarded<Vec<(Filter, Option<Error>)>>);

impl Scopes {
    pub fn push(&self, filter: Filter) {
        self.0.lock().push((filter, None));
    }

    /// The first error the innermost scope captured, or `None` when there is no scope to pop.
    pub fn pop(&self) -> Option<Option<Error>> {
        self.0.lock().pop().map(|(_, error)| error)
    }

    /// Records `error` in the innermost scope whose filter takes it. Gives it back when no scope does.
    pub fn report(&self, error: Error) -> Option<Error> {
        let mut stack = self.0.lock();
        match stack
            .iter_mut()
            .rev()
            .find(|(filter, _)| filter.takes(error.kind))
        {
            Some((_, slot)) => {
                if slot.is_none() {
                    *slot = Some(error);
                }
                None
            }
            None => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_capture_first_matching_error_and_pass_unmatched_through() {
        let scopes = Scopes::default();
        assert!(scopes.pop().is_none());

        scopes.push(Filter::OutOfMemory);
        scopes.push(Filter::Validation);
        assert!(scopes.report(Error::validation("first".into())).is_none());
        assert!(scopes.report(Error::validation("second".into())).is_none());

        let uncaptured = scopes.report(Error::of(ErrorType::DeviceLost, "lost".into()));
        assert!(matches!(
            uncaptured,
            Some(Error {
                kind: Kind::Internal,
                ..
            })
        ));

        let captured = scopes.pop().flatten();
        assert_eq!(captured.as_ref().map(|e| e.message.as_str()), Some("first"));
        assert!(scopes.pop().is_some_and(|slot| slot.is_none()));
    }
}
