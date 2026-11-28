#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
//! SVC-*: service-level tests against the in-memory fakes.

use notebook_app::services::{
    ImageMeta, ImageProcessor, ImageService, PageService, SectionService, TagService, DISPLAY_DIM, THUMB_DIM,
};
use notebook_app::{BlobStore, PageReader, SectionStore, StoreError};
use notebook_domain::{Container, ContainerKind, Timestamp};
use notebook_testkit::{doc, memory::InMemoryStore, FakeClock};
use std::rc::Rc;

struct Fixture {
    store: Rc<InMemoryStore>,
    clock: Rc<FakeClock>,
    sections: SectionService,
    pages: PageService,
}

fn fixture() -> Fixture {
    let store = Rc::new(InMemoryStore::new());
    let clock = Rc::new(FakeClock::at(1_000));
    Fixture {
        sections: SectionService::new(store.clone(), store.clone(), clock.clone()),
        pages: PageService::new(store.clone(), store.clone(), store.clone(), clock.clone()),
        store,
        clock,
    }
}

fn titles(f: &Fixture, s: notebook_domain::SectionId) -> Vec<(String, u8)> {
    f.store.list_pages(s).unwrap().into_iter().map(|p| (p.title, p.level)).collect()
}

#[test]
fn svc_section_create_validates_and_appends() {
    let f = fixture();
    assert!(matches!(f.sections.create("   ", None), Err(StoreError::Invalid(_))));
    let a = f.sections.create("Work", None).unwrap();
    let b = f.sections.create("Home", None).unwrap();
    assert!(a.sort_key < b.sort_key);
    assert_ne!(a.color, b.color, "colours cycle through the palette");
    assert_eq!(f.sections.list().unwrap(), vec![a.clone(), b.clone()]);
    f.sections.move_to(b.id, None, None, Some(a.id)).unwrap();
    let order: Vec<_> = f.sections.list().unwrap().into_iter().map(|s| s.name.as_str().to_owned()).collect();
    assert_eq!(order, vec!["Home", "Work"]);
    assert!(f.sections.set_color(a.id, "red").is_err());
    f.sections.set_color(a.id, "#00AA00").unwrap();
}

#[test]
fn svc_groups_nest_and_reject_cycles() {
    let f = fixture();
    let outer = f.sections.create_group("Outer", None).unwrap();
    let inner = f.sections.create_group("Inner", Some(outer.id)).unwrap();
    let s = f.sections.create("In inner", Some(inner.id)).unwrap();
    assert_eq!(s.group_id, Some(inner.id));
    assert!(f.sections.move_group(outer.id, Some(inner.id), None, None).is_err(), "cycle rejected");
    assert!(f.sections.move_group(outer.id, Some(outer.id), None, None).is_err(), "self rejected");
    f.sections.move_group(inner.id, None, Some(outer.id), None).unwrap();

    f.sections.delete_group(inner.id).unwrap();
    assert!(f.sections.list().unwrap().is_empty());
    // Restoring a section whose group was deleted re-homes it at top level.
    f.sections.restore(s.id).unwrap();
    let restored = f.store.get_section(s.id).unwrap();
    assert_eq!((restored.group_id, restored.deleted_at), (None, None));
}

#[test]
fn svc_section_recycle_and_sweep() {
    let f = fixture();
    let s = f.sections.create("S", None).unwrap();
    f.pages.create_page(s.id, "P").unwrap();
    f.sections.delete(s.id).unwrap();
    assert_eq!(f.sections.list_deleted().unwrap().len(), 1);
    f.clock.advance(61 * Timestamp::MS_PER_DAY);
    assert_eq!(f.sections.sweep().unwrap(), 1);
    assert!(f.sections.list_deleted().unwrap().is_empty());
}

#[test]
fn svc_pages_append_and_subpages_insert_after_parent_block() {
    let f = fixture();
    let s = f.sections.create("S", None).unwrap();
    let p1 = f.pages.create_page(s.id, "One").unwrap();
    f.pages.create_page(s.id, "Two").unwrap();
    let c1 = f.pages.create_subpage(p1.id, "One.a").unwrap();
    f.pages.create_subpage(p1.id, "One.b").unwrap();
    let gc = f.pages.create_subpage(c1.id, "One.a.i").unwrap();
    let order: Vec<_> = titles(&f, s.id).into_iter().map(|t| t.0).collect();
    assert_eq!(order, vec!["One", "One.a", "One.a.i", "One.b", "Two"]);
    assert!(f.pages.create_subpage(gc.id, "too deep").is_err());
}

#[test]
fn svc_move_page_tree_reorders_and_relevels() {
    let f = fixture();
    let a = f.sections.create("A", None).unwrap();
    let b = f.sections.create("B", None).unwrap();
    let one = f.pages.create_page(a.id, "One").unwrap();
    let sub = f.pages.create_subpage(one.id, "One.a").unwrap();
    let two = f.pages.create_page(a.id, "Two").unwrap();

    // Reorder within section: Two before One (One keeps its subpage).
    f.pages.move_page(two.id, a.id, None, None, Some(one.id)).unwrap();
    assert_eq!(titles(&f, a.id), vec![("Two".into(), 0), ("One".into(), 0), ("One.a".into(), 1)]);

    // Make One (with its subpage) a subpage of Two: levels shift by one.
    f.pages.move_page(one.id, a.id, Some(two.id), Some(two.id), None).unwrap();
    assert_eq!(titles(&f, a.id), vec![("Two".into(), 0), ("One".into(), 1), ("One.a".into(), 2)]);

    // Too deep: moving Two's tree (depth 2) under another page would need level 3.
    let three = f.pages.create_page(a.id, "Three").unwrap();
    assert!(f.pages.move_page(two.id, a.id, Some(three.id), Some(three.id), None).is_err());
    // Cannot move into own subtree.
    assert!(f.pages.move_page(two.id, a.id, Some(sub.id), None, None).is_err());

    // Move the whole tree to section B.
    f.pages.move_page(two.id, b.id, None, None, None).unwrap();
    assert_eq!(titles(&f, b.id).len(), 3);
    assert_eq!(titles(&f, a.id), vec![("Three".into(), 0)]);
}

#[test]
fn svc_copy_page_duplicates_content() {
    let f = fixture();
    let s = f.sections.create("S", None).unwrap();
    let p = f.pages.create_page(s.id, "Plan").unwrap();
    f.pages.save_container(Container::new(p.id, ContainerKind::Text, 1.0, 2.0, 300.0, doc("body")), None).unwrap();
    let copy = f.pages.copy_page(p.id, s.id).unwrap();
    assert_eq!(copy.title, "Plan (copy)");
    let loaded = f.pages.load(copy.id).unwrap();
    assert_eq!(loaded.containers.len(), 1);
    assert!(loaded.containers[0].content_json.contains("body"));
}

#[test]
fn svc_save_container_rejects_html_sanitises_and_clamps() {
    let f = fixture();
    let s = f.sections.create("S", None).unwrap();
    let p = f.pages.create_page(s.id, "P").unwrap();
    let bad = Container::new(p.id, ContainerKind::Text, 0.0, 0.0, 100.0, "<img src=x onerror=alert(1)>".into());
    assert!(matches!(f.pages.save_container(bad, None), Err(StoreError::Invalid(_))));

    let mut c = Container::new(
        p.id,
        ContainerKind::Text,
        0.0,
        0.0,
        100.0,
        r#"{"type":"doc","content":[{"type":"paragraph","attrs":{"onclick":"x"},"content":[{"type":"text","text":"hi"}]}]}"#.into(),
    );
    c.x = f64::NAN;
    let (rev, json) = f.pages.save_container(c, None).unwrap();
    assert_eq!(rev, 1);
    assert!(!json.contains("onclick"));
    let stored = &f.store.list_containers(p.id).unwrap()[0];
    assert_eq!(stored.x, 0.0);
    assert!(!stored.content_json.contains("onclick"));
}

#[test]
fn svc_recycle_bin_delete_restore_and_sweep() {
    let f = fixture();
    let s = f.sections.create("S", None).unwrap();
    let p = f.pages.create_page(s.id, "P").unwrap();
    f.pages.delete_page(p.id).unwrap();
    assert!(f.store.list_pages(s.id).unwrap().is_empty());
    assert_eq!(f.pages.list_deleted().unwrap().len(), 1);
    f.pages.restore_page(p.id).unwrap();
    assert_eq!(f.store.list_pages(s.id).unwrap().len(), 1);

    f.pages.delete_page(p.id).unwrap();
    f.clock.advance(59 * Timestamp::MS_PER_DAY);
    assert_eq!(f.pages.sweep_recycle_bin().unwrap(), 0);
    f.clock.advance(Timestamp::MS_PER_DAY);
    assert_eq!(f.pages.sweep_recycle_bin().unwrap(), 1);
    assert_eq!(f.store.get_page(p.id), Err(StoreError::NotFound("page")));
}

#[test]
fn svc_restore_page_whose_section_was_deleted_goes_to_first_section() {
    let f = fixture();
    let keep = f.sections.create("Keep", None).unwrap();
    let gone = f.sections.create("Gone", None).unwrap();
    let p = f.pages.create_page(gone.id, "Orphan").unwrap();
    f.pages.create_subpage(p.id, "Child").unwrap();
    f.pages.delete_page(p.id).unwrap();
    f.sections.delete(gone.id).unwrap();
    f.pages.restore_page(p.id).unwrap();
    assert_eq!(titles(&f, keep.id), vec![("Orphan".into(), 0), ("Child".into(), 1)]);
}

#[test]
fn svc_restore_of_active_page_is_rejected_gracefully() {
    let f = fixture();
    let s = f.sections.create("S", None).unwrap();
    let p = f.pages.create_page(s.id, "P").unwrap();
    assert!(matches!(f.pages.restore_page(p.id), Err(StoreError::Invalid(_))));
}

#[test]
fn svc_tags_summary_and_custom_defs() {
    let f = fixture();
    let tags = TagService::new(f.store.clone());
    let s = f.sections.create("S", None).unwrap();
    let p = f.pages.create_page(s.id, "Tasks").unwrap();
    let json = r#"{"type":"doc","content":[
        {"type":"paragraph","attrs":{"tag":"question"},"content":[{"type":"text","text":"Why?"}]},
        {"type":"taskList","content":[{"type":"taskItem","attrs":{"checked":false},"content":[{"type":"paragraph","content":[{"type":"text","text":"Do it"}]}]}]}]}"#;
    f.pages.save_container(Container::new(p.id, ContainerKind::Text, 0.0, 0.0, 300.0, json.into()), None).unwrap();
    let summary = tags.summary().unwrap();
    assert_eq!(summary.len(), 2);
    assert!(summary.iter().any(|t| t.tag == "todo" && t.text == "Do it" && !t.done));

    assert!(tags.defs().unwrap().iter().any(|d| d.id == "important"));
    let custom = tags.create_custom("Call back", "📞", "#00AAFF").unwrap();
    assert!(custom.id.starts_with("c-call-back-"));
    assert!(tags.defs().unwrap().iter().any(|d| d.id == custom.id));
    assert!(tags.create_custom("x", "", "#00AAFF").is_err());
    assert!(tags.delete_custom("todo").is_err(), "built-ins are permanent");
    tags.delete_custom(&custom.id).unwrap();
}

/// Fake processor: "PNG" if bytes start with the PNG magic; dims from byte 8/9.
struct FakeImages;
impl ImageProcessor for FakeImages {
    fn inspect(&self, b: &[u8]) -> Result<ImageMeta, String> {
        if b.starts_with(b"\x89PNG") {
            Ok(ImageMeta { mime: "image/png".into(), width: u32::from(b[8]) * 100, height: u32::from(b[9]) * 100 })
        } else {
            Err("unsupported image".into())
        }
    }
    fn downscale(&self, _b: &[u8], m: &ImageMeta, max: u32) -> Result<Option<(String, Vec<u8>)>, String> {
        if m.width.max(m.height) <= max {
            Ok(None)
        } else {
            Ok(Some(("image/jpeg".into(), format!("r{max}").into_bytes())))
        }
    }
}

#[test]
fn svc_images_import_store_original_and_renditions() {
    let f = fixture();
    let images = ImageService::new(f.store.clone(), Rc::new(FakeImages), f.clock.clone());
    assert!(matches!(images.import(b"GIF89a not png"), Err(StoreError::Invalid(_))));

    let big = b"\x89PNG\r\n\x1a\n\x40\x20rest-of-image".to_vec(); // 6400×3200
    let img = images.import(&big).unwrap();
    assert_eq!((img.width, img.height), (6400, 3200));
    assert_eq!(images.original(&img.hash).unwrap().1, big, "original kept byte-for-byte");
    assert_eq!(images.serve(&img.hash, Some(1600)).unwrap(), ("image/jpeg".into(), b"r2048".to_vec()));
    assert_eq!(images.serve(&img.hash, Some(200)).unwrap().1, format!("r{THUMB_DIM}").into_bytes());
    assert_eq!(images.serve(&img.hash, None).unwrap().1, big);
    assert!(f.store.get_rendition(&img.hash, DISPLAY_DIM).unwrap().is_some());

    let small = b"\x89PNG\r\n\x1a\n\x01\x01tiny".to_vec(); // 100×100: no renditions
    let s = images.import(&small).unwrap();
    assert_eq!(images.serve(&s.hash, Some(2000)).unwrap().1, small);

    // Unreferenced images are collected after the grace period.
    f.clock.advance(2 * Timestamp::MS_PER_DAY);
    assert_eq!(images.collect_garbage().unwrap(), 2);
}

#[test]
fn svc_restore_when_no_section_is_left_creates_restored_pages() {
    let f = fixture();
    let only = f.sections.create("Only", None).unwrap();
    let p = f.pages.create_page(only.id, "Survivor").unwrap();
    f.pages.delete_page(p.id).unwrap();
    f.sections.delete(only.id).unwrap();
    f.pages.restore_page(p.id).unwrap();
    let live = f.sections.list().unwrap();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].name.as_str(), "Restored Pages");
    assert_eq!(titles(&f, live[0].id), vec![("Survivor".into(), 0)]);
}

#[test]
fn svc_move_to_section_without_neighbours_appends_at_end() {
    let f = fixture();
    let a = f.sections.create("A", None).unwrap();
    let b = f.sections.create("B", None).unwrap();
    f.pages.create_page(b.id, "B1").unwrap();
    f.pages.create_page(b.id, "B2").unwrap();
    let mover = f.pages.create_page(a.id, "Mover").unwrap();
    f.pages.move_page(mover.id, b.id, None, None, None).unwrap();
    assert_eq!(titles(&f, b.id), vec![("B1".into(), 0), ("B2".into(), 0), ("Mover".into(), 0)]);
}

#[test]
fn sec_page_titles_drop_control_and_bidi_characters() {
    let f = fixture();
    let s = f.sections.create("S", None).unwrap();
    let p = f.pages.create_page(s.id, "a\u{0}b\u{202E}c\nd").unwrap();
    assert_eq!(p.title, "abcd");
    f.pages.rename_page(p.id, "x\u{2066}y", 0).unwrap();
    assert_eq!(f.store.get_page(p.id).unwrap().title, "xy");
}
