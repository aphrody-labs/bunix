#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0:#}")]
    Wasmtime(#[from] wasmtime::Error),
}

pub type Result<T, E = Error> = core::result::Result<T, E>;
