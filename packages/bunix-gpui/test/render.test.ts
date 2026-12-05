import { expect, test } from "bun:test";
import { GpuiError, Status, openGpui } from "../src/index";

const width = 128;
const height = 128;

function probeRenderer(): boolean {
  try {
    openGpui({ width: 1, height: 1, onPress: () => {} }).close();
    return true;
  } catch (error) {
    if (error instanceof GpuiError && error.status === Status.noRenderer) {
      console.warn("bunix-gpui: no headless GPU renderer on this machine, render tests skipped");
      return false;
    }
    throw error;
  }
}

const hasRenderer = probeRenderer();

function pixel(frame: Uint8Array, x: number, y: number): number[] {
  const offset = (y * width + x) * 4;
  return [frame[offset], frame[offset + 1], frame[offset + 2], frame[offset + 3]];
}

test("rejects a zero-sized window with the native invalid-argument status", () => {
  let thrown: unknown;
  try {
    openGpui({ width: 0, height: 10, onPress: () => {} });
  } catch (error) {
    thrown = error;
  }
  expect(thrown).toBeInstanceOf(GpuiError);
  expect((thrown as GpuiError).status).toBe(Status.invalidArgument);
});

test.skipIf(!hasRenderer)("renders the button and label, and a press on the button calls JavaScript", () => {
  let presses = 0;
  const window = openGpui({
    width,
    height,
    onPress: () => {
      presses += 1;
    },
  });
  try {
    const frame = window.frame();
    expect(frame.length).toBe(width * height * 4);

    // Background, then the green square at (16,16)-(79,79), then past its edge.
    expect(pixel(frame, 0, 0)).toEqual([32, 32, 32, 255]);
    expect(pixel(frame, 16, 16)).toEqual([0, 255, 0, 255]);
    expect(pixel(frame, 79, 79)).toEqual([0, 255, 0, 255]);
    expect(pixel(frame, 80, 80)).toEqual([32, 32, 32, 255]);

    // The label at y=100 is white text on the background: some near-white pixels in its rows.
    let whitePixels = 0;
    for (let y = 100; y < 124; y += 1) {
      for (let x = 16; x < 120; x += 1) {
        const [r, g, b] = pixel(frame, x, y);
        if (r >= 200 && g >= 200 && b >= 200) whitePixels += 1;
      }
    }
    expect(whitePixels).toBeGreaterThan(20);

    window.press(40, 40);
    expect(presses).toBe(1);
    window.press(120, 120);
    expect(presses).toBe(1);
    window.press(79, 79);
    expect(presses).toBe(2);
  } finally {
    window.close();
  }
});
