//! WebGPU without JavaScript: one process-wide wgpu-core instance and the calls the JS classes in
//! `src/runtime/webgpu` make on it.
#![forbid(unsafe_code)]

pub mod buffer;
pub mod error;
pub mod pipeline;

use std::borrow::Cow;
use std::sync::Arc;

use bun_threading::Guarded;

use wgpu_core::global::Global;
use wgpu_core::id::{AdapterId, CommandBufferId, DeviceId, QueueId, SurfaceId};
use wgpu_types::{
    Backends, DeviceDescriptor, ExperimentalFeatures, Features, InstanceDescriptor, InstanceFlags,
    Limits, MemoryHints, PollType, RequestAdapterOptions, Trace,
};

pub use error::{Error, Filter, Kind, Scopes};
pub use wgpu_types::PowerPreference;

/// The instance that every adapter, device and resource of the process lives in.
pub fn global() -> &'static Global {
    static INSTANCE: std::sync::OnceLock<Global> = std::sync::OnceLock::new();
    INSTANCE.get_or_init(|| {
        Global::new(
            "bunix",
            InstanceDescriptor {
                backends: Backends::all(),
                flags: InstanceFlags::from_build_config(),
                ..InstanceDescriptor::new_without_display_handle()
            },
            None,
        )
    })
}

/// `GPUAdapter`. Dropping it releases the adapter.
pub struct Adapter(AdapterId);

impl Drop for Adapter {
    fn drop(&mut self) {
        global().adapter_drop(self.0);
    }
}

impl Adapter {
    /// Blocks until wgpu-core picks an adapter, so it runs off the JS thread.
    pub fn request(power_preference: PowerPreference, force_fallback: bool) -> Option<Adapter> {
        let options = RequestAdapterOptions::<SurfaceId> {
            power_preference,
            force_fallback_adapter: force_fallback,
            compatible_surface: None,
            apply_limit_buckets: false,
        };
        global()
            .request_adapter(&options, Backends::all(), None)
            .ok()
            .map(Adapter)
    }

    /// The spec's `GPUSupportedLimits` members, with their values.
    pub fn limits(&self) -> [(&'static str, u64); 31] {
        let limits = global().adapter_limits(self.0);
        limits_table(&limits)
    }

    /// The adapter's name, which `GPUAdapterInfo.description` reports.
    pub fn name(&self) -> String {
        global().adapter_get_info(self.0).name
    }

    /// Blocks until the device is ready, so it runs off the JS thread.
    pub fn request_device(&self, label: Option<&str>) -> Result<Device, String> {
        let descriptor = DeviceDescriptor {
            label: label.map(Cow::Borrowed),
            required_features: Features::empty(),
            required_limits: Limits::default(),
            experimental_features: ExperimentalFeatures::disabled(),
            memory_hints: MemoryHints::default(),
            trace: Trace::Off,
        };
        let (id, queue) = global()
            .adapter_request_device(self.0, &descriptor, None, None)
            .map_err(|err| err.to_string())?;
        Ok(Device {
            id,
            queue,
            scopes: Scopes::default(),
        })
    }
}

/// `GPUSupportedLimits`: the names and the wgpu-core fields of the limits the spec lists.
fn limits_table(limits: &Limits) -> [(&'static str, u64); 31] {
    [
        (
            "maxTextureDimension1D",
            u64::from(limits.max_texture_dimension_1d),
        ),
        (
            "maxTextureDimension2D",
            u64::from(limits.max_texture_dimension_2d),
        ),
        (
            "maxTextureDimension3D",
            u64::from(limits.max_texture_dimension_3d),
        ),
        (
            "maxTextureArrayLayers",
            u64::from(limits.max_texture_array_layers),
        ),
        ("maxBindGroups", u64::from(limits.max_bind_groups)),
        (
            "maxBindGroupsPlusVertexBuffers",
            u64::from(limits.max_bind_groups_plus_vertex_buffers),
        ),
        (
            "maxBindingsPerBindGroup",
            u64::from(limits.max_bindings_per_bind_group),
        ),
        (
            "maxDynamicUniformBuffersPerPipelineLayout",
            u64::from(limits.max_dynamic_uniform_buffers_per_pipeline_layout),
        ),
        (
            "maxDynamicStorageBuffersPerPipelineLayout",
            u64::from(limits.max_dynamic_storage_buffers_per_pipeline_layout),
        ),
        (
            "maxSampledTexturesPerShaderStage",
            u64::from(limits.max_sampled_textures_per_shader_stage),
        ),
        (
            "maxSamplersPerShaderStage",
            u64::from(limits.max_samplers_per_shader_stage),
        ),
        (
            "maxStorageBuffersPerShaderStage",
            u64::from(limits.max_storage_buffers_per_shader_stage),
        ),
        (
            "maxStorageTexturesPerShaderStage",
            u64::from(limits.max_storage_textures_per_shader_stage),
        ),
        (
            "maxUniformBuffersPerShaderStage",
            u64::from(limits.max_uniform_buffers_per_shader_stage),
        ),
        (
            "maxUniformBufferBindingSize",
            limits.max_uniform_buffer_binding_size,
        ),
        (
            "maxStorageBufferBindingSize",
            limits.max_storage_buffer_binding_size,
        ),
        (
            "minUniformBufferOffsetAlignment",
            u64::from(limits.min_uniform_buffer_offset_alignment),
        ),
        (
            "minStorageBufferOffsetAlignment",
            u64::from(limits.min_storage_buffer_offset_alignment),
        ),
        ("maxVertexBuffers", u64::from(limits.max_vertex_buffers)),
        ("maxBufferSize", limits.max_buffer_size),
        (
            "maxVertexAttributes",
            u64::from(limits.max_vertex_attributes),
        ),
        (
            "maxVertexBufferArrayStride",
            u64::from(limits.max_vertex_buffer_array_stride),
        ),
        (
            "maxInterStageShaderVariables",
            u64::from(limits.max_inter_stage_shader_variables),
        ),
        (
            "maxColorAttachments",
            u64::from(limits.max_color_attachments),
        ),
        (
            "maxColorAttachmentBytesPerSample",
            u64::from(limits.max_color_attachment_bytes_per_sample),
        ),
        (
            "maxComputeWorkgroupStorageSize",
            u64::from(limits.max_compute_workgroup_storage_size),
        ),
        (
            "maxComputeInvocationsPerWorkgroup",
            u64::from(limits.max_compute_invocations_per_workgroup),
        ),
        (
            "maxComputeWorkgroupSizeX",
            u64::from(limits.max_compute_workgroup_size_x),
        ),
        (
            "maxComputeWorkgroupSizeY",
            u64::from(limits.max_compute_workgroup_size_y),
        ),
        (
            "maxComputeWorkgroupSizeZ",
            u64::from(limits.max_compute_workgroup_size_z),
        ),
        (
            "maxComputeWorkgroupsPerDimension",
            u64::from(limits.max_compute_workgroups_per_dimension),
        ),
    ]
}

/// `GPUDevice` and its queue. Its ID is released when the last holder drops it.
pub struct Device {
    id: DeviceId,
    queue: QueueId,
    pub scopes: Scopes,
}

impl Drop for Device {
    fn drop(&mut self) {
        global().device_drop(self.id);
    }
}

impl Device {
    /// `GPUDevice.destroy()`.
    pub fn destroy(&self) {
        global().device_destroy(self.id);
    }

    /// Blocks until all submitted work is done. Map and completion callbacks run inside this call.
    pub fn wait(&self) -> Result<(), String> {
        global()
            .device_poll(self.id, PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|err| err.to_string())
    }

    pub fn id(&self) -> DeviceId {
        self.id
    }

    pub fn write_buffer(
        &self,
        buffer: buffer::BufferId,
        offset: u64,
        data: &[u8],
    ) -> Result<(), Error> {
        global()
            .queue_write_buffer(self.queue, buffer, offset, data)
            .map_err(|err| Error::new(&err))
    }

    pub fn submit(&self, command_buffers: &[CommandBufferId]) -> Result<(), Error> {
        global()
            .queue_submit(self.queue, command_buffers)
            .map(|_| ())
            .map_err(|(_, err)| Error::new(&err))
    }

    /// Completes once the work submitted so far is done. Blocks, so it runs off the JS thread.
    pub fn submitted_work_done(&self) -> Result<(), String> {
        let done = Arc::new(Guarded::new(false));
        let signal = Arc::clone(&done);
        global().queue_on_submitted_work_done(self.queue, Box::new(move || *signal.lock() = true));
        self.wait()?;
        if *done.lock() {
            Ok(())
        } else {
            Err("the submitted work did not complete".into())
        }
    }
}
