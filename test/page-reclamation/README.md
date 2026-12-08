# Preview 3 allocator page reclamation

The private [WIT](../../dlmalloc/page-reclamation.wit) defines the two
synchronous imports under `wasi-libc:allocator/page-reclamation@0.1.0`.

- At allocator initialization, `page-size()` returns the supported discard
  alignment in bytes. Zero indicates the runner has no supported discard
  page size. Each contiguous range must have at least 32 KiB after excluding
  metadata and rounding inward to page boundaries.
- After coalescing a free range, the allocator calls `discard-pages(offset,
  length)` for eligible pages. The call receives a byte range in that guest's
  allocator linear memory. Bind the backing memory to the calling guest,
  check the range against its current size and the reported alignment, and
  perform any discard before returning `true`. A declined discard returns
  `false`. A successful discard preserves access and the linear memory size.
  Complete the call without reentering the guest or leaving asynchronous
  work to touch the range after returning.

## Build and verify

Run from the wasi-libc checkout. Set `WASI_SDK` to an extracted WASI SDK 34.
Put `wasm-tools` 1.261.0 and `wasm-component-ld` 0.5.31 on `PATH`.

```sh
cmake -S . -B build/page-reclamation \
  -DTARGET_TRIPLE=wasm32-wasip3 \
  -DCMAKE_C_COMPILER="$WASI_SDK/bin/clang" \
  -DCMAKE_AR="$WASI_SDK/bin/ar" \
  -DCMAKE_NM="$WASI_SDK/bin/nm" \
  -DCMAKE_RANLIB="$WASI_SDK/bin/ranlib" \
  -DBUILTINS_LIB="$("$WASI_SDK/bin/clang" --target=wasm32-wasip3 --print-libgcc-file-name)"
cmake --build build/page-reclamation --parallel

build_dir="$PWD/build/page-reclamation"
wasm-tools component embed test/page-reclamation/guest.wit --only-custom \
  -o "$build_dir/guest-type"
"$WASI_SDK/bin/clang" --target=wasm32-wasip3 --sysroot="$build_dir/sysroot" \
  -fuse-ld="$(command -v wasm-component-ld)" -O2 -fno-builtin \
  "-DTEST_COMPONENT_TYPE=\"$build_dir/guest-type\"" \
  test/page-reclamation/guest.c -o "$build_dir/guest.wasm"
wasm-tools validate "$build_dir/guest.wasm"
wasm-tools component wit "$build_dir/guest.wasm"
cargo run --manifest-path test/page-reclamation/Cargo.toml -- "$build_dir/guest.wasm"
```

The test runner records discard requests and can accept or decline them.
It checks the exact aligned ranges, the 32 KiB minimum, reuse after the
synchronous call, and a runner with no supported discard page size.
