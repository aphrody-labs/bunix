//! `navigator.gpu`: the WebGPU classes of `webgpu/WebGPU.bind.ts`. The wgpu-core calls are in `bun_webgpu`.
//! The calls that block (adapter and device requests, map, submitted work) run on the work pool as a `Job`;
//! the JS thread only settles the promise.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Arc;

use bun_core::output::print_errorln;
use bun_jsc::bindgen::{JsScope, JsWrapper};
use bun_jsc::{
    Completion, DOMExceptionCode, JSGlobalObject, JSPromise, JSPromiseStrong, JSValue, Job,
    JobContext, JsResult, JsThread,
};
use bun_webgpu as gpu;
use bun_webgpu::buffer::MapState;
use bun_webgpu::{Filter, Kind};

use crate::generated_bindgen::web_gpu::{
    GPUAdapterInfo, GPUBindGroupDescriptor, GPUBufferDescriptor, GPUCommandBufferDescriptor,
    GPUCommandEncoderDescriptor, GPUComputePassDescriptor, GPUComputePipelineDescriptor,
    GPUDeviceDescriptor, GPURequestAdapterOptions, GPUShaderModuleDescriptor, js_GPU,
    js_GPUAdapter, js_GPUBindGroup, js_GPUBindGroupLayout, js_GPUBuffer, js_GPUCommandBuffer,
    js_GPUCommandEncoder, js_GPUComputePassEncoder, js_GPUComputePipeline, js_GPUDevice,
    js_GPUInternalError, js_GPUOutOfMemoryError, js_GPUQueue, js_GPUShaderModule,
    js_GPUValidationError,
};

unsafe extern "C" {
    /// `ArrayBuffer` over `data`. `release(context)` runs when the buffer is collected.
    fn Bun__WebGPU__externalArrayBuffer(
        global: &JSGlobalObject,
        data: *mut u8,
        length: usize,
        context: *mut c_void,
        release: extern "C" fn(*mut c_void),
    ) -> JSValue;
    /// Detaches an `ArrayBuffer` made by `Bun__WebGPU__externalArrayBuffer`.
    fn Bun__WebGPU__detachArrayBuffer(array_buffer: JSValue);
}

/// `GPU`, the object of `navigator.gpu`.
pub(crate) struct GPU;

/// `GPUAdapter`.
pub(crate) struct GPUAdapter(Arc<gpu::Adapter>);

/// `GPUDevice`. Its queue is the `GPUQueue` that `queue` caches.
pub(crate) struct GPUDevice(Arc<gpu::Device>);

pub(crate) struct GPUQueue(Arc<gpu::Device>);

/// `GPUBuffer`. The ArrayBuffers of its mapped ranges keep `buffer` alive while they live.
pub(crate) struct GPUBuffer {
    buffer: Arc<gpu::buffer::Buffer>,
    device: Arc<gpu::Device>,
}

pub(crate) struct GPUShaderModule(gpu::pipeline::ShaderModule);

pub(crate) struct GPUBindGroupLayout(gpu::pipeline::BindGroupLayout);

pub(crate) struct GPUBindGroup(gpu::pipeline::BindGroup);

pub(crate) struct GPUComputePipeline {
    pipeline: gpu::pipeline::ComputePipeline,
    device: Arc<gpu::Device>,
}

pub(crate) struct GPUCommandEncoder {
    encoder: gpu::pipeline::CommandEncoder,
    device: Arc<gpu::Device>,
}

pub(crate) struct GPUComputePassEncoder {
    pass: RefCell<gpu::pipeline::ComputePass>,
    device: Arc<gpu::Device>,
}

pub(crate) struct GPUCommandBuffer(gpu::pipeline::CommandBuffer);

/// `GPUError`, and the payload of the three error classes that extend it.
pub(crate) struct GPUError {
    message: String,
}

/// `GPUBufferUsage` and `GPUMapMode` are constants only: the constructor objects hold no payload.
pub(crate) struct GPUBufferUsage;
pub(crate) struct GPUMapMode;

fn label(label: &Option<bun_core::String>) -> Option<String> {
    label
        .as_ref()
        .map(|label| String::from_utf8_lossy(&label.to_utf8()).into_owned())
}

fn operation_error(global: &JSGlobalObject, message: &str) -> bun_jsc::JsError {
    global.throw_dom_exception(DOMExceptionCode::OperationError, format_args!("{message}"))
}

fn type_error(global: &JSGlobalObject, message: &str) -> bun_jsc::JsError {
    global.throw_type_error(format_args!("{message}"))
}

/// Errors that a call produced go to the innermost matching error scope, or to stderr when none takes them.
fn report(device: &gpu::Device, error: Option<gpu::Error>) {
    let Some(error) = error else { return };
    let Some(uncaptured) = device.scopes.report(error) else {
        return;
    };
    let class = match uncaptured.kind {
        Kind::Validation => "GPUValidationError",
        Kind::OutOfMemory => "GPUOutOfMemoryError",
        Kind::Internal => "GPUInternalError",
    };
    print_errorln(format_args!("{class}: {}", uncaptured.message));
}

fn error_object(global: &JSGlobalObject, error: gpu::Error) -> JSValue {
    let payload = GPUError {
        message: error.message,
    };
    match error.kind {
        Kind::Validation => js_GPUValidationError::create_wrapper(global, payload),
        Kind::OutOfMemory => js_GPUOutOfMemoryError::create_wrapper(global, payload),
        Kind::Internal => js_GPUInternalError::create_wrapper(global, payload),
    }
}

/// Detaches the ArrayBuffers of the mapped ranges of `this`, before the mapping they view goes away.
fn detach_mapped_ranges(this: JSValue, global: &JSGlobalObject) -> JsResult<()> {
    let Some(ranges) = js_GPUBuffer::mapped_ranges_take_cached(this, global) else {
        return Ok(());
    };
    let length = ranges.get_length(global)?;
    for index in 0..length {
        let array_buffer = ranges.get_index(global, index as u32)?;
        // SAFETY: the value is an ArrayBuffer that `mapped_range` made; detaching it is what `unmap` needs.
        unsafe { Bun__WebGPU__detachArrayBuffer(array_buffer) };
    }
    Ok(())
}

/// Frees the buffer that an ArrayBuffer of a mapped range kept alive.
extern "C" fn release_mapped_range(context: *mut c_void) {
    // SAFETY: `context` is the `Box<Arc<Buffer>>` that `mapped_range` leaked, and the ArrayBuffer releases it once.
    drop(unsafe { Box::from_raw(context.cast::<Arc<gpu::buffer::Buffer>>()) });
}

#[unsafe(no_mangle)]
extern "C" fn Bun__WebGPU__createNavigatorGPU(global: &JSGlobalObject) -> JSValue {
    js_GPU::to_js(GPU, global)
}

impl GPU {
    pub(crate) fn request_adapter<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        options: &GPURequestAdapterOptions,
    ) -> JsResult<JSValue> {
        let thread = cx.js_thread();
        let global = thread.global();
        let power_preference = match options.power_preference.as_deref() {
            None => gpu::PowerPreference::None,
            Some(b"low-power") => gpu::PowerPreference::LowPower,
            Some(b"high-performance") => gpu::PowerPreference::HighPerformance,
            Some(_) => {
                return Err(type_error(
                    global,
                    "GPURequestAdapterOptions.powerPreference must be \"low-power\" or \"high-performance\"",
                ));
            }
        };
        let promise = JSPromiseStrong::init(global);
        let value = promise.value();
        Job::<RequestAdapter>::schedule(
            &thread,
            RequestAdapter {
                power_preference,
                force_fallback: options.force_fallback_adapter,
                adapter: None,
            },
            RequestAdapterDone { promise },
        );
        Ok(value)
    }
}

struct RequestAdapter {
    power_preference: gpu::PowerPreference,
    force_fallback: bool,
    adapter: Option<gpu::Adapter>,
}

#[derive(bun_jsc::JsAffine)]
struct RequestAdapterDone {
    promise: JSPromiseStrong,
}

impl JobContext for RequestAdapter {
    type OffThread = Self;
    type Js = RequestAdapterDone;

    fn run(this: &mut Self, done: Completion<Self>) -> Option<Completion<Self>> {
        this.adapter = gpu::Adapter::request(this.power_preference, this.force_fallback);
        Some(done)
    }

    fn then(this: Self, js: RequestAdapterDone, cx: &JsThread<'_>) -> JsResult<()> {
        let global = cx.global();
        let value = match this.adapter {
            Some(adapter) => js_GPUAdapter::to_js(GPUAdapter(Arc::new(adapter)), global),
            None => JSValue::NULL,
        };
        js.promise.resolve(global, value)
    }
}

impl GPUAdapter {
    pub(crate) fn request_device<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUDeviceDescriptor,
    ) -> JsResult<JSValue> {
        let thread = cx.js_thread();
        let global = thread.global();
        if let Some(features) = &descriptor.required_features {
            if features.to_js().get_length(global)? != 0 {
                return Err(type_error(
                    global,
                    "GPUDeviceDescriptor.requiredFeatures is not implemented",
                ));
            }
        }
        if descriptor.required_limits.is_some() {
            return Err(type_error(
                global,
                "GPUDeviceDescriptor.requiredLimits is not implemented",
            ));
        }
        let promise = JSPromiseStrong::init(global);
        let value = promise.value();
        Job::<RequestDevice>::schedule(
            &thread,
            RequestDevice {
                adapter: Arc::clone(&self.0),
                label: label(&descriptor.label),
                device: None,
            },
            RequestDeviceDone { promise },
        );
        Ok(value)
    }

    pub(crate) fn get_limits<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
    ) -> JsResult<[(&'static str, u64); 31]> {
        Ok(self.0.limits())
    }

    pub(crate) fn get_info<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
    ) -> JsResult<GPUAdapterInfo> {
        Ok(GPUAdapterInfo {
            vendor: String::new(),
            architecture: String::new(),
            device: String::new(),
            description: self.0.name(),
        })
    }
}

struct RequestDevice {
    adapter: Arc<gpu::Adapter>,
    label: Option<String>,
    device: Option<Result<gpu::Device, String>>,
}

#[derive(bun_jsc::JsAffine)]
struct RequestDeviceDone {
    promise: JSPromiseStrong,
}

impl JobContext for RequestDevice {
    type OffThread = Self;
    type Js = RequestDeviceDone;

    fn run(this: &mut Self, done: Completion<Self>) -> Option<Completion<Self>> {
        this.device = Some(this.adapter.request_device(this.label.as_deref()));
        Some(done)
    }

    fn then(this: Self, js: RequestDeviceDone, cx: &JsThread<'_>) -> JsResult<()> {
        let global = cx.global();
        match this.device {
            Some(Ok(device)) => {
                let value = js_GPUDevice::to_js(GPUDevice(Arc::new(device)), global);
                js.promise.resolve(global, value)
            }
            Some(Err(message)) => js
                .promise
                .reject(global, Err(operation_error(global, &message))),
            None => js.promise.reject(
                global,
                Err(operation_error(global, "the device request did not run")),
            ),
        }
    }
}

impl GPUDevice {
    pub(crate) fn get_queue<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
    ) -> JsResult<JSValue> {
        Ok(js_GPUQueue::to_js(
            GPUQueue(Arc::clone(&self.0)),
            cx.global(),
        ))
    }

    pub(crate) fn create_buffer<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUBufferDescriptor,
    ) -> JsResult<JSValue> {
        let global = cx.global();
        let (buffer, error) = gpu::buffer::Buffer::new(
            &self.0,
            label(&descriptor.label).as_deref(),
            descriptor.size,
            descriptor.usage,
            descriptor.mapped_at_creation,
        );
        report(&self.0, error);
        Ok(js_GPUBuffer::to_js(
            GPUBuffer {
                buffer: Arc::new(buffer),
                device: Arc::clone(&self.0),
            },
            global,
        ))
    }

    pub(crate) fn create_shader_module<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUShaderModuleDescriptor,
    ) -> JsResult<JSValue> {
        let code = String::from_utf8_lossy(&descriptor.code.to_utf8()).into_owned();
        let (module, error) =
            gpu::pipeline::ShaderModule::new(&self.0, label(&descriptor.label).as_deref(), &code);
        report(&self.0, error);
        Ok(js_GPUShaderModule::to_js(
            GPUShaderModule(module),
            cx.global(),
        ))
    }

    pub(crate) fn create_bind_group<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUBindGroupDescriptor,
    ) -> JsResult<JSValue> {
        let global = cx.global();
        let layout =
            js_GPUBindGroupLayout::from_js(&descriptor.layout.to_js()).ok_or_else(|| {
                type_error(
                    global,
                    "GPUBindGroupDescriptor.layout must be a GPUBindGroupLayout",
                )
            })?;
        let mut buffers = Vec::with_capacity(descriptor.entries.len());
        for entry in &descriptor.entries {
            let buffer = js_GPUBuffer::from_js(&entry.resource.buffer.to_js())
                .ok_or_else(|| type_error(global, "GPUBufferBinding.buffer must be a GPUBuffer"))?;
            buffers.push((
                Arc::clone(&buffer.buffer),
                entry.binding,
                entry.resource.offset,
                entry.resource.size,
            ));
        }
        let entries: Vec<gpu::pipeline::BufferEntry<'_>> = buffers
            .iter()
            .map(
                |(buffer, binding, offset, size)| gpu::pipeline::BufferEntry {
                    binding: *binding,
                    buffer: buffer.as_ref(),
                    offset: *offset,
                    size: *size,
                },
            )
            .collect();
        let (group, error) = gpu::pipeline::BindGroup::new(
            &self.0,
            label(&descriptor.label).as_deref(),
            &layout.0,
            &entries,
        );
        report(&self.0, error);
        Ok(js_GPUBindGroup::to_js(GPUBindGroup(group), global))
    }

    pub(crate) fn create_compute_pipeline<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUComputePipelineDescriptor,
    ) -> JsResult<JSValue> {
        let global = cx.global();
        if descriptor.layout != "auto" {
            return Err(type_error(
                global,
                "GPUComputePipelineDescriptor.layout must be \"auto\"",
            ));
        }
        let stage = &descriptor.compute;
        if stage.constants.is_some() {
            return Err(type_error(
                global,
                "GPUProgrammableStage.constants is not implemented",
            ));
        }
        let module = js_GPUShaderModule::from_js(&stage.module.to_js()).ok_or_else(|| {
            type_error(
                global,
                "GPUProgrammableStage.module must be a GPUShaderModule",
            )
        })?;
        let entry_point = stage
            .entry_point
            .as_ref()
            .map(|entry| String::from_utf8_lossy(&entry.to_utf8()).into_owned());
        let (pipeline, error) = gpu::pipeline::ComputePipeline::new(
            &self.0,
            label(&descriptor.label).as_deref(),
            &module.0,
            entry_point.as_deref(),
        );
        report(&self.0, error);
        Ok(js_GPUComputePipeline::to_js(
            GPUComputePipeline {
                pipeline,
                device: Arc::clone(&self.0),
            },
            global,
        ))
    }

    pub(crate) fn create_command_encoder<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUCommandEncoderDescriptor,
    ) -> JsResult<JSValue> {
        let (encoder, error) =
            gpu::pipeline::CommandEncoder::new(&self.0, label(&descriptor.label).as_deref());
        report(&self.0, error);
        Ok(js_GPUCommandEncoder::to_js(
            GPUCommandEncoder {
                encoder,
                device: Arc::clone(&self.0),
            },
            cx.global(),
        ))
    }

    pub(crate) fn push_error_scope<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        filter: &[u8],
    ) -> JsResult<()> {
        let filter = match filter {
            b"validation" => Filter::Validation,
            b"out-of-memory" => Filter::OutOfMemory,
            b"internal" => Filter::Internal,
            _ => {
                return Err(type_error(
                    cx.global(),
                    "GPUErrorFilter must be \"validation\", \"out-of-memory\" or \"internal\"",
                ));
            }
        };
        self.0.scopes.push(filter);
        Ok(())
    }

    pub(crate) fn pop_error_scope<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
    ) -> JsResult<JSValue> {
        let global = cx.global();
        match self.0.scopes.pop() {
            Some(captured) => Ok(JSPromise::resolved_promise_value(
                global,
                captured.map_or(JSValue::NULL, |error| error_object(global, error)),
            )),
            None => Err(operation_error(global, "there is no error scope to pop")),
        }
    }

    pub(crate) fn destroy<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
    ) -> JsResult<()> {
        self.0.destroy();
        Ok(())
    }
}

impl GPUCommandEncoder {
    pub(crate) fn begin_compute_pass<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUComputePassDescriptor,
    ) -> JsResult<JSValue> {
        let global = cx.global();
        if descriptor.timestamp_writes.is_some() {
            return Err(type_error(
                global,
                "GPUComputePassDescriptor.timestampWrites is not implemented",
            ));
        }
        let (pass, error) =
            gpu::pipeline::ComputePass::begin(&self.encoder, label(&descriptor.label).as_deref());
        report(&self.device, error);
        Ok(js_GPUComputePassEncoder::to_js(
            GPUComputePassEncoder {
                pass: RefCell::new(pass),
                device: Arc::clone(&self.device),
            },
            global,
        ))
    }

    pub(crate) fn copy_buffer_to_buffer<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        source: &bun_jsc::JsLocal<'a>,
        source_offset: u64,
        destination: &bun_jsc::JsLocal<'a>,
        destination_offset: u64,
        size: u64,
    ) -> JsResult<()> {
        let global = cx.global();
        let source = js_GPUBuffer::from_js(&source.to_js())
            .ok_or_else(|| type_error(global, "copyBufferToBuffer: source must be a GPUBuffer"))?;
        let destination = js_GPUBuffer::from_js(&destination.to_js()).ok_or_else(|| {
            type_error(
                global,
                "copyBufferToBuffer: destination must be a GPUBuffer",
            )
        })?;
        let result = self.encoder.copy_buffer_to_buffer(
            &source.buffer,
            source_offset,
            &destination.buffer,
            destination_offset,
            size,
        );
        report(&self.device, result.err());
        Ok(())
    }

    pub(crate) fn finish<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        descriptor: &GPUCommandBufferDescriptor,
    ) -> JsResult<JSValue> {
        let (buffer, error) = self.encoder.finish(label(&descriptor.label).as_deref());
        report(&self.device, error);
        Ok(js_GPUCommandBuffer::to_js(
            GPUCommandBuffer(buffer),
            cx.global(),
        ))
    }
}

impl GPUComputePassEncoder {
    pub(crate) fn set_pipeline<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        pipeline: &bun_jsc::JsLocal<'a>,
    ) -> JsResult<()> {
        let pipeline = js_GPUComputePipeline::from_js(&pipeline.to_js()).ok_or_else(|| {
            type_error(
                cx.global(),
                "setPipeline: pipeline must be a GPUComputePipeline",
            )
        })?;
        let result = self.pass.borrow_mut().set_pipeline(&pipeline.pipeline);
        report(&self.device, result.err());
        Ok(())
    }

    pub(crate) fn set_bind_group<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        index: u32,
        bind_group: &bun_jsc::JsLocal<'a>,
        dynamic_offsets: Option<Vec<u32>>,
    ) -> JsResult<()> {
        let group = js_GPUBindGroup::from_js(&bind_group.to_js()).ok_or_else(|| {
            type_error(
                cx.global(),
                "setBindGroup: bindGroup must be a GPUBindGroup",
            )
        })?;
        let offsets = dynamic_offsets.unwrap_or_default();
        let result = self
            .pass
            .borrow_mut()
            .set_bind_group(index, &group.0, &offsets);
        report(&self.device, result.err());
        Ok(())
    }

    pub(crate) fn dispatch_workgroups<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
        x: u32,
        y: u32,
        z: u32,
    ) -> JsResult<()> {
        let result = self.pass.borrow_mut().dispatch_workgroups(x, y, z);
        report(&self.device, result.err());
        Ok(())
    }

    pub(crate) fn end<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
    ) -> JsResult<()> {
        let result = self.pass.borrow_mut().end();
        report(&self.device, result.err());
        Ok(())
    }
}

impl GPUComputePipeline {
    pub(crate) fn get_bind_group_layout<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        index: u32,
    ) -> JsResult<JSValue> {
        let (layout, error) = self.pipeline.bind_group_layout(index);
        report(&self.device, error);
        Ok(js_GPUBindGroupLayout::to_js(
            GPUBindGroupLayout(layout),
            cx.global(),
        ))
    }
}

impl GPUQueue {
    pub(crate) fn submit<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        command_buffers: &bun_jsc::JsLocal<'a>,
    ) -> JsResult<()> {
        let global = cx.global();
        let array = command_buffers.to_js();
        let length = array.get_length(global)?;
        let mut buffers = Vec::with_capacity(length as usize);
        for index in 0..length {
            let value = array.get_index(global, index as u32)?;
            let buffer = js_GPUCommandBuffer::from_js(&value).ok_or_else(|| {
                type_error(
                    global,
                    "GPUQueue.submit: every element must be a GPUCommandBuffer",
                )
            })?;
            buffers.push(buffer);
        }
        let ids: Vec<_> = buffers.iter().map(|buffer| buffer.0.id()).collect();
        let result = self.0.submit(&ids);
        for buffer in &buffers {
            buffer.0.mark_submitted();
        }
        report(&self.0, result.err());
        Ok(())
    }

    pub(crate) fn write_buffer<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        buffer: &bun_jsc::JsLocal<'a>,
        buffer_offset: u64,
        data: &bun_jsc::JsLocal<'a>,
        data_offset: Option<u64>,
        size: Option<u64>,
    ) -> JsResult<()> {
        let global = cx.global();
        if data_offset.is_some() || size.is_some() {
            return Err(type_error(
                global,
                "GPUQueue.writeBuffer: dataOffset and size are not implemented",
            ));
        }
        let buffer = js_GPUBuffer::from_js(&buffer.to_js()).ok_or_else(|| {
            type_error(global, "GPUQueue.writeBuffer: buffer must be a GPUBuffer")
        })?;
        let result = buffer.buffer.write(buffer_offset, data.byte_slice());
        report(&self.0, result.err());
        Ok(())
    }

    pub(crate) fn on_submitted_work_done<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
    ) -> JsResult<JSValue> {
        let thread = cx.js_thread();
        let promise = JSPromiseStrong::init(thread.global());
        let value = promise.value();
        Job::<WorkDone>::schedule(
            &thread,
            WorkDone {
                device: Arc::clone(&self.0),
                result: None,
            },
            WorkDoneDone { promise },
        );
        Ok(value)
    }
}

struct WorkDone {
    device: Arc<gpu::Device>,
    result: Option<Result<(), String>>,
}

#[derive(bun_jsc::JsAffine)]
struct WorkDoneDone {
    promise: JSPromiseStrong,
}

impl JobContext for WorkDone {
    type OffThread = Self;
    type Js = WorkDoneDone;

    fn run(this: &mut Self, done: Completion<Self>) -> Option<Completion<Self>> {
        this.result = Some(this.device.submitted_work_done());
        Some(done)
    }

    fn then(this: Self, js: WorkDoneDone, cx: &JsThread<'_>) -> JsResult<()> {
        let global = cx.global();
        match this.result {
            Some(Ok(())) => js.promise.resolve(global, JSValue::UNDEFINED),
            Some(Err(message)) => js
                .promise
                .reject(global, Err(operation_error(global, &message))),
            None => js
                .promise
                .reject(global, Err(operation_error(global, "the work did not run"))),
        }
    }
}

impl GPUBuffer {
    pub(crate) fn get_size<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
    ) -> JsResult<u64> {
        Ok(self.buffer.size())
    }

    pub(crate) fn get_usage<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
    ) -> JsResult<u32> {
        Ok(self.buffer.usage())
    }

    pub(crate) fn get_map_state<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        _cx: &mut JsScope<'a>,
    ) -> JsResult<&'static str> {
        Ok(match self.buffer.state() {
            MapState::Unmapped => "unmapped",
            MapState::Pending => "pending",
            MapState::Mapped => "mapped",
        })
    }

    pub(crate) fn map_async<'a>(
        &self,
        _this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        mode: u32,
        offset: u64,
        size: Option<u64>,
    ) -> JsResult<JSValue> {
        let thread = cx.js_thread();
        let global = thread.global();
        let write = match mode {
            1 => false,
            2 => true,
            _ => {
                return Err(type_error(
                    global,
                    "mapAsync: mode must be GPUMapMode.READ or GPUMapMode.WRITE",
                ));
            }
        };
        if self.buffer.state() != MapState::Unmapped {
            return Err(operation_error(
                global,
                "mapAsync: the buffer is not unmapped",
            ));
        }
        self.buffer.set_state(MapState::Pending);
        let promise = JSPromiseStrong::init(global);
        let value = promise.value();
        Job::<MapBuffer>::schedule(
            &thread,
            MapBuffer {
                buffer: Arc::clone(&self.buffer),
                write,
                offset,
                size,
                result: None,
            },
            MapBufferDone { promise },
        );
        Ok(value)
    }

    pub(crate) fn get_mapped_range<'a>(
        &self,
        this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
        offset: u64,
        size: Option<u64>,
    ) -> JsResult<JSValue> {
        let global = cx.global();
        if self.buffer.state() != MapState::Mapped {
            return Err(operation_error(
                global,
                "getMappedRange: the buffer is not mapped",
            ));
        }
        let (data, length) = self
            .buffer
            .mapped_range(offset, size)
            .map_err(|message| operation_error(global, &message))?;
        let owner = Box::into_raw(Box::new(Arc::clone(&self.buffer))).cast::<c_void>();
        // SAFETY: `data` spans `length` bytes that wgpu-core keeps mapped until `unmap` detaches this ArrayBuffer;
        // `owner` is released once, when the ArrayBuffer is collected.
        let array_buffer = unsafe {
            Bun__WebGPU__externalArrayBuffer(
                global,
                data.as_ptr(),
                length as usize,
                owner,
                release_mapped_range,
            )
        };
        let this = this_value.to_js();
        let ranges = match js_GPUBuffer::mapped_ranges_get_cached(this) {
            Some(ranges) => ranges,
            None => {
                let ranges = JSValue::create_empty_array(global, 0)?;
                js_GPUBuffer::mapped_ranges_set_cached(this, global, ranges);
                ranges
            }
        };
        ranges.push(global, array_buffer)?;
        Ok(array_buffer)
    }

    pub(crate) fn unmap<'a>(
        &self,
        this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
    ) -> JsResult<()> {
        let global = cx.global();
        detach_mapped_ranges(this_value.to_js(), global)?;
        report(
            &self.device,
            self.buffer.unmap().err().map(gpu::Error::validation),
        );
        Ok(())
    }

    pub(crate) fn destroy<'a>(
        &self,
        this_value: JsWrapper<'a, Self>,
        cx: &mut JsScope<'a>,
    ) -> JsResult<()> {
        detach_mapped_ranges(this_value.to_js(), cx.global())?;
        self.buffer.destroy();
        Ok(())
    }
}

struct MapBuffer {
    buffer: Arc<gpu::buffer::Buffer>,
    write: bool,
    offset: u64,
    size: Option<u64>,
    result: Option<Result<(), String>>,
}

#[derive(bun_jsc::JsAffine)]
struct MapBufferDone {
    promise: JSPromiseStrong,
}

impl JobContext for MapBuffer {
    type OffThread = Self;
    type Js = MapBufferDone;

    fn run(this: &mut Self, done: Completion<Self>) -> Option<Completion<Self>> {
        this.result = Some(this.buffer.map(this.write, this.offset, this.size));
        Some(done)
    }

    fn then(this: Self, js: MapBufferDone, cx: &JsThread<'_>) -> JsResult<()> {
        let global = cx.global();
        match this.result {
            Some(Ok(())) => {
                this.buffer.set_state(MapState::Mapped);
                js.promise.resolve(global, JSValue::UNDEFINED)
            }
            Some(Err(message)) => {
                this.buffer.set_state(MapState::Unmapped);
                js.promise
                    .reject(global, Err(operation_error(global, &message)))
            }
            None => {
                this.buffer.set_state(MapState::Unmapped);
                js.promise.reject(
                    global,
                    Err(operation_error(global, "the buffer map did not run")),
                )
            }
        }
    }
}

impl GPUError {
    pub(crate) fn get_message<'a>(&self, _this_value: JsWrapper<'a, Self>) -> String {
        self.message.clone()
    }
}
