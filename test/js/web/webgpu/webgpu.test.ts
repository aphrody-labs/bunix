import { expect, test } from "bun:test";
import { bunEnv, bunExe } from "harness";

/** Fails, with the reason, when the machine has no WebGPU adapter: a skipped GPU test would look like a pass. */
async function requireDevice(): Promise<GPUDevice> {
  const adapter = await navigator.gpu.requestAdapter();
  if (!adapter) throw new Error("no WebGPU adapter: this test needs one (Vulkan, Metal or D3D12)");
  return await adapter.requestDevice();
}

const COMPUTE_ADD = `
@group(0) @binding(0) var<storage, read> a: array<f32>;
@group(0) @binding(1) var<storage, read> b: array<f32>;
@group(0) @binding(2) var<storage, read_write> out: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  out[id.x] = a[id.x] + b[id.x];
}
`;

test("compute shader adds two Float32Arrays on the GPU and reads the result back", async () => {
  const device = await requireDevice();
  const n = 64;
  const a = new Float32Array(n).map((_, i) => i);
  const b = new Float32Array(n).map((_, i) => i * 2);
  const size = n * 4;
  const storage = GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST | GPUBufferUsage.COPY_SRC;
  const bufferA = device.createBuffer({ size, usage: storage });
  const bufferB = device.createBuffer({ size, usage: storage });
  const bufferOut = device.createBuffer({ size, usage: storage });
  const readback = device.createBuffer({ size, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
  device.queue.writeBuffer(bufferA, 0, a);
  device.queue.writeBuffer(bufferB, 0, b);

  const module = device.createShaderModule({ code: COMPUTE_ADD });
  const pipeline = device.createComputePipeline({ layout: "auto", compute: { module, entryPoint: "main" } });
  const bindGroup = device.createBindGroup({
    layout: pipeline.getBindGroupLayout(0),
    entries: [
      { binding: 0, resource: { buffer: bufferA } },
      { binding: 1, resource: { buffer: bufferB } },
      { binding: 2, resource: { buffer: bufferOut } },
    ],
  });

  const encoder = device.createCommandEncoder();
  const pass = encoder.beginComputePass();
  pass.setPipeline(pipeline);
  pass.setBindGroup(0, bindGroup);
  pass.dispatchWorkgroups(1);
  pass.end();
  encoder.copyBufferToBuffer(bufferOut, 0, readback, 0, size);
  device.queue.submit([encoder.finish()]);

  await readback.mapAsync(GPUMapMode.READ);
  const result = new Float32Array(readback.getMappedRange().slice(0));
  readback.unmap();
  for (let i = 0; i < n; i++) {
    expect(result[i]).toBe(a[i] + b[i]);
  }
});

test("a WGSL syntax error is a GPUValidationError from popErrorScope", async () => {
  const device = await requireDevice();
  device.pushErrorScope("validation");
  device.createShaderModule({ code: "@compute @workgroup_size(1) fn main( { }" });
  const error = await device.popErrorScope();
  expect(error).toBeInstanceOf(GPUValidationError);
  expect(error!.message.length).toBeGreaterThan(0);
});

test("the ArrayBuffer of a mapped range is detached by unmap", async () => {
  const device = await requireDevice();
  const buffer = device.createBuffer({ size: 16, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
  await buffer.mapAsync(GPUMapMode.READ);
  const range = buffer.getMappedRange();
  expect(range.byteLength).toBe(16);
  buffer.unmap();
  expect(range.detached).toBe(true);
  expect(range.byteLength).toBe(0);
});

test("the process exits by itself once the mapAsync promise settles", async () => {
  await using proc = Bun.spawn({
    cmd: [
      bunExe(),
      "-e",
      `const adapter = await navigator.gpu.requestAdapter();
       if (!adapter) throw new Error("no WebGPU adapter");
       const device = await adapter.requestDevice();
       const buffer = device.createBuffer({ size: 4, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
       await buffer.mapAsync(GPUMapMode.READ);
       console.log(buffer.mapState);`,
    ],
    env: bunEnv,
    stdout: "pipe",
    stderr: "pipe",
  });
  const [stdout, stderr, exitCode] = await Promise.all([proc.stdout.text(), proc.stderr.text(), proc.exited]);
  expect(stdout).toBe("mapped\n");
  expect(stderr).toBe("");
  expect(proc.signalCode).toBeNull();
  expect(exitCode).toBe(0);
});
