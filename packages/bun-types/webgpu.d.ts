/** WebGPU (https://www.w3.org/TR/webgpu/): the compute part. Only what `navigator.gpu` implements is declared. */

type GPUBufferUsageFlags = number;
type GPUMapModeFlags = number;
type GPUSize64 = number;
type GPUIndex32 = number;
type GPUErrorFilter = "validation" | "out-of-memory" | "internal";
type GPUPowerPreference = "low-power" | "high-performance";

interface GPURequestAdapterOptions {
  powerPreference?: GPUPowerPreference;
  forceFallbackAdapter?: boolean;
}

interface GPUDeviceDescriptor {
  label?: string;
}

interface GPUBufferDescriptor {
  label?: string;
  size: GPUSize64;
  usage: GPUBufferUsageFlags;
  mappedAtCreation?: boolean;
}

interface GPUShaderModuleDescriptor {
  label?: string;
  code: string;
}

interface GPUBufferBinding {
  buffer: GPUBuffer;
  offset?: GPUSize64;
  size?: GPUSize64;
}

interface GPUBindGroupEntry {
  binding: GPUIndex32;
  resource: GPUBufferBinding;
}

interface GPUBindGroupDescriptor {
  label?: string;
  layout: GPUBindGroupLayout;
  entries: Iterable<GPUBindGroupEntry>;
}

interface GPUProgrammableStage {
  module: GPUShaderModule;
  entryPoint?: string;
}

interface GPUComputePipelineDescriptor {
  label?: string;
  layout: "auto";
  compute: GPUProgrammableStage;
}

interface GPUCommandEncoderDescriptor {
  label?: string;
}

interface GPUCommandBufferDescriptor {
  label?: string;
}

interface GPUComputePassDescriptor {
  label?: string;
}

interface GPUAdapterInfo {
  readonly vendor: string;
  readonly architecture: string;
  readonly device: string;
  readonly description: string;
}

/** `GPUSupportedLimits`: the limits the spec lists, by name. */
type GPUSupportedLimits = Record<string, number>;

interface GPU {
  requestAdapter(options?: GPURequestAdapterOptions): Promise<GPUAdapter | null>;
}

interface GPUAdapter {
  readonly limits: GPUSupportedLimits;
  readonly info: GPUAdapterInfo;
  requestDevice(descriptor?: GPUDeviceDescriptor): Promise<GPUDevice>;
}

interface GPUDevice {
  readonly queue: GPUQueue;
  createBuffer(descriptor: GPUBufferDescriptor): GPUBuffer;
  createShaderModule(descriptor: GPUShaderModuleDescriptor): GPUShaderModule;
  createBindGroup(descriptor: GPUBindGroupDescriptor): GPUBindGroup;
  createComputePipeline(descriptor: GPUComputePipelineDescriptor): GPUComputePipeline;
  createCommandEncoder(descriptor?: GPUCommandEncoderDescriptor): GPUCommandEncoder;
  pushErrorScope(filter: GPUErrorFilter): void;
  popErrorScope(): Promise<GPUError | null>;
  destroy(): void;
}

interface GPUQueue {
  submit(commandBuffers: Iterable<GPUCommandBuffer>): void;
  writeBuffer(buffer: GPUBuffer, bufferOffset: GPUSize64, data: ArrayBufferView | ArrayBuffer): void;
  onSubmittedWorkDone(): Promise<void>;
}

interface GPUBuffer {
  readonly size: GPUSize64;
  readonly usage: GPUBufferUsageFlags;
  readonly mapState: "unmapped" | "pending" | "mapped";
  mapAsync(mode: GPUMapModeFlags, offset?: GPUSize64, size?: GPUSize64): Promise<void>;
  getMappedRange(offset?: GPUSize64, size?: GPUSize64): ArrayBuffer;
  unmap(): void;
  destroy(): void;
}

interface GPUShaderModule {}

interface GPUBindGroupLayout {}

interface GPUBindGroup {}

interface GPUComputePipeline {
  getBindGroupLayout(index: number): GPUBindGroupLayout;
}

interface GPUCommandBuffer {}

interface GPUCommandEncoder {
  beginComputePass(descriptor?: GPUComputePassDescriptor): GPUComputePassEncoder;
  copyBufferToBuffer(
    source: GPUBuffer,
    sourceOffset: GPUSize64,
    destination: GPUBuffer,
    destinationOffset: GPUSize64,
    size: GPUSize64,
  ): void;
  finish(descriptor?: GPUCommandBufferDescriptor): GPUCommandBuffer;
}

interface GPUComputePassEncoder {
  setPipeline(pipeline: GPUComputePipeline): void;
  setBindGroup(index: GPUIndex32, bindGroup: GPUBindGroup, dynamicOffsets?: Iterable<number>): void;
  dispatchWorkgroups(workgroupCountX: GPUIndex32, workgroupCountY?: GPUIndex32, workgroupCountZ?: GPUIndex32): void;
  end(): void;
}

interface GPUError {
  readonly message: string;
}

interface GPUValidationError extends GPUError {}

interface GPUOutOfMemoryError extends GPUError {}

interface GPUInternalError extends GPUError {}

declare var GPU: { prototype: GPU; new (): never };
declare var GPUAdapter: { prototype: GPUAdapter; new (): never };
declare var GPUDevice: { prototype: GPUDevice; new (): never };
declare var GPUQueue: { prototype: GPUQueue; new (): never };
declare var GPUBuffer: { prototype: GPUBuffer; new (): never };
declare var GPUShaderModule: { prototype: GPUShaderModule; new (): never };
declare var GPUBindGroupLayout: { prototype: GPUBindGroupLayout; new (): never };
declare var GPUBindGroup: { prototype: GPUBindGroup; new (): never };
declare var GPUComputePipeline: { prototype: GPUComputePipeline; new (): never };
declare var GPUCommandBuffer: { prototype: GPUCommandBuffer; new (): never };
declare var GPUCommandEncoder: { prototype: GPUCommandEncoder; new (): never };
declare var GPUComputePassEncoder: { prototype: GPUComputePassEncoder; new (): never };
declare var GPUError: { prototype: GPUError; new (): never };
declare var GPUValidationError: { prototype: GPUValidationError; new (): never };
declare var GPUOutOfMemoryError: { prototype: GPUOutOfMemoryError; new (): never };
declare var GPUInternalError: { prototype: GPUInternalError; new (): never };

declare var GPUBufferUsage: {
  readonly MAP_READ: 0x0001;
  readonly MAP_WRITE: 0x0002;
  readonly COPY_SRC: 0x0004;
  readonly COPY_DST: 0x0008;
  readonly INDEX: 0x0010;
  readonly VERTEX: 0x0020;
  readonly UNIFORM: 0x0040;
  readonly STORAGE: 0x0080;
  readonly INDIRECT: 0x0100;
  readonly QUERY_RESOLVE: 0x0200;
};

declare var GPUMapMode: {
  readonly READ: 0x0001;
  readonly WRITE: 0x0002;
};
