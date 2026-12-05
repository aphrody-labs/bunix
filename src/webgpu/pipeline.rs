//! Shader modules, compute pipelines, bind groups, command encoding and compute passes.

use std::borrow::Cow;
use std::cell::Cell;

use wgpu_core::binding_model::{
    BindGroupDescriptor, BindGroupEntry, BindingResource, BufferBinding,
};
use wgpu_core::command::{ComputePass as WgpuComputePass, ComputePassDescriptor};
use wgpu_core::id::{
    BindGroupId, BindGroupLayoutId, CommandBufferId, CommandEncoderId, ComputePipelineId,
    ShaderModuleId,
};
use wgpu_core::pipeline::{
    ComputePipelineDescriptor, ProgrammableStageDescriptor, ShaderModuleDescriptor,
    ShaderModuleSource,
};
use wgpu_types::{ShaderRuntimeChecks, error::ErrorType};

use crate::buffer::Buffer;
use crate::{Device, Error, global};

fn ended() -> Error {
    Error::of(
        ErrorType::Validation,
        "the compute pass has already ended".into(),
    )
}

pub struct ShaderModule(ShaderModuleId);

impl Drop for ShaderModule {
    fn drop(&mut self) {
        global().shader_module_drop(self.0);
    }
}

impl ShaderModule {
    pub fn new(device: &Device, label: Option<&str>, wgsl: &str) -> (ShaderModule, Option<Error>) {
        let descriptor = ShaderModuleDescriptor {
            label: label.map(Cow::Borrowed),
            runtime_checks: ShaderRuntimeChecks::checked(),
        };
        let (id, error) = global().device_create_shader_module(
            device.id(),
            &descriptor,
            ShaderModuleSource::Wgsl(Cow::Borrowed(wgsl)),
            None,
        );
        (ShaderModule(id), error.map(|err| Error::new(&err)))
    }
}

pub struct ComputePipeline(ComputePipelineId);

impl Drop for ComputePipeline {
    fn drop(&mut self) {
        global().compute_pipeline_drop(self.0);
    }
}

impl ComputePipeline {
    /// The layout is always the automatic one, the only layout this slice creates.
    pub fn new(
        device: &Device,
        label: Option<&str>,
        module: &ShaderModule,
        entry_point: Option<&str>,
    ) -> (ComputePipeline, Option<Error>) {
        let descriptor = ComputePipelineDescriptor {
            label: label.map(Cow::Borrowed),
            layout: None,
            stage: ProgrammableStageDescriptor {
                module: module.0,
                entry_point: entry_point.map(Cow::Borrowed),
                constants: Default::default(),
                zero_initialize_workgroup_memory: true,
            },
            cache: None,
        };
        let (id, error) = global().device_create_compute_pipeline(device.id(), &descriptor, None);
        (ComputePipeline(id), error.map(|err| Error::new(&err)))
    }

    pub fn bind_group_layout(&self, index: u32) -> (BindGroupLayout, Option<Error>) {
        let (id, error) = global().compute_pipeline_get_bind_group_layout(self.0, index, None);
        (BindGroupLayout(id), error.map(|err| Error::new(&err)))
    }
}

pub struct BindGroupLayout(BindGroupLayoutId);

impl Drop for BindGroupLayout {
    fn drop(&mut self) {
        global().bind_group_layout_drop(self.0);
    }
}

pub struct BindGroup(BindGroupId);

impl Drop for BindGroup {
    fn drop(&mut self) {
        global().bind_group_drop(self.0);
    }
}

/// One `GPUBufferBinding` of a bind group entry.
pub struct BufferEntry<'a> {
    pub binding: u32,
    pub buffer: &'a Buffer,
    pub offset: u64,
    pub size: Option<u64>,
}

impl BindGroup {
    pub fn new(
        device: &Device,
        label: Option<&str>,
        layout: &BindGroupLayout,
        entries: &[BufferEntry<'_>],
    ) -> (BindGroup, Option<Error>) {
        let entries: Vec<BindGroupEntry> = entries
            .iter()
            .map(|entry| BindGroupEntry {
                binding: entry.binding,
                resource: BindingResource::Buffer(BufferBinding {
                    buffer: entry.buffer.id(),
                    offset: entry.offset,
                    size: entry.size,
                }),
            })
            .collect();
        let descriptor = BindGroupDescriptor {
            label: label.map(Cow::Borrowed),
            layout: layout.0,
            entries: Cow::Borrowed(&entries),
        };
        let (id, error) = global().device_create_bind_group(device.id(), &descriptor, None);
        (BindGroup(id), error.map(|err| Error::new(&err)))
    }
}

/// `GPUCommandEncoder`. `finish` consumes the encoder in wgpu-core, so the ID is released only while it is not finished.
pub struct CommandEncoder {
    id: CommandEncoderId,
    finished: Cell<bool>,
}

impl Drop for CommandEncoder {
    fn drop(&mut self) {
        if !self.finished.get() {
            global().command_encoder_drop(self.id);
        }
    }
}

impl CommandEncoder {
    pub fn new(device: &Device, label: Option<&str>) -> (CommandEncoder, Option<Error>) {
        let descriptor = wgpu_types::CommandEncoderDescriptor {
            label: label.map(Cow::Borrowed),
        };
        let (id, error) = global().device_create_command_encoder(device.id(), &descriptor, None);
        let encoder = CommandEncoder {
            id,
            finished: Cell::new(false),
        };
        (encoder, error.map(|err| Error::new(&err)))
    }

    pub fn copy_buffer_to_buffer(
        &self,
        source: &Buffer,
        source_offset: u64,
        destination: &Buffer,
        destination_offset: u64,
        size: u64,
    ) -> Result<(), Error> {
        global()
            .command_encoder_copy_buffer_to_buffer(
                self.id,
                source.id(),
                source_offset,
                destination.id(),
                destination_offset,
                Some(size),
            )
            .map_err(|err| Error::new(&err))
    }

    pub fn finish(&self, label: Option<&str>) -> (CommandBuffer, Option<Error>) {
        self.finished.set(true);
        let descriptor = wgpu_types::CommandBufferDescriptor {
            label: label.map(Cow::Borrowed),
        };
        let (id, error) = global().command_encoder_finish(self.id, &descriptor, None);
        (
            CommandBuffer {
                id,
                submitted: Cell::new(false),
            },
            error.map(|(_, err)| Error::new(&err)),
        )
    }
}

/// `GPUCommandBuffer`. `submit` consumes it in wgpu-core, so the ID is released only while it was never submitted.
pub struct CommandBuffer {
    id: CommandBufferId,
    submitted: Cell<bool>,
}

impl Drop for CommandBuffer {
    fn drop(&mut self) {
        if !self.submitted.get() {
            global().command_buffer_drop(self.id);
        }
    }
}

impl CommandBuffer {
    pub fn id(&self) -> CommandBufferId {
        self.id
    }

    pub fn mark_submitted(&self) {
        self.submitted.set(true);
    }
}

/// `GPUComputePassEncoder`. wgpu-core's pass is taken by `end`.
pub struct ComputePass(Option<WgpuComputePass>);

impl ComputePass {
    pub fn begin(encoder: &CommandEncoder, label: Option<&str>) -> (ComputePass, Option<Error>) {
        let descriptor = ComputePassDescriptor {
            label: label.map(Cow::Borrowed),
            timestamp_writes: None,
        };
        let (pass, error) = global().command_encoder_begin_compute_pass(encoder.id, &descriptor);
        (ComputePass(Some(pass)), error.map(|err| Error::new(&err)))
    }

    fn open(&mut self) -> Result<&mut WgpuComputePass, Error> {
        self.0.as_mut().ok_or_else(ended)
    }

    pub fn set_pipeline(&mut self, pipeline: &ComputePipeline) -> Result<(), Error> {
        let pass = self.open()?;
        global()
            .compute_pass_set_pipeline(pass, pipeline.0)
            .map_err(|err| Error::new(&err))
    }

    pub fn set_bind_group(
        &mut self,
        index: u32,
        group: &BindGroup,
        offsets: &[u32],
    ) -> Result<(), Error> {
        let pass = self.open()?;
        global()
            .compute_pass_set_bind_group(pass, index, Some(group.0), offsets)
            .map_err(|err| Error::new(&err))
    }

    pub fn dispatch_workgroups(&mut self, x: u32, y: u32, z: u32) -> Result<(), Error> {
        let pass = self.open()?;
        global()
            .compute_pass_dispatch_workgroups(pass, x, y, z)
            .map_err(|err| Error::new(&err))
    }

    pub fn end(&mut self) -> Result<(), Error> {
        let mut pass = self.0.take().ok_or_else(ended)?;
        global()
            .compute_pass_end(&mut pass)
            .map_err(|err| Error::new(&err))
    }
}
