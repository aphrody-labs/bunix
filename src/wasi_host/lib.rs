//! Runs WebAssembly components (WASI 0.2, `wasi:cli/run`) on Wasmtime. Core modules stay on JavaScriptCore's
//! `WebAssembly` through `src/js/wasi-runner.js`.
#![forbid(unsafe_code)]

pub mod error;

pub use error::{Error, Result};

use wasmtime::component::{Component, Linker, ResourceTable};
use wasmtime::{Engine, Store};
use wasmtime_wasi::p2::bindings::sync::Command;
use wasmtime_wasi::{FsPerms, I32Exit, WasiCtx, WasiCtxView, WasiView};

/// Whether `bytes` is a component (layer 1 of the binary format) rather than a core module.
pub fn is_component(bytes: &[u8]) -> bool {
    wasmparser::Parser::is_component(bytes)
}

struct Host {
    ctx: WasiCtx,
    table: ResourceTable,
}

impl WasiView for Host {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}

/// Runs the `wasi:cli/run` export of the component in `bytes` and returns the process exit code.
///
/// The guest gets what `src/js/wasi-runner.js` gives a core module: the process's stdio and environment,
/// `args` as its arguments, and the current directory and `/` preopened as `.` and `/`.
pub fn run_command(bytes: &[u8], args: &[String]) -> Result<u32> {
    // shortcut: compiles on every run; enable `Config::cache` under Bun's cache directory when startup matters.
    let engine = Engine::default();
    let component = Component::new(&engine, bytes)?;
    let mut linker = Linker::<Host>::new(&engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
    let ctx = WasiCtx::builder()
        .inherit_stdio()
        .inherit_env()
        .args(args)
        .preopened_dir(".", ".", FsPerms::ReadWrite)?
        .preopened_dir("/", "/", FsPerms::ReadWrite)?
        .build();
    let mut store = Store::new(
        &engine,
        Host {
            ctx,
            table: ResourceTable::new(),
        },
    );
    let command = Command::instantiate(&mut store, &component, &linker)?;
    match command.wasi_cli_run().call_run(&mut store) {
        Ok(Ok(())) => Ok(0),
        Ok(Err(())) => Ok(1),
        Err(err) => match err.downcast_ref::<I32Exit>() {
            // `wasi:cli/exit` takes an `i32`; a status the OS cannot report becomes a failure.
            Some(I32Exit(status)) => Ok(u32::try_from(*status).unwrap_or(1)),
            None => Err(err.into()),
        },
    }
}
