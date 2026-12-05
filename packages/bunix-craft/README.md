# bunix-craft

`bun:ffi` binding over craft-libs: file sniffing (`craft-sniff`), ZIP listing (`craft-zip`) and PNG encoding (`craft-png`), called from Bun in-process through a C ABI (`src/lib.rs`).

## Build

```sh
cargo build --release   # produces target/release/libbunix_craft.so (.dylib / .dll)
bun test                # runs against the release build
```

The crates are path dependencies on `vendor/craft-libs` (submodule, branch `bunix`). `BUNIX_CRAFT_LIB` overrides the library path.

## Example

```ts
import { openCraft } from "./src/index.ts";

const craft = openCraft();
const png = craft.encodePng(2, 1, new Uint8Array([255, 0, 0, 255, 0, 0, 255, 255]));
console.log(craft.identify(png)); // { mime: "image/png", extension: "png" }
console.log(craft.zipEntries(await Bun.file("archive.zip").bytes()));
craft.close();
```

## C ABI

- `uint32_t bunix_craft_abi_version(void)` returns 1.
- `int32_t bunix_craft_call(op, op_len, data, data_len, uint8_t **out_ptr, size_t *out_len)` runs op `sniff`, `zip.list` or `png.encode`. Status 0 is the result (JSON, or PNG bytes); 1 bad argument, 2 unknown op, 3 rejected input, 4 panic. Non-zero status returns a UTF-8 message.
- `void bunix_craft_free(uint8_t *ptr, size_t len)` frees the output of `bunix_craft_call`; the library owns the buffer until then.
