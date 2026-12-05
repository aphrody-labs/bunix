import * as b from "../../codegen/bindgen-lib.ts";

/** WebGPU (https://www.w3.org/TR/webgpu/): the classes of the compute slice. Promise results reject. */
const promise = b.any.returning("Promise");
const method = { capability: "js", throws: true, passThis: true } as const;
const rejecting = { ...method, rejects: true, returns: promise } as const;
const webIDL = { webIDL: true } as const;

const label = b.string.usv.optional;
const size = b.u64.enforceRange();
const usage = b.u32.enforceRange();

export const GPUAdapterInfo = b.dictionary(
  {
    vendor: b.string.utf8,
    architecture: b.string.utf8,
    device: b.string.utf8,
    description: b.string.utf8,
  },
  webIDL,
);

export const GPURequestAdapterOptions = b.dictionary(
  {
    powerPreference: b.string.utf8.optional,
    forceFallbackAdapter: b.bool.loose.default(false),
  },
  webIDL,
);

export const GPUDeviceDescriptor = b.dictionary(
  {
    label,
    requiredFeatures: b.jsArray.optional,
    requiredLimits: b.any.optional,
  },
  webIDL,
);

export const GPUBufferDescriptor = b.dictionary(
  {
    size,
    usage,
    mappedAtCreation: b.bool.loose.default(false),
    label,
  },
  webIDL,
);

export const GPUShaderModuleDescriptor = b.dictionary({ code: b.string.usv, label }, webIDL);

export const GPUBufferBinding = b.dictionary(
  {
    buffer: b.any,
    offset: b.u64.enforceRange().default(0),
    size: b.u64.enforceRange().optional,
  },
  webIDL,
);

export const GPUBindGroupEntry = b.dictionary(
  {
    binding: b.u32.enforceRange(),
    resource: GPUBufferBinding,
  },
  webIDL,
);

export const GPUBindGroupDescriptor = b.dictionary(
  {
    layout: b.any,
    entries: b.array(GPUBindGroupEntry),
    label,
  },
  webIDL,
);

export const GPUProgrammableStage = b.dictionary(
  {
    module: b.any,
    entryPoint: b.string.usv.optional,
    constants: b.any.optional,
  },
  webIDL,
);

export const GPUComputePipelineDescriptor = b.dictionary(
  {
    layout: b.string.utf8,
    compute: GPUProgrammableStage,
    label,
  },
  webIDL,
);

export const GPUCommandEncoderDescriptor = b.dictionary({ label }, webIDL);

export const GPUCommandBufferDescriptor = b.dictionary({ label }, webIDL);

export const GPUComputePassDescriptor = b.dictionary(
  {
    label,
    timestampWrites: b.any.optional,
  },
  webIDL,
);

/**
 * `GPUError` and the three errors that extend it. They are made by the runtime, and their constructors throw
 * `Illegal constructor` (not implemented: `new GPUValidationError(message)`).
 */
export const GPUError = b.class({
  rustPath: "crate::webgpu::GPUError",
  construct: "illegal",
  proto: {
    message: { getter: b.string.utf8, passThis: true },
  },
});

export const GPUValidationError = b.class({ extends: GPUError, construct: "illegal" });

export const GPUOutOfMemoryError = b.class({ extends: GPUError, construct: "illegal" });

export const GPUInternalError = b.class({ extends: GPUError, construct: "illegal" });

export const GPU = b.class({
  rustPath: "crate::webgpu::GPU",
  construct: "illegal",
  proto: {
    requestAdapter: { args: { options: GPURequestAdapterOptions.default({}) }, ...rejecting },
  },
});

export const GPUDevice = b.class({
  rustPath: "crate::webgpu::GPUDevice",
  construct: "illegal",
  proto: {
    queue: { getter: b.any, cache: true, capability: "js", throws: true, passThis: true },
    createBuffer: { args: { descriptor: GPUBufferDescriptor }, returns: b.any, ...method },
    createShaderModule: { args: { descriptor: GPUShaderModuleDescriptor }, returns: b.any, ...method },
    createBindGroup: { args: { descriptor: GPUBindGroupDescriptor }, returns: b.any, ...method },
    createComputePipeline: { args: { descriptor: GPUComputePipelineDescriptor }, returns: b.any, ...method },
    createCommandEncoder: { args: { descriptor: GPUCommandEncoderDescriptor.default({}) }, returns: b.any, ...method },
    pushErrorScope: { args: { filter: b.string.utf8 }, ...method },
    popErrorScope: { args: {}, ...rejecting },
    destroy: { args: {}, ...method },
  },
});

export const GPUAdapter = b.class({
  rustPath: "crate::webgpu::GPUAdapter",
  construct: "illegal",
  proto: {
    requestDevice: { args: { descriptor: GPUDeviceDescriptor.default({}) }, ...rejecting },
    limits: { getter: b.record(b.u64), ...method },
    info: { getter: GPUAdapterInfo, ...method },
  },
});

export const GPUQueue = b.class({
  rustPath: "crate::webgpu::GPUQueue",
  construct: "illegal",
  proto: {
    submit: { args: { commandBuffers: b.jsArray }, ...method },
    writeBuffer: {
      args: {
        buffer: b.any,
        bufferOffset: size,
        data: b.bufferSource,
        dataOffset: size.optional,
        size: size.optional,
      },
      ...method,
    },
    onSubmittedWorkDone: { args: {}, ...rejecting },
  },
});

export const GPUBuffer = b.class({
  rustPath: "crate::webgpu::GPUBuffer",
  construct: "illegal",
  internalFields: { mappedRanges: b.any },
  proto: {
    size: { getter: size, ...method },
    usage: { getter: usage, ...method },
    mapState: { getter: b.string.utf8, ...method },
    mapAsync: {
      args: {
        mode: b.u32.enforceRange(),
        offset: b.u64.enforceRange().default(0),
        size: b.u64.enforceRange().optional,
      },
      ...rejecting,
    },
    getMappedRange: {
      args: { offset: b.u64.enforceRange().default(0), size: b.u64.enforceRange().optional },
      returns: b.any,
      capability: "js",
      throws: true,
      passThis: true,
    },
    unmap: { args: {}, ...method },
    destroy: { args: {}, ...method },
  },
});

export const GPUShaderModule = b.class({
  rustPath: "crate::webgpu::GPUShaderModule",
  construct: "illegal",
  proto: {},
});

export const GPUBindGroupLayout = b.class({
  rustPath: "crate::webgpu::GPUBindGroupLayout",
  construct: "illegal",
  proto: {},
});

export const GPUBindGroup = b.class({
  rustPath: "crate::webgpu::GPUBindGroup",
  construct: "illegal",
  proto: {},
});

export const GPUComputePipeline = b.class({
  rustPath: "crate::webgpu::GPUComputePipeline",
  construct: "illegal",
  proto: {
    getBindGroupLayout: { args: { index: b.u32.enforceRange() }, returns: b.any, ...method },
  },
});

export const GPUCommandBuffer = b.class({
  rustPath: "crate::webgpu::GPUCommandBuffer",
  construct: "illegal",
  proto: {},
});

export const GPUCommandEncoder = b.class({
  rustPath: "crate::webgpu::GPUCommandEncoder",
  construct: "illegal",
  proto: {
    beginComputePass: {
      args: { descriptor: GPUComputePassDescriptor.default({}) },
      returns: b.any,
      ...method,
    },
    copyBufferToBuffer: {
      args: {
        source: b.any,
        sourceOffset: size,
        destination: b.any,
        destinationOffset: size,
        size,
      },
      ...method,
    },
    finish: { args: { descriptor: GPUCommandBufferDescriptor.default({}) }, returns: b.any, ...method },
  },
});

export const GPUComputePassEncoder = b.class({
  rustPath: "crate::webgpu::GPUComputePassEncoder",
  construct: "illegal",
  proto: {
    setPipeline: { args: { pipeline: b.any }, ...method },
    setBindGroup: {
      args: {
        index: b.u32.enforceRange(),
        bindGroup: b.any,
        dynamicOffsets: b.array(b.u32.enforceRange()).optional,
      },
      ...method,
    },
    dispatchWorkgroups: {
      args: {
        workgroupCountX: b.u32.enforceRange(),
        workgroupCountY: b.u32.enforceRange().default(1),
        workgroupCountZ: b.u32.enforceRange().default(1),
      },
      ...method,
    },
    end: { args: {}, ...method },
  },
});

export const GPUBufferUsage = b.class({
  rustPath: "crate::webgpu::GPUBufferUsage",
  construct: "illegal",
  static: {
    MAP_READ: { constant: 0x0001 },
    MAP_WRITE: { constant: 0x0002 },
    COPY_SRC: { constant: 0x0004 },
    COPY_DST: { constant: 0x0008 },
    INDEX: { constant: 0x0010 },
    VERTEX: { constant: 0x0020 },
    UNIFORM: { constant: 0x0040 },
    STORAGE: { constant: 0x0080 },
    INDIRECT: { constant: 0x0100 },
    QUERY_RESOLVE: { constant: 0x0200 },
  },
});

export const GPUMapMode = b.class({
  rustPath: "crate::webgpu::GPUMapMode",
  construct: "illegal",
  static: {
    READ: { constant: 0x0001 },
    WRITE: { constant: 0x0002 },
  },
});

