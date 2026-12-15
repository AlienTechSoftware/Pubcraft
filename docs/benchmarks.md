# Large-Publication Benchmarks

Measured performance envelope for `pubcraft-core` across three large-publication workloads at small, medium, and large scales.

## How to reproduce

Run the full benchmark suite in `--release` mode (each scenario runs in an isolated child process so the decoded picture cache and OS peak working set / RSS are uncontaminated):

```bash
cargo run --release -p pubcraft-core --example bench_large
```

Run a single scenario in-process:

```bash
cargo run --release -p pubcraft-core --example bench_large -- --only pages large
```

Run the fast smoke test for the workload builders:

```bash
cargo test -p pubcraft-core --test bench_smoke
```

Benchmark source: [bench_large.rs](../crates/core/examples/bench_large.rs), [workloads.rs](../crates/core/examples/bench_large/workloads.rs), and [bench_smoke.rs](../crates/core/tests/bench_smoke.rs).

## Environment

- **OS:** Windows 11 (`Microsoft Windows NT 10.0.26300.0`, `x86_64`)
- **CPU:** `Intel64 Family 6 Model 191 Stepping 2, GenuineIntel` (20 logical CPUs)
- **Toolchain:** `rustc 1.99.0 (b940084d7 2026-09-28)`
- **Build profile:** `--release` (`opt-level = 3`, `lto = "thin"`)
- **Date measured:** 2026-12-15

## Workloads & Methodology

1. **Many pages** (`25`, `100`, `250` US Letter pages): each page contains a heading, two 90-word hyphenated body columns, a rounded accent rectangle, a 4x3 table, and a vector placeholder picture frame, plus a shared Master A header/footer with page numbers.
2. **Long linked stories** (`10`, `40`, `100` linked text frames, 1 frame per page): a single continuous hyphenated story (`750` words per frame: `7,500`, `30,000`, and `75,000` words total) linked end-to-end via `Publication::link_boxes`.
3. **Many images** (`20`, `60`, `150` unique embedded `640x480` JPEG plates, quality 82, 4 per page across `5`, `15`, and `38` pages): each image is generated deterministically with distinct pixel content and stored as `ImageBytes` (base64-encoded inside `.pubx`).

Before timing each scenario, a single template page (`TemplateKind::Newsletter`) is rendered once to warm up the process-wide system font catalog (`FontDb`) so per-page navigation reflects steady-state rendering rather than one-time startup font scanning.

For each scenario, the benchmark measures:

- **`.pubx` Size / Save / Open:** `store::save` to a temporary `.pubx` file, on-disk byte size, and `store::open`.
- **Nav Scene (ms/pg) & Nav Total (ms/pg):** average per-page cost across up to 20 evenly-spaced pages using a fresh `Renderer::new(&doc, RenderOptions { on_screen: true, ..Default::default() })` per page switch (matching the window canvas in `src/canvas.rs`), measuring `Renderer::page` (`Nav Scene`) and `Renderer::page` + `raster::render` at 96 DPI (`Nav Total`).
- **Warm Scene (ms/pg):** average `Renderer::page` time across the same sampled pages using a single shared `Renderer` (reusing cached `Chain` layouts).
- **PDF Export:** `pdf::export(&doc)` wall time and output size.
- **Peak Memory:** process `PeakWorkingSet64` queried via Windows `Get-Process` at the end of the isolated worker process (on Linux `/proc/self/status` `VmHWM` is used; on macOS `ps -o rss=`).

## Measured Results

| Workload | Size | Scale | Pages | .pubx Size | Save (ms) | Open (ms) | Nav Scene (ms/pg) | Nav Total (ms/pg) | Warm Scene (ms/pg) | PDF Export (ms) | PDF Size | Peak Memory |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Many pages | small | 25 | 25 | 147.4 KiB (150973 B) | 4.2 | 8.1 | 1.33 | 25.04 | 1.32 | 58.6 | 200.7 KiB | 52.16 MiB |
| Many pages | medium | 100 | 100 | 586.5 KiB (600535 B) | 6.8 | 8.8 | 2.05 | 34.97 | 1.38 | 219.0 | 741.3 KiB | 54.22 MiB |
| Many pages | large | 250 | 250 | 1.43 MiB (1502219 B) | 10.1 | 9.8 | 1.73 | 23.15 | 0.80 | 320.2 | 1.78 MiB | 57.08 MiB |
| Long linked stories | small | 10 | 10 | 84.9 KiB (86938 B) | 1.7 | 5.1 | 19.78 | 59.66 | 2.06 | 45.7 | 65.1 KiB | 56.40 MiB |
| Long linked stories | medium | 40 | 40 | 335.4 KiB (343452 B) | 2.2 | 8.7 | 69.50 | 105.61 | 5.06 | 160.6 | 194.4 KiB | 76.83 MiB |
| Long linked stories | large | 100 | 100 | 837.4 KiB (857530 B) | 3.8 | 7.2 | 131.29 | 159.56 | 6.34 | 212.2 | 453.3 KiB | 114.65 MiB |
| Many images | small | 20 | 5 | 2.98 MiB (3126839 B) | 13.2 | 8.8 | 8.64 | 20.25 | 0.23 | 6.7 | 2.26 MiB | 104.83 MiB |
| Many images | medium | 60 | 15 | 8.94 MiB (9369899 B) | 19.2 | 12.8 | 9.82 | 23.86 | 0.17 | 16.1 | 6.72 MiB | 218.12 MiB |
| Many images | large | 150 | 38 | 22.28 MiB (23364592 B) | 44.0 | 28.0 | 10.62 | 24.78 | 0.18 | 247.8 | 16.74 MiB | 393.08 MiB |

## Observations

- **Page count scaling (`Many pages`):** `.pubx` serialization, open, and PDF export scale linearly and remain fast at 250 pages (`10.1 ms` save, `9.8 ms` open, `320.2 ms` PDF export, `57.08 MiB` peak working set). Steady-state per-page navigation stays roughly constant (`23–35 ms/page`, dominated by 96 DPI software rasterization rather than document size).
- **Linked-story chain re-layout (`Long linked stories`):** When `Renderer::new` is instantiated on every page switch, `Nav Scene` grows linearly with chain length (`19.78 ms/pg` at 10 frames -> `131.29 ms/pg` at 100 frames / 75,000 words) because the entire story chain is recomposed from frame 0 on each page render. Reusing a single `Renderer` (`Warm Scene`, or `SheetRenderer` during PDF export) drops scene construction to `2.06–6.34 ms/page` and exports the full 100-page linked story to PDF in `212.2 ms`.
- **Embedded images (`Many images`):** `.pubx` files grow linearly with base64-encoded JPEG payloads (`22.28 MiB` for 150 images), while save (`44.0 ms`) and open (`28.0 ms`) remain sub-50 ms. Peak working set grows with decoded RGBA8 pixel buffers (`~1.17 MiB` per `640x480` image plus export buffers, reaching `393.08 MiB` at 150 images; `crates/core/src/picture.rs` caps the decoded pixel cache at `384 MiB`). Note that in the 20-image (5-page) and 60-image (15-page) runs, the 20-sample navigation pass warmed `picture::cache()` for all pages before PDF export, whereas in the 150-image (38-page) run 20 sampled pages touched 80 of 150 images, leaving 70 JPEGs to decode during `pdf::export` (`247.8 ms`).
