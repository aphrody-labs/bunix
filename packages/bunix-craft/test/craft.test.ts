import { afterAll, expect, test } from "bun:test";
import { inflateSync } from "node:zlib";
import { openCraft, type Craft } from "../src/index.ts";

const craft: Craft = openCraft();
afterAll(() => craft.close());

const sampleZip = await Bun.file(`${import.meta.dir}/fixtures/sample.zip`).bytes();

test("identify names a PNG the library encoded and a ZIP file read from disk", () => {
  const png = craft.encodePng(1, 1, new Uint8Array([1, 2, 3, 255]));
  expect(craft.identify(png)).toEqual({ mime: "image/png", extension: "png" });
  expect(craft.identify(sampleZip)).toEqual({ mime: "application/zip", extension: "zip" });
  expect(craft.identify(new Uint8Array([1, 2, 3, 4]))).toBeNull();
});

test("zipEntries lists the real archive's names, folders and sizes", () => {
  expect(craft.zipEntries(sampleZip)).toEqual([
    { name: "docs/", isDir: true, size: 0, compressedSize: 0 },
    { name: "docs/readme.txt", isDir: false, size: 320, compressedSize: 24 },
    { name: "logo.bin", isDir: false, size: 256, compressedSize: 256 },
  ]);
});

test("zipEntries rejects bytes that are not an archive", () => {
  expect(() => craft.zipEntries(new TextEncoder().encode("plain text, not a zip"))).toThrow(/not a ZIP archive/);
});

test("encodePng writes a PNG whose inflated, unfiltered pixels equal the input", () => {
  const width = 4;
  const height = 3;
  const rgba = Uint8Array.from({ length: width * height * 4 }, (_, i) => (i * 37) & 255);
  const png = craft.encodePng(width, height, rgba);

  const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
  const ihdr = 8 + 8; // signature, then the IHDR chunk header
  expect(view.getUint32(ihdr, false)).toBe(width);
  expect(view.getUint32(ihdr + 4, false)).toBe(height);
  expect([png[ihdr + 8], png[ihdr + 9]]).toEqual([8, 6]); // 8-bit RGBA

  const idat: Uint8Array[] = [];
  for (let at = 8; at < png.byteLength;) {
    const length = view.getUint32(at, false);
    const type = new TextDecoder().decode(png.subarray(at + 4, at + 8));
    if (type === "IDAT") idat.push(png.subarray(at + 8, at + 8 + length));
    at += 12 + length;
  }
  const raw = inflateSync(Buffer.concat(idat));
  expect(unfilter(new Uint8Array(raw), width, height)).toEqual(rgba);
});

test("encodePng rejects a sample count that does not match the size", () => {
  expect(() => craft.encodePng(2, 2, new Uint8Array(4))).toThrow(/sample bytes/);
});

/** PNG scanline filters (RFC 2083 section 6), applied to 4-byte pixels. */
function unfilter(raw: Uint8Array, width: number, height: number): Uint8Array {
  const bpp = 4;
  const stride = width * bpp;
  const out = new Uint8Array(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const src = y * (stride + 1) + 1;
    for (let x = 0; x < stride; x++) {
      const cur = raw[src + x];
      const left = x >= bpp ? out[y * stride + x - bpp] : 0;
      const up = y > 0 ? out[(y - 1) * stride + x] : 0;
      const upLeft = y > 0 && x >= bpp ? out[(y - 1) * stride + x - bpp] : 0;
      const pred =
        filter === 0
          ? 0
          : filter === 1
            ? left
            : filter === 2
              ? up
              : filter === 3
                ? Math.floor((left + up) / 2)
                : paeth(left, up, upLeft);
      out[y * stride + x] = (cur + pred) & 255;
    }
  }
  return out;
}

function paeth(a: number, b: number, c: number): number {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}
