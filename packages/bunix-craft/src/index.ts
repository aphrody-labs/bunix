import { dlopen, toArrayBuffer } from "bun:ffi";
import { existsSync } from "node:fs";
import { join } from "node:path";

export interface SniffedKind {
  mime: string;
  extension: string;
}

export interface ZipEntry {
  name: string;
  isDir: boolean;
  /** Declared uncompressed size in bytes. */
  size: number;
  compressedSize: number;
}

export interface Craft {
  /** Names the format of `bytes` from its leading bytes, or null when no signature matches. */
  identify(bytes: Uint8Array): SniffedKind | null;
  /** Lists a ZIP archive's entries from its central directory. Throws if the archive is not readable. */
  zipEntries(bytes: Uint8Array): ZipEntry[];
  /** Encodes RGBA8 pixels (`width * height * 4` bytes, row by row) as a PNG. */
  encodePng(width: number, height: number, rgba: Uint8Array): Uint8Array;
  close(): void;
}

const LIBRARY_NAME =
  process.platform === "win32"
    ? "bunix_craft.dll"
    : process.platform === "darwin"
      ? "libbunix_craft.dylib"
      : "libbunix_craft.so";

/** `BUNIX_CRAFT_LIB` if set, else the release or debug build under this package's `target/`. */
export function resolveLibrary(): string {
  const override = process.env.BUNIX_CRAFT_LIB;
  if (override) return override;
  const candidates = ["release", "debug"].map(profile => join(import.meta.dir, "..", "target", profile, LIBRARY_NAME));
  const found = candidates.find(path => existsSync(path));
  if (!found) {
    throw new Error(
      `bunix-craft: ${LIBRARY_NAME} not found; run \`cargo build --release\` in the package (searched ${candidates.join(", ")})`,
    );
  }
  return found;
}

const STATUS_OK = 0;

export function openCraft(libraryPath: string = resolveLibrary()): Craft {
  const { symbols, close } = dlopen(libraryPath, {
    bunix_craft_abi_version: { args: [], returns: "u32" },
    bunix_craft_call: {
      args: ["ptr", "usize", "ptr", "usize", "ptr", "ptr"],
      returns: "i32",
    },
    bunix_craft_free: { args: ["ptr", "usize"], returns: "void" },
  });

  if (symbols.bunix_craft_abi_version() !== 1) {
    close();
    throw new Error(`bunix-craft: ${libraryPath} has an unsupported ABI version`);
  }

  // Status 0 is the result; any other status is a UTF-8 message. Both are copied out and freed.
  const call = (op: string, data: Uint8Array): Uint8Array => {
    const opBytes = new TextEncoder().encode(op);
    const outPtr = new BigUint64Array(1);
    const outLen = new BigUint64Array(1);
    const status = symbols.bunix_craft_call(opBytes, opBytes.byteLength, data, data.byteLength, outPtr, outLen);
    const address = Number(outPtr[0]);
    const len = Number(outLen[0]);
    const output = new Uint8Array(toArrayBuffer(address, 0, len)).slice();
    symbols.bunix_craft_free(address, len);
    if (status !== STATUS_OK) {
      throw new Error(`bunix-craft ${op} failed with status ${status}: ${new TextDecoder().decode(output)}`);
    }
    return output;
  };

  const decodeJson = <T>(bytes: Uint8Array): T => JSON.parse(new TextDecoder().decode(bytes)) as T;

  return {
    identify: bytes => decodeJson<SniffedKind | null>(call("sniff", bytes)),
    zipEntries: bytes => decodeJson<ZipEntry[]>(call("zip.list", bytes)),
    encodePng: (width, height, rgba) => {
      const input = new Uint8Array(8 + rgba.byteLength);
      const header = new DataView(input.buffer);
      header.setUint32(0, width, true);
      header.setUint32(4, height, true);
      input.set(rgba, 8);
      return call("png.encode", input);
    },
    close,
  };
}

