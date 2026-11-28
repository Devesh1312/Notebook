//! CON-*: behavioural contract for the storage ports.
//!
//! Every implementation (in-memory fake, SQLite `.note` adapter, any future
//! backend) runs exactly these tests via [`store_contract_tests!`]. If an adapter
//! passes, it is substitutable for any other (Liskov Substitution).

use crate::doc;
use notebook_app::services::index_of;
use notebook_app::{
    BlobHash, BlobStore, ContentIndex, PageReader, PageWriter, Placement, SearchIndex, SectionGroupStore, SectionStore,
    StoreError, TagDef, TagIndex, TagItem,
};
use notebook_domain::{
    Container, ContainerKind, Name, Page, Section, SectionGroup, SectionGroupId, SectionId, SortKey, Timestamp,
};

pub trait FullStore:
    SectionStore + SectionGroupStore + PageReader + PageWriter + SearchIndex + BlobStore + TagIndex
{
}
impl<T: SectionStore + SectionGroupStore + PageReader + PageWriter + SearchIndex + BlobStore + TagIndex> FullStore
    for T
{
}

/// Generates one `#[test]` per contract case for the given constructor expression.
#[macro_export]
macro_rules! store_contract_tests {
    ($make:expr) => {
        $crate::store_contract_tests!(@cases $make;
            con_section_roundtrip_and_order,
            con_section_rename_color_and_soft_delete,
            con_section_move_between_groups,
            con_section_purge_removes_pages,
            con_groups_nest_and_cascade_delete,
            con_page_requires_existing_section,
            con_pages_listed_in_sort_order,
            con_rename_page_optimistic_concurrency,
            con_container_insert_update_conflict,
            con_container_roundtrip_preserves_fields,
            con_place_pages_moves_tree_across_sections,
            con_place_pages_is_atomic,
            con_soft_delete_cascades_to_subpages_and_restores,
            con_purge_removes_page_tree_and_containers,
            con_search_finds_title_and_body_excludes_deleted,
            con_search_prefix_matching,
            con_search_handles_hostile_queries,
            con_tags_indexed_and_follow_page_lifecycle,
            con_tag_defs_crud,
            con_blob_content_addressed_dedup,
            con_blob_missing_is_not_found,
            con_renditions_roundtrip,
            con_orphan_blobs_are_purged_after_grace,
            con_unicode_roundtrip,
        );
    };
    (@cases $make:expr; $($case:ident),* $(,)?) => {
        $(
            #[test]
            fn $case() {
                let store = $make;
                $crate::contract::$case(&*store);
            }
        )*
    };
}

fn key(k: &str) -> SortKey {
    SortKey::parse(k).unwrap()
}

fn section_in(store: &impl FullStore, name: &str, k: &str, group: Option<SectionGroupId>) -> Section {
    let s = Section {
        id: SectionId::new(),
        name: Name::parse(name).unwrap(),
        group_id: group,
        color: "#7B68EE".into(),
        sort_key: key(k),
        deleted_at: None,
    };
    store.insert_section(&s).unwrap();
    s
}

fn section(store: &impl FullStore, name: &str, k: &str) -> Section {
    section_in(store, name, k, None)
}

fn group(store: &impl FullStore, name: &str, k: &str, parent: Option<SectionGroupId>) -> SectionGroup {
    let g = SectionGroup {
        id: SectionGroupId::new(),
        parent_id: parent,
        name: Name::parse(name).unwrap(),
        sort_key: key(k),
        deleted_at: None,
    };
    store.insert_group(&g).unwrap();
    g
}

fn page(store: &impl FullStore, section: SectionId, title: &str, k: &str) -> Page {
    let p = Page::new_top_level(section, title.into(), key(k), Timestamp(1_000));
    store.insert_page(&p).unwrap();
    p
}

fn save_text(store: &impl FullStore, p: &Page, text: &str) -> Container {
    let mut c = Container::new(p.id, ContainerKind::Text, 10.0, 20.0, 400.0, doc(text));
    c.rev = store.upsert_container(&c, &index_of(&c.content_json), None, Timestamp(1)).unwrap();
    c
}

fn ix(text: &str) -> ContentIndex {
    ContentIndex { text: text.into(), ..ContentIndex::default() }
}

pub fn con_section_roundtrip_and_order(store: &impl FullStore) {
    let b = section(store, "B", "b");
    let a = section(store, "A", "a");
    assert_eq!(store.list_sections().unwrap(), vec![a.clone(), b]);
    assert_eq!(store.get_section(a.id).unwrap(), a);
}

pub fn con_section_rename_color_and_soft_delete(store: &impl FullStore) {
    let s = section(store, "Old", "a");
    store.rename_section(s.id, &Name::parse("New").unwrap()).unwrap();
    store.set_section_color(s.id, "#123456").unwrap();
    let got = store.get_section(s.id).unwrap();
    assert_eq!((got.name.as_str(), got.color.as_str()), ("New", "#123456"));
    store.set_section_deleted(s.id, Some(Timestamp(5))).unwrap();
    assert!(store.list_sections().unwrap().is_empty());
    assert_eq!(store.list_deleted_sections().unwrap().len(), 1);
    store.set_section_deleted(s.id, None).unwrap();
    assert_eq!(store.list_sections().unwrap().len(), 1);
    assert_eq!(
        store.rename_section(SectionId::new(), &Name::parse("x").unwrap()),
        Err(StoreError::NotFound("section"))
    );
}

pub fn con_section_move_between_groups(store: &impl FullStore) {
    let g = group(store, "G", "a", None);
    let s = section(store, "S", "a");
    store.move_section(s.id, Some(g.id), &key("m")).unwrap();
    let got = store.get_section(s.id).unwrap();
    assert_eq!((got.group_id, got.sort_key), (Some(g.id), key("m")));
}

pub fn con_section_purge_removes_pages(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p = page(store, s.id, "P", "a");
    save_text(store, &p, "gone");
    store.purge_section(s.id).unwrap();
    assert_eq!(store.get_section(s.id), Err(StoreError::NotFound("section")));
    assert_eq!(store.get_page(p.id), Err(StoreError::NotFound("page")));
    assert!(store.search("gone", 5).unwrap().is_empty());
}

pub fn con_groups_nest_and_cascade_delete(store: &impl FullStore) {
    let outer = group(store, "Outer", "a", None);
    let inner = group(store, "Inner", "a", Some(outer.id));
    let s = section_in(store, "Deep", "a", Some(inner.id));
    let top = section(store, "Top", "b");
    assert_eq!(store.list_groups().unwrap().len(), 2);
    store.rename_group(inner.id, &Name::parse("Renamed").unwrap()).unwrap();
    assert_eq!(store.get_group(inner.id).unwrap().name.as_str(), "Renamed");

    store.set_group_deleted(outer.id, Some(Timestamp(7))).unwrap();
    assert!(store.list_groups().unwrap().is_empty());
    let visible: Vec<_> = store.list_sections().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(visible, vec![top.id], "sections inside deleted groups are hidden");
    store.set_group_deleted(outer.id, None).unwrap();
    assert!(store.list_sections().unwrap().iter().any(|x| x.id == s.id));

    store.move_group(inner.id, None, &key("z")).unwrap();
    assert_eq!(store.get_group(inner.id).unwrap().parent_id, None);
}

pub fn con_page_requires_existing_section(store: &impl FullStore) {
    let orphan = Page::new_top_level(SectionId::new(), "x".into(), SortKey::first(), Timestamp(0));
    assert!(store.insert_page(&orphan).is_err());
}

pub fn con_pages_listed_in_sort_order(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p3 = page(store, s.id, "3", "c");
    let p1 = page(store, s.id, "1", "a");
    let p2 = page(store, s.id, "2", "b");
    let ids: Vec<_> = store.list_pages(s.id).unwrap().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, vec![p1.id, p2.id, p3.id]);
}

pub fn con_rename_page_optimistic_concurrency(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p = page(store, s.id, "T", "a");
    assert_eq!(store.rename_page(p.id, "T2", 0, Timestamp(2_000)).unwrap(), 1);
    let got = store.get_page(p.id).unwrap();
    assert_eq!((got.title.as_str(), got.rev, got.modified_at), ("T2", 1, Timestamp(2_000)));
    assert_eq!(
        store.rename_page(p.id, "stale", 0, Timestamp(3_000)),
        Err(StoreError::Conflict { expected: 0, actual: 1 })
    );
}

pub fn con_container_insert_update_conflict(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p = page(store, s.id, "T", "a");
    let mut c = Container::new(p.id, ContainerKind::Text, 10.0, 20.0, 400.0, doc("v1"));
    assert_eq!(store.upsert_container(&c, &ix("v1"), None, Timestamp(1)).unwrap(), 1);
    assert!(matches!(store.upsert_container(&c, &ix("dup"), None, Timestamp(1)), Err(StoreError::Conflict { .. })));
    c.content_json = doc("v2");
    assert_eq!(store.upsert_container(&c, &ix("v2"), Some(1), Timestamp(2)).unwrap(), 2);
    assert_eq!(
        store.upsert_container(&c, &ix("v3"), Some(1), Timestamp(3)),
        Err(StoreError::Conflict { expected: 1, actual: 2 })
    );
    assert_eq!(store.get_page(p.id).unwrap().modified_at, Timestamp(2));
    store.delete_container(c.id, Timestamp(4)).unwrap();
    assert!(store.list_containers(p.id).unwrap().is_empty());
}

pub fn con_container_roundtrip_preserves_fields(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p = page(store, s.id, "T", "a");
    let mut c = Container::new(p.id, ContainerKind::Image, 1.5, 2.25, 333.0, doc("img"));
    c.z = 7;
    store.upsert_container(&c, &ix(""), None, Timestamp(1)).unwrap();
    c.rev = 1;
    assert_eq!(store.list_containers(p.id).unwrap(), vec![c]);
}

pub fn con_place_pages_moves_tree_across_sections(store: &impl FullStore) {
    let a = section(store, "A", "a");
    let b = section(store, "B", "b");
    let parent = page(store, a.id, "P", "a");
    let child = Page::new_child_of(&parent, "C".into(), key("b"), Timestamp(0)).unwrap();
    store.insert_page(&child).unwrap();
    store
        .place_pages(
            &[
                Placement { id: parent.id, section_id: b.id, parent_page_id: None, level: 0, sort_key: key("x") },
                Placement {
                    id: child.id,
                    section_id: b.id,
                    parent_page_id: Some(parent.id),
                    level: 1,
                    sort_key: key("y"),
                },
            ],
            Timestamp(9),
        )
        .unwrap();
    assert!(store.list_pages(a.id).unwrap().is_empty());
    let moved = store.list_pages(b.id).unwrap();
    assert_eq!(moved.iter().map(|p| (p.id, p.level)).collect::<Vec<_>>(), vec![(parent.id, 0), (child.id, 1)]);
}

pub fn con_place_pages_is_atomic(store: &impl FullStore) {
    let a = section(store, "A", "a");
    let p = page(store, a.id, "P", "a");
    let bad = [
        Placement { id: p.id, section_id: a.id, parent_page_id: None, level: 0, sort_key: key("z") },
        Placement {
            id: notebook_domain::PageId::new(),
            section_id: a.id,
            parent_page_id: None,
            level: 0,
            sort_key: key("y"),
        },
    ];
    assert!(store.place_pages(&bad, Timestamp(1)).is_err());
    assert_eq!(store.get_page(p.id).unwrap().sort_key, key("a"), "nothing applied");
}

pub fn con_soft_delete_cascades_to_subpages_and_restores(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let parent = page(store, s.id, "P", "a");
    let child = Page::new_child_of(&parent, "C".into(), key("b"), Timestamp(0)).unwrap();
    store.insert_page(&child).unwrap();
    store.set_page_deleted(parent.id, Some(Timestamp(9))).unwrap();
    assert!(store.list_pages(s.id).unwrap().is_empty());
    let mut deleted: Vec<_> = store.list_deleted_pages().unwrap().into_iter().map(|p| p.id).collect();
    deleted.sort();
    let mut want = vec![parent.id, child.id];
    want.sort();
    assert_eq!(deleted, want);
    store.set_page_deleted(parent.id, None).unwrap();
    assert_eq!(store.list_pages(s.id).unwrap().len(), 2);
}

pub fn con_purge_removes_page_tree_and_containers(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let parent = page(store, s.id, "P", "a");
    let child = Page::new_child_of(&parent, "C".into(), key("b"), Timestamp(0)).unwrap();
    store.insert_page(&child).unwrap();
    save_text(store, &child, "xylophone");
    store.purge_page(parent.id).unwrap();
    assert_eq!(store.get_page(parent.id), Err(StoreError::NotFound("page")));
    assert_eq!(store.get_page(child.id), Err(StoreError::NotFound("page")));
    assert!(store.list_containers(child.id).unwrap().is_empty());
    assert!(store.search("xylophone", 10).unwrap().is_empty());
}

pub fn con_search_finds_title_and_body_excludes_deleted(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p1 = page(store, s.id, "Groceries", "a");
    let p2 = page(store, s.id, "Meeting notes", "b");
    save_text(store, &p2, "quarterly budget review");

    let ids = |q: &str| store.search(q, 10).unwrap().into_iter().map(|h| h.page_id).collect::<Vec<_>>();
    assert_eq!(ids("groceries"), vec![p1.id], "title match, case-insensitive");
    assert_eq!(ids("budget quarterly"), vec![p2.id], "all terms, any order");
    assert!(ids("budget groceries").is_empty(), "terms are AND-ed");
    assert!(ids("   ").is_empty());

    store.set_page_deleted(p2.id, Some(Timestamp(2))).unwrap();
    assert!(ids("budget").is_empty(), "recycle bin is not searched");
    store.set_page_deleted(p2.id, None).unwrap();
    store.set_section_deleted(s.id, Some(Timestamp(3))).unwrap();
    assert!(ids("budget").is_empty(), "deleted sections are not searched");
}

pub fn con_search_prefix_matching(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p = page(store, s.id, "Architecture", "a");
    assert_eq!(store.search("arch", 10).unwrap().first().map(|h| h.page_id), Some(p.id));
}

pub fn con_search_handles_hostile_queries(store: &impl FullStore) {
    let s = section(store, "S", "a");
    page(store, s.id, "plain", "a");
    for q in [
        "\"",
        "\"\"\"",
        "*",
        "a OR b",
        "NOT x",
        "x AND",
        "(",
        ")",
        "NEAR(a b)",
        "title:x",
        "^x",
        "'; DROP TABLE page; --",
        "\u{0}",
        "-",
        "+",
        "{}",
        "a\"b",
    ] {
        assert!(store.search(q, 10).is_ok(), "query {q:?} must not error");
    }
    assert_eq!(store.list_sections().unwrap().len(), 1, "no injection side effects");
}

pub fn con_tags_indexed_and_follow_page_lifecycle(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p = page(store, s.id, "Tasks", "a");
    let c = Container::new(p.id, ContainerKind::Text, 0.0, 0.0, 300.0, doc("x"));
    let index = ContentIndex {
        text: "x".into(),
        tags: vec![
            TagItem { tag: "todo".into(), text: "Buy milk".into(), done: true },
            TagItem { tag: "important".into(), text: "Pay rent".into(), done: false },
        ],
        images: vec![],
    };
    store.upsert_container(&c, &index, None, Timestamp(1)).unwrap();
    let mut hits = store.list_tagged().unwrap();
    hits.sort_by(|a, b| a.tag.cmp(&b.tag));
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[1].tag.as_str(), hits[1].text.as_str(), hits[1].done), ("todo", "Buy milk", true));
    assert_eq!(hits[0].page_title, "Tasks");

    // Re-saving replaces the tags of that container.
    store.upsert_container(&c, &ContentIndex::default(), Some(1), Timestamp(2)).unwrap();
    assert!(store.list_tagged().unwrap().is_empty());
    store.upsert_container(&c, &index, Some(2), Timestamp(3)).unwrap();
    store.set_page_deleted(p.id, Some(Timestamp(4))).unwrap();
    assert!(store.list_tagged().unwrap().is_empty(), "deleted pages have no visible tags");
}

pub fn con_tag_defs_crud(store: &impl FullStore) {
    let d = TagDef { id: "c-urgent-1".into(), name: "Urgent".into(), icon: "⚡".into(), color: "#FF0000".into() };
    store.put_tag_def(&d).unwrap();
    assert_eq!(store.list_tag_defs().unwrap(), vec![d.clone()]);
    let d2 = TagDef { name: "Very urgent".into(), ..d.clone() };
    store.put_tag_def(&d2).unwrap();
    assert_eq!(store.list_tag_defs().unwrap(), vec![d2]);
    store.delete_tag_def(&d.id).unwrap();
    assert!(store.list_tag_defs().unwrap().is_empty());
    assert!(store.delete_tag_def("nope").is_err());
}

pub fn con_blob_content_addressed_dedup(store: &impl FullStore) {
    let a = store.put_blob(b"hello image", "image/png", Some((3, 4)), Timestamp(1)).unwrap();
    let b = store.put_blob(b"hello image", "image/png", Some((3, 4)), Timestamp(2)).unwrap();
    assert_eq!(a, b);
    assert_eq!((a.byte_len, a.width, a.height), (11, Some(3), Some(4)));
    assert_eq!(store.get_blob(&a.hash).unwrap(), b"hello image");
    assert_eq!(store.blob_info(&a.hash).unwrap().mime, "image/png");
}

pub fn con_blob_missing_is_not_found(store: &impl FullStore) {
    let h = BlobHash::parse(&"0".repeat(64)).unwrap();
    assert_eq!(store.get_blob(&h), Err(StoreError::NotFound("blob")));
    assert_eq!(store.get_rendition(&h, 256), Ok(None));
    assert!(store.put_rendition(&h, 256, "image/png", b"x").is_err());
}

pub fn con_renditions_roundtrip(store: &impl FullStore) {
    let b = store.put_blob(b"orig", "image/jpeg", None, Timestamp(1)).unwrap();
    store.put_rendition(&b.hash, 2048, "image/jpeg", b"small").unwrap();
    assert_eq!(store.get_rendition(&b.hash, 2048).unwrap(), Some(("image/jpeg".into(), b"small".to_vec())));
    assert_eq!(store.get_rendition(&b.hash, 256).unwrap(), None);
}

pub fn con_orphan_blobs_are_purged_after_grace(store: &impl FullStore) {
    let s = section(store, "S", "a");
    let p = page(store, s.id, "P", "a");
    let used = store.put_blob(b"used", "image/png", None, Timestamp(1)).unwrap();
    let orphan = store.put_blob(b"orphan", "image/png", None, Timestamp(1)).unwrap();
    let fresh = store.put_blob(b"fresh", "image/png", None, Timestamp(100)).unwrap();
    store.put_rendition(&orphan.hash, 256, "image/png", b"r").unwrap();
    let c = Container::new(p.id, ContainerKind::Text, 0.0, 0.0, 300.0, doc("x"));
    let index = ContentIndex { images: vec![used.hash.clone()], ..ContentIndex::default() };
    store.upsert_container(&c, &index, None, Timestamp(2)).unwrap();

    assert_eq!(store.purge_orphan_blobs(Timestamp(50)).unwrap(), 1);
    assert!(store.get_blob(&used.hash).is_ok());
    assert!(store.get_blob(&fresh.hash).is_ok(), "within grace period");
    assert_eq!(store.get_blob(&orphan.hash), Err(StoreError::NotFound("blob")));
    assert_eq!(store.get_rendition(&orphan.hash, 256).unwrap(), None);
}

pub fn con_unicode_roundtrip(store: &impl FullStore) {
    let s = section(store, "नोट्स 📒", "a");
    let p = page(store, s.id, "日本語 — émoji 🎉", "a");
    assert_eq!(store.get_section(s.id).unwrap().name.as_str(), "नोट्स 📒");
    assert_eq!(store.get_page(p.id).unwrap().title, "日本語 — émoji 🎉");
    assert_eq!(store.search("日本語", 10).unwrap().len(), 1);
}
