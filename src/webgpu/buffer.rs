//! `GPUBuffer`: mapping, the mapped range and writes.

use std::ptr::NonNull;
use std::sync::Arc;

use bun_threading::Guarded;

use wgpu_core::device::HostMap;
use wgpu_core::resource::{BufferAccessResult, BufferMapOperation};
use wgpu_types::{BufferUsages, error::ErrorType};

pub use wgpu_core::id::BufferId;

use crate::{Device, Error, global};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MapState {
    Unmapped,
    Pending,
    Mapped,
}

pub struct Buffer {
    id: BufferId,
    device: Arc<Device>,
    size: u64,
    usage: BufferUsages,
    state: Guarded<MapState>,
}

impl Drop for Buffer {
    fn drop(&mut self) {
        global().buffer_drop(self.id);
    }
}

impl Buffer {
    /// The buffer is returned even when creation fails: wgpu-core hands out an invalid one and the error goes to the scopes.
    /// Usage bits GPUBufferUsage does not define are dropped, and reported as a validation error.
    pub fn new(
        device: &Arc<Device>,
        label: Option<&str>,
        size: u64,
        usage_bits: u32,
        mapped_at_creation: bool,
    ) -> (Buffer, Option<Error>) {
        let usage = BufferUsages::from_bits_truncate(usage_bits);
        let usage_error = (usage.bits() != usage_bits).then(|| {
            Error::of(
                ErrorType::Validation,
                format!("GPUBufferDescriptor.usage 0x{usage_bits:x} has bits that GPUBufferUsage does not define"),
            )
        });
        let descriptor = wgpu_types::BufferDescriptor {
            label: label.map(std::borrow::Cow::Borrowed),
            size,
            usage,
            mapped_at_creation,
        };
        let (id, error) = global().device_create_buffer(device.id(), &descriptor, None);
        let state = if mapped_at_creation {
            MapState::Mapped
        } else {
            MapState::Unmapped
        };
        let buffer = Buffer {
            id,
            device: Arc::clone(device),
            size,
            usage,
            state: Guarded::new(state),
        };
        (
            buffer,
            usage_error.or_else(|| error.map(|err| Error::new(&err))),
        )
    }

    pub fn id(&self) -> BufferId {
        self.id
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn usage(&self) -> u32 {
        self.usage.bits()
    }

    pub fn state(&self) -> MapState {
        *self.state.lock()
    }

    pub fn set_state(&self, state: MapState) {
        *self.state.lock() = state;
    }

    /// Blocks until the map completes, so it runs off the JS thread. The map callback runs inside the device poll.
    pub fn map(&self, write: bool, offset: u64, size: Option<u64>) -> Result<(), String> {
        let slot = Arc::new(Guarded::new(None::<BufferAccessResult>));
        let result = Arc::clone(&slot);
        let host = if write { HostMap::Write } else { HostMap::Read };
        let operation = BufferMapOperation {
            host,
            callback: Some(Box::new(move |access: BufferAccessResult| {
                *result.lock() = Some(access);
            })),
        };
        global()
            .buffer_map_async(self.id, offset, size, operation)
            .map_err(|err| err.to_string())?;
        self.device.wait()?;
        match slot.lock().take() {
            Some(access) => access.map_err(|err| err.to_string()),
            None => Err("the buffer map did not complete".into()),
        }
    }

    /// The mapped memory and its length. It stays valid until `unmap`.
    pub fn mapped_range(
        &self,
        offset: u64,
        size: Option<u64>,
    ) -> Result<(NonNull<u8>, u64), String> {
        global()
            .buffer_get_mapped_range(self.id, offset, size)
            .map_err(|err| err.to_string())
    }

    pub fn unmap(&self) -> Result<(), String> {
        self.set_state(MapState::Unmapped);
        global()
            .buffer_unmap(self.id)
            .map_err(|err| err.to_string())
    }

    pub fn destroy(&self) {
        self.set_state(MapState::Unmapped);
        global().buffer_destroy(self.id);
    }

    pub fn write(&self, offset: u64, data: &[u8]) -> Result<(), Error> {
        self.device.write_buffer(self.id, offset, data)
    }
}
