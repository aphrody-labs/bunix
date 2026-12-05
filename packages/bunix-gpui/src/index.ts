import { existsSync } from "node:fs";
import { join } from "node:path";
import { dlopen, FFIType, JSCallback, ptr, toArrayBuffer, type Pointer } from "bun:ffi";

/** ABI version this binding was written against; `openGpui` refuses any other library. */
export const ABI_VERSION = 1;

/** Status codes returned by the native library (see src/lib.rs). */
export const Status = {
  ok: 0,
  invalidArgument: 1,
  noRenderer: 2,
  gpuiError: 3,
  panic: 4,
} as const;

export class GpuiError extends Error {
  readonly status: number;
  constructor(call: string, status: number) {
    super(`${call} failed with status ${status} (details are on stderr)`);
    this.name = "GpuiError";
    this.status = status;
  }
}

const libraryName =
  { linux: "libbunix_gpui.so", darwin: "libbunix_gpui.dylib", win32: "bunix_gpui.dll" }[
    process.platform as "linux" | "darwin" | "win32"
  ] ?? "libbunix_gpui.so";

/**
 * Finds the built library: `BUNIX_GPUI_LIB` if set, else `target/release` or `target/debug`
 * next to this package.
 */
export function findLibrary(): string {
  const fromEnv = process.env.BUNIX_GPUI_LIB;
  if (fromEnv) return fromEnv;
  const root = join(import.meta.dir, "..");
  for (const profile of ["release", "debug"]) {
    const candidate = join(root, "target", profile, libraryName);
    if (existsSync(candidate)) return candidate;
  }
  throw new Error(`bunix-gpui: ${libraryName} not found; run \`cargo build --release\` in ${root}`);
}

const lib = dlopen(findLibrary(), {
  bunix_gpui_abi_version: { args: [], returns: FFIType.u32 },
  bunix_gpui_open: { args: [FFIType.u32, FFIType.u32, FFIType.ptr, FFIType.ptr], returns: FFIType.i32 },
  bunix_gpui_press: { args: [FFIType.ptr, FFIType.f32, FFIType.f32], returns: FFIType.i32 },
  bunix_gpui_frame: { args: [FFIType.ptr, FFIType.ptr, FFIType.ptr], returns: FFIType.i32 },
  bunix_gpui_free: { args: [FFIType.ptr, "usize"], returns: FFIType.void },
  bunix_gpui_close: { args: [FFIType.ptr], returns: FFIType.i32 },
});

const abi = lib.symbols.bunix_gpui_abi_version();
if (abi !== ABI_VERSION) {
  throw new Error(`bunix-gpui: library ABI ${abi} does not match binding ABI ${ABI_VERSION}`);
}

function check(call: string, status: number): void {
  if (status !== Status.ok) throw new GpuiError(call, status);
}

export interface GpuiWindowOptions {
  width: number;
  height: number;
  /** Called synchronously by `press` when the pressable square is pressed. */
  onPress: () => void;
}

export interface GpuiWindow {
  /** Presses and releases the left button at (x, y) in window pixels. */
  press(x: number, y: number): void;
  /** Renders the current frame; RGBA8, `width * height * 4` bytes, row-major from the top-left. */
  frame(): Uint8Array;
  close(): void;
}

/** Opens a headless GPUI window on the calling thread. Throws `GpuiError` on failure. */
export function openGpui(options: GpuiWindowOptions): GpuiWindow {
  const { width, height, onPress } = options;
  // shortcut: one JSCallback per window, released by close(); a press runs it synchronously.
  const callback = new JSCallback(onPress, { args: [], returns: FFIType.void });
  const outSession = new BigUint64Array(1);
  let status: number;
  try {
    status = lib.symbols.bunix_gpui_open(width, height, callback.ptr, ptr(outSession));
  } catch (error) {
    callback.close();
    throw error;
  }
  if (status !== Status.ok) {
    callback.close();
    throw new GpuiError("bunix_gpui_open", status);
  }
  const session = outSession[0] as unknown as Pointer;
  let closed = false;

  return {
    press(x, y) {
      if (closed) throw new Error("bunix-gpui: window is closed");
      check("bunix_gpui_press", lib.symbols.bunix_gpui_press(session, x, y));
    },
    frame() {
      if (closed) throw new Error("bunix-gpui: window is closed");
      const outPtr = new BigUint64Array(1);
      const outLen = new BigUint64Array(1);
      check("bunix_gpui_frame", lib.symbols.bunix_gpui_frame(session, ptr(outPtr), ptr(outLen)));
      const address = outPtr[0] as unknown as Pointer;
      const length = Number(outLen[0]);
      // Copy out of native memory before freeing it.
      const pixels = new Uint8Array(toArrayBuffer(address, 0, length)).slice();
      lib.symbols.bunix_gpui_free(address, length);
      return pixels;
    },
    close() {
      if (closed) return;
      closed = true;
      try {
        check("bunix_gpui_close", lib.symbols.bunix_gpui_close(session));
      } finally {
        callback.close();
      }
    },
  };
}
