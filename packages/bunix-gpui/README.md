# bunix-gpui

GPUI Fast (`gpui-fast` 0.1.19, the crates.io release that `vendor/nsh` also pins) behind a
small C ABI, driven from Bun with `bun:ffi`. First slice: a headless window with a text label
and a pressable square. A press calls back into JavaScript, and the frame can be read back as
RGBA8 pixels.

Files:
- `src/lib.rs`: the C ABI (cdylib `bunix_gpui`).
- `src/index.ts`: `openGpui()` over `bun:ffi`; finds `target/release` or `target/debug` next to the package, or `BUNIX_GPUI_LIB`.
- `test/render.test.ts`: real rendering and press tests, exact pixel values.

Build (needs the Rust toolchain and a Linux GPU path that wgpu accepts, or it skips):

```sh
cargo build --release
bun test
```

The headless renderer is wgpu's; there is no window on screen. `cargo build` creates `Cargo.lock`
for the workspace-less crate, which is committed.

Example:

```ts
import { openGpui } from "./src/index";

let presses = 0;
const window = openGpui({ width: 128, height: 128, onPress: () => { presses += 1; } });
window.press(40, 40); // inside the green square, calls onPress
const rgba = window.frame(); // 128 * 128 * 4 bytes, top-left origin
console.log(presses, rgba.slice(0, 4)); // 1 Uint8Array(4) [ 32, 32, 32, 255 ]
window.close();
```

C ABI (ABI version 1): `bunix_gpui_abi_version`, `bunix_gpui_open`, `bunix_gpui_press`,
`bunix_gpui_frame`, `bunix_gpui_free`, `bunix_gpui_close`. Each fallible call returns a status
(0 ok, 1 invalid argument, 2 no renderer, 3 GPUI error, 4 caught panic); details go to stderr.
Session calls must come from the thread that opened the session.
