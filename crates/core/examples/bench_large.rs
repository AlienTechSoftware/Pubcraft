//! Large-publication performance benchmark for `pubcraft-core`.
//!
//! Run all workloads in `--release` mode (each scenario runs in an isolated child process so
//! OS peak working set / RSS and decoded picture caches are uncontaminated):
//!
//! ```bash
//! cargo run --release -p pubcraft-core --example bench_large
//! ```
//!
//! Or run a single scenario directly:
//!
//! ```bash
//! cargo run --release -p pubcraft-core --example bench_large -- --only pages small
//! ```

#[path = "bench_large/workloads.rs"]
mod workloads;

use std::hint::black_box;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use pubcraft_core::model::{PubObjectKind, Publication, TemplateKind};
use pubcraft_core::raster::{self, Target};
use pubcraft_core::render::{RenderOptions, Renderer};
use pubcraft_core::{pdf, store};

use workloads::{WorkloadKind, build_long_linked_story, build_many_images, build_many_pages};

#[derive(Clone, Debug)]
struct Metrics {
    workload: WorkloadKind,
    size_label: String,
    scale_count: usize,
    pages: usize,
    objects: usize,
    pubx_bytes: u64,
    build_ms: f64,
    save_ms: f64,
    open_ms: f64,
    nav_scene_ms_per_page: f64,
    nav_total_ms_per_page: f64,
    warm_scene_ms_per_page: f64,
    nav_samples: usize,
    pdf_ms: f64,
    pdf_bytes: usize,
    peak_mem_bytes: Option<u64>,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn sample_page_indices(page_count: usize) -> Vec<usize> {
    if page_count <= 20 {
        return (0..page_count).collect();
    }
    let samples = 20usize;
    let mut out = Vec::with_capacity(samples);
    for i in 0..samples {
        let idx = (i * (page_count - 1)) / (samples - 1);
        if out.last().copied() != Some(idx) {
            out.push(idx);
        }
    }
    out
}

fn count_objects(doc: &Publication) -> usize {
    doc.pages.iter().map(|p| p.objects.len()).sum()
}

fn count_words(doc: &Publication) -> usize {
    doc.pages
        .iter()
        .flat_map(|p| &p.objects)
        .filter_map(|o| match &o.kind {
            PubObjectKind::TextBox(t) => Some(t.text.split_whitespace().count()),
            _ => None,
        })
        .sum()
}

fn temp_pubx_path(workload: WorkloadKind, size_label: &str) -> PathBuf {
    let pid = std::process::id();
    std::env::temp_dir().join(format!("pubcraft_bench_{}_{}_{}.pubx", workload.cli_name(), size_label, pid))
}

#[cfg(target_os = "windows")]
fn peak_memory_bytes() -> Option<u64> {
    let pid = std::process::id();
    let script = format!("(Get-Process -Id {pid}).PeakWorkingSet64");
    let out = Command::new("powershell").args(["-NoProfile", "-Command", &script]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().ok()
}

#[cfg(target_os = "linux")]
fn peak_memory_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb = rest.split_whitespace().next()?.parse::<u64>().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

#[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
fn peak_memory_bytes() -> Option<u64> {
    let pid = std::process::id().to_string();
    let out = Command::new("ps").args(["-o", "rss=", "-p", &pid]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let kb = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().ok()?;
    Some(kb * 1024)
}

fn run_scenario(workload: WorkloadKind, size_label: &str, count: usize) -> Result<Metrics, String> {
    // Warm up one-time process-wide font catalog initialization so per-page navigation timings
    // measure steady-state layout/render cost rather than amortizing startup font discovery.
    let warmup_doc = Publication::from_template(TemplateKind::Newsletter);
    black_box(Renderer::new(&warmup_doc, RenderOptions { on_screen: true, ..Default::default() }).page(0));
    drop(warmup_doc);

    let t_build = Instant::now();
    let mut doc = match workload {
        WorkloadKind::Pages => build_many_pages(count),
        WorkloadKind::LinkedStory => build_long_linked_story(count),
        WorkloadKind::Images => build_many_images(count),
    };
    let build_ms = ms(t_build.elapsed());

    let pages = doc.pages.len();
    let objects = count_objects(&doc);
    let _words = count_words(&doc);

    let path = temp_pubx_path(workload, size_label);
    let t_save = Instant::now();
    store::save(&mut doc, &path)?;
    let save_ms = ms(t_save.elapsed());
    let pubx_bytes = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();

    drop(doc);

    let t_open = Instant::now();
    let opened = store::open(&path)?;
    let open_ms = ms(t_open.elapsed());
    let _ = std::fs::remove_file(&path);

    if opened.pages.len() != pages {
        return Err(format!("page count mismatch after open: {} vs {pages}", opened.pages.len()));
    }

    let samples = sample_page_indices(pages);
    let screen_scale = 96.0 / 72.0;

    // Cold per-page navigation: fresh Renderer per page switch (matches canvas.rs), scene build + 96 DPI raster.
    let mut cold_scene_total = Duration::ZERO;
    let mut cold_raster_total = Duration::ZERO;
    for &idx in &samples {
        let t_scene = Instant::now();
        let renderer = Renderer::new(&opened, RenderOptions { on_screen: true, ..Default::default() });
        let scene = renderer.page(idx);
        let scene_elapsed = t_scene.elapsed();
        cold_scene_total += scene_elapsed;

        let t_rast = Instant::now();
        let target = Target::page(&scene, screen_scale);
        let pixmap = raster::render(&scene, &target).ok_or_else(|| format!("raster::render failed on page {idx}"))?;
        black_box(pixmap);
        cold_raster_total += t_rast.elapsed();
    }

    // Warm scene traversal: single Renderer reusing laid-out chains across pages.
    let t_warm = Instant::now();
    let warm_renderer = Renderer::new(&opened, RenderOptions { on_screen: true, ..Default::default() });
    for &idx in &samples {
        let scene = warm_renderer.page(idx);
        black_box(scene);
    }
    let warm_total = t_warm.elapsed();

    let n = samples.len().max(1) as f64;
    let nav_scene_ms_per_page = ms(cold_scene_total) / n;
    let nav_total_ms_per_page = ms(cold_scene_total + cold_raster_total) / n;
    let warm_scene_ms_per_page = ms(warm_total) / n;

    let t_pdf = Instant::now();
    let pdf_bytes_vec = pdf::export(&opened).map_err(|e| format!("pdf export failed: {e}"))?;
    let pdf_ms = ms(t_pdf.elapsed());
    let pdf_bytes = pdf_bytes_vec.len();
    black_box(pdf_bytes_vec);

    let peak_mem_bytes = peak_memory_bytes();

    Ok(Metrics {
        workload,
        size_label: size_label.to_owned(),
        scale_count: count,
        pages,
        objects,
        pubx_bytes,
        build_ms,
        save_ms,
        open_ms,
        nav_scene_ms_per_page,
        nav_total_ms_per_page,
        warm_scene_ms_per_page,
        nav_samples: samples.len(),
        pdf_ms,
        pdf_bytes,
        peak_mem_bytes,
    })
}

fn encode_result_line(m: &Metrics) -> String {
    let mem = m.peak_mem_bytes.map_or_else(|| "none".to_owned(), |v| v.to_string());
    format!(
        "RESULT|{}|{}|{}|{}|{}|{}|{:.3}|{:.3}|{:.3}|{:.3}|{:.3}|{:.3}|{}|{:.3}|{}|{}",
        m.workload.cli_name(),
        m.size_label,
        m.scale_count,
        m.pages,
        m.objects,
        m.pubx_bytes,
        m.build_ms,
        m.save_ms,
        m.open_ms,
        m.nav_scene_ms_per_page,
        m.nav_total_ms_per_page,
        m.warm_scene_ms_per_page,
        m.nav_samples,
        m.pdf_ms,
        m.pdf_bytes,
        mem,
    )
}

fn decode_result_line(line: &str) -> Result<Metrics, String> {
    let parts: Vec<&str> = line.split('|').collect();
    if parts.len() != 17 || parts[0] != "RESULT" {
        return Err(format!("malformed RESULT line: {line}"));
    }
    let parse_u64 = |s: &str| s.parse::<u64>().map_err(|e| format!("bad u64 '{s}': {e}"));
    let parse_usize = |s: &str| s.parse::<usize>().map_err(|e| format!("bad usize '{s}': {e}"));
    let parse_f64 = |s: &str| s.parse::<f64>().map_err(|e| format!("bad f64 '{s}': {e}"));
    Ok(Metrics {
        workload: WorkloadKind::parse(parts[1]).ok_or_else(|| format!("unknown workload '{}'", parts[1]))?,
        size_label: parts[2].to_owned(),
        scale_count: parse_usize(parts[3])?,
        pages: parse_usize(parts[4])?,
        objects: parse_usize(parts[5])?,
        pubx_bytes: parse_u64(parts[6])?,
        build_ms: parse_f64(parts[7])?,
        save_ms: parse_f64(parts[8])?,
        open_ms: parse_f64(parts[9])?,
        nav_scene_ms_per_page: parse_f64(parts[10])?,
        nav_total_ms_per_page: parse_f64(parts[11])?,
        warm_scene_ms_per_page: parse_f64(parts[12])?,
        nav_samples: parse_usize(parts[13])?,
        pdf_ms: parse_f64(parts[14])?,
        pdf_bytes: parse_usize(parts[15])?,
        peak_mem_bytes: if parts[16] == "none" { None } else { Some(parse_u64(parts[16])?) },
    })
}

fn format_mib(bytes: u64) -> String {
    format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0))
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 { format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0)) } else { format!("{:.1} KiB", bytes as f64 / 1024.0) }
}

fn print_environment() {
    let cores = std::thread::available_parallelism().map(std::num::NonZeroUsize::get).unwrap_or(1);
    let profile = if cfg!(debug_assertions) { "debug" } else { "release" };
    println!("Pubcraft Large-Publication Benchmark");
    println!("OS: {} ({}), Logical CPUs: {}, Build: {}", std::env::consts::OS, std::env::consts::ARCH, cores, profile);
    println!();
}

fn print_table(results: &[Metrics]) {
    println!(
        "| Workload | Size | Scale | Pages | .pubx Size | Save (ms) | Open (ms) | Nav Scene (ms/pg) | Nav Total (ms/pg) | Warm Scene (ms/pg) | PDF Export (ms) | PDF Size | Peak Memory |"
    );
    println!("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for m in results {
        let mem = m.peak_mem_bytes.map_or_else(|| "n/a".to_owned(), format_mib);
        println!(
            "| {} | {} | {} | {} | {} ({} B) | {:.1} | {:.1} | {:.2} | {:.2} | {:.2} | {:.1} | {} | {} |",
            m.workload.display_name(),
            m.size_label,
            m.scale_count,
            m.pages,
            format_size(m.pubx_bytes),
            m.pubx_bytes,
            m.save_ms,
            m.open_ms,
            m.nav_scene_ms_per_page,
            m.nav_total_ms_per_page,
            m.warm_scene_ms_per_page,
            m.pdf_ms,
            format_size(m.pdf_bytes as u64),
            mem,
        );
    }
}

fn run_isolated_child(workload: WorkloadKind, size_label: &str) -> Result<Metrics, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let out = Command::new(exe)
        .args(["--worker", workload.cli_name(), size_label])
        .output()
        .map_err(|e| format!("failed to spawn benchmark worker: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("worker {} {} failed: {stderr}", workload.cli_name(), size_label));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().find(|l| l.starts_with("RESULT|")).ok_or_else(|| format!("no RESULT line in worker output:\n{stdout}"))?;
    decode_result_line(line)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() == 3 && args[0] == "--worker" {
        let workload = WorkloadKind::parse(&args[1]).expect("valid workload");
        let (label, count) = workload.presets().iter().find(|(l, _)| *l == args[2]).copied().expect("valid size preset");
        let metrics = run_scenario(workload, label, count).expect("benchmark scenario succeeds");
        println!("{}", encode_result_line(&metrics));
        return;
    }

    if args.len() == 3 && args[0] == "--only" {
        let workload = WorkloadKind::parse(&args[1]).expect("valid workload: pages | linked-story | images");
        let (label, count) = workload.presets().iter().find(|(l, _)| *l == args[2]).copied().expect("valid size: small | medium | large");
        print_environment();
        let metrics = run_scenario(workload, label, count).expect("benchmark scenario succeeds");
        print_table(&[metrics]);
        return;
    }

    if !args.is_empty() {
        eprintln!("Usage: bench_large [--only <pages|linked-story|images> <small|medium|large>]");
        std::process::exit(2);
    }

    print_environment();
    let mut results = Vec::new();
    for workload in WorkloadKind::ALL {
        for &(label, count) in workload.presets() {
            eprintln!("Running {} ({label}, scale={count})...", workload.display_name());
            let m = run_isolated_child(workload, label).expect("scenario succeeds");
            eprintln!(
                "  done: .pubx={}, save={:.1} ms, open={:.1} ms, nav={:.2} ms/pg, pdf={:.1} ms, peak_mem={}",
                format_size(m.pubx_bytes),
                m.save_ms,
                m.open_ms,
                m.nav_total_ms_per_page,
                m.pdf_ms,
                m.peak_mem_bytes.map_or_else(|| "n/a".to_owned(), format_mib),
            );
            results.push(m);
        }
    }
    println!();
    print_table(&results);
}
