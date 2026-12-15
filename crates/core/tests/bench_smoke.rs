//! Fast smoke tests for the large-publication benchmark workload builders.

#[path = "../examples/bench_large/workloads.rs"]
#[allow(dead_code)]
mod workloads;

use pubcraft_core::model::PubObjectKind;
use pubcraft_core::raster::{self, Target};
use pubcraft_core::render::{RenderOptions, Renderer};
use pubcraft_core::{pdf, store};

use workloads::{build_long_linked_story, build_many_images_sized, build_many_pages};

#[test]
fn many_pages_workload_builds_roundtrips_renders_and_exports() {
    let doc = build_many_pages(3);
    assert_eq!(doc.pages.len(), 3);

    let bytes = store::to_bytes(&doc).expect("serialize");
    let reopened = store::from_bytes(&bytes).expect("deserialize");
    assert_eq!(reopened.pages.len(), 3);

    let renderer = Renderer::new(&reopened, RenderOptions { on_screen: true, ..Default::default() });
    let scene = renderer.page(2);
    assert!(!scene.nodes.is_empty());
    let pixmap = raster::render(&scene, &Target::page(&scene, 0.5)).expect("rasterize");
    assert!(pixmap.width() > 0 && pixmap.height() > 0);

    let pdf_bytes = pdf::export(&reopened).expect("pdf export");
    assert!(pdf_bytes.starts_with(b"%PDF"));
}

#[test]
fn long_linked_story_workload_links_flows_and_exports() {
    let doc = build_long_linked_story(4);
    assert_eq!(doc.pages.len(), 4);

    let head_id = doc.pages[0].objects[1].id;
    let tail_id = doc.pages[3].objects[1].id;
    let bytes = store::to_bytes(&doc).expect("serialize");
    let reopened = store::from_bytes(&bytes).expect("deserialize");

    let renderer = Renderer::new(&reopened, RenderOptions { on_screen: true, ..Default::default() });
    let chain = renderer.chain(tail_id).expect("tail belongs to linked chain");
    assert_eq!(chain.boxes.len(), 4);
    assert_eq!(chain.boxes[0], head_id);
    assert_eq!(chain.boxes[3], tail_id);
    assert!(chain.layout.frame_lines(3).next().is_some(), "story should flow into the 4th frame");

    let scene = renderer.page(3);
    assert!(!scene.nodes.is_empty());
    let pdf_bytes = pdf::export(&reopened).expect("pdf export");
    assert!(pdf_bytes.starts_with(b"%PDF"));
}

#[test]
fn many_images_workload_embeds_distinct_images_and_exports() {
    let doc = build_many_images_sized(5, 64, 48);
    assert_eq!(doc.pages.len(), 2);

    let pic_count: usize =
        doc.pages.iter().flat_map(|p| &p.objects).filter(|o| matches!(&o.kind, PubObjectKind::Picture(p) if p.image_png.is_some())).count();
    assert_eq!(pic_count, 5);

    let bytes = store::to_bytes(&doc).expect("serialize");
    let reopened = store::from_bytes(&bytes).expect("deserialize");

    let renderer = Renderer::new(&reopened, RenderOptions { on_screen: true, ..Default::default() });
    let scene = renderer.page(1);
    assert!(!scene.nodes.is_empty());

    let pdf_bytes = pdf::export(&reopened).expect("pdf export");
    assert!(pdf_bytes.starts_with(b"%PDF"));
}
