//! Integration tests of `tree_sync`: the folders of the sidebar follow the
//! export folder tree, on real temporary directories and the real stores.

use std::fs;
use std::path::Path;

use myna_app::classement::Location;
use myna_app::domain::Meeting;
use myna_app::store::folder_store::FsFolderStore;
use myna_app::store::fs_store::FsMeetingStore;
use myna_app::store::{FolderStore, MeetingStore};
use myna_app::tree_sync as ts;

struct Stores {
    data: tempfile::TempDir,
}
impl Stores {
    fn new() -> Self {
        Self {
            data: tempfile::tempdir().unwrap(),
        }
    }
    fn folders(&self) -> FsFolderStore {
        FsFolderStore::new(self.data.path().to_path_buf())
    }
    fn meetings(&self) -> FsMeetingStore {
        FsMeetingStore::new(self.data.path())
    }
}

fn exported(m: &FsMeetingStore, root: &Path, rel: &str) -> Meeting {
    let mt = m
        .create("T")
        .unwrap()
        .with_export_path(Some(rel.to_string()));
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, "x").unwrap();
    m.save(&mt).unwrap();
    mt
}

#[test]
fn a_directory_of_the_kb_becomes_a_folder_and_a_moved_file_changes_folder() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let st = Stores::new();
    let (f, m) = (st.folders(), st.meetings());
    let mt = exported(&m, root, "Equipe/a.md");
    fs::create_dir_all(root.join("Client/Suivi")).unwrap();
    ts::sync(&f, &m, Some(root)).unwrap();
    let all = f.list().unwrap();
    assert_eq!(all.len(), 3, "{all:?}");
    let got = m.get(mt.id).unwrap();
    assert_eq!(got.category.as_deref(), Some("Equipe"));
    assert_eq!(
        got.folder_id,
        ts::folder_at(&all, &Location::new(Some("Equipe"), None))
    );
    // KB moves the file into a series
    fs::create_dir_all(root.join("Client/Suivi")).unwrap();
    fs::rename(root.join("Equipe/a.md"), root.join("Client/Suivi/a.md")).unwrap();
    m.save(&got.with_export_path(Some("Client/Suivi/a.md".into())))
        .unwrap();
    ts::sync(&f, &m, Some(root)).unwrap();
    let got = m.get(mt.id).unwrap();
    assert_eq!(
        (got.category.as_deref(), got.series.as_deref()),
        (Some("Client"), Some("Suivi"))
    );
    // empty Equipe dir still on disk -> kept
    assert!(f.list().unwrap().iter().any(|x| x.name == "Equipe"));
}

#[test]
fn create_rename_delete_act_on_the_disk() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let st = Stores::new();
    let (f, m) = (st.folders(), st.meetings());
    let cat = ts::create_folder(&f, Some(root), "Equipe: RH", None).unwrap();
    assert_eq!(cat.name, "Equipe RH");
    assert!(root.join("Equipe RH").is_dir());
    let series = ts::create_folder(&f, Some(root), "Point", Some(cat.id)).unwrap();
    assert!(root.join("Equipe RH/Point").is_dir());
    assert!(ts::create_folder(&f, Some(root), "point", Some(cat.id)).is_err());
    assert!(ts::create_folder(&f, Some(root), "x", Some(series.id)).is_err());
    let mt = exported(&m, root, "a.md");
    let moved = ts::set_meeting_folder(&f, &m, Some(root), mt.id, Some(series.id)).unwrap();
    assert_eq!(moved.export_path.as_deref(), Some("Equipe RH/Point/a.md"));
    assert!(root.join("Equipe RH/Point/a.md").is_file() && !root.join("a.md").exists());
    assert_eq!(moved.folder_id, Some(series.id));
    // rename the category: dir and link follow
    ts::rename_folder(&f, &m, Some(root), cat.id, "Equipe").unwrap();
    assert!(root.join("Equipe/Point/a.md").is_file());
    let got = m.get(mt.id).unwrap();
    assert_eq!(got.export_path.as_deref(), Some("Equipe/Point/a.md"));
    assert_eq!(
        (got.category.as_deref(), got.series.as_deref()),
        (Some("Equipe"), Some("Point"))
    );
    // rename the series
    ts::rename_folder(&f, &m, Some(root), series.id, "Hebdo").unwrap();
    assert_eq!(
        m.get(mt.id).unwrap().export_path.as_deref(),
        Some("Equipe/Hebdo/a.md")
    );
    // delete refused while non-empty
    assert!(ts::delete_folder(&f, &m, Some(root), series.id).is_err());
    assert!(ts::delete_folder(&f, &m, Some(root), cat.id).is_err());
    // back to root then delete
    ts::set_meeting_folder(&f, &m, Some(root), mt.id, None).unwrap();
    assert!(root.join("a.md").is_file());
    ts::delete_folder(&f, &m, Some(root), series.id).unwrap();
    ts::delete_folder(&f, &m, Some(root), cat.id).unwrap();
    assert!(!root.join("Equipe").exists());
}

#[test]
fn a_foreign_file_blocks_the_deletion_and_a_name_clash_is_numbered() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let st = Stores::new();
    let (f, m) = (st.folders(), st.meetings());
    let cat = ts::create_folder(&f, Some(root), "Equipe", None).unwrap();
    fs::write(root.join("Equipe/notes.txt"), "kb").unwrap();
    assert!(ts::delete_folder(&f, &m, Some(root), cat.id).is_err());
    assert!(root.join("Equipe/notes.txt").is_file());
    let mt = exported(&m, root, "a.md");
    fs::write(root.join("Equipe/a.md"), "other").unwrap();
    let moved = ts::set_meeting_folder(&f, &m, Some(root), mt.id, Some(cat.id)).unwrap();
    assert_eq!(moved.export_path.as_deref(), Some("Equipe/a-2.md"));
    assert_eq!(
        fs::read_to_string(root.join("Equipe/a.md")).unwrap(),
        "other"
    );
}

#[test]
fn old_flat_folders_become_categories_and_their_files_move() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let st = Stores::new();
    let (f, m) = (st.folders(), st.meetings());
    let old = f.create("Clients").unwrap();
    let mt = exported(&m, root, "a.md");
    m.save(&m.get(mt.id).unwrap().with_folder(Some(old.id)))
        .unwrap();
    let unexported = m.create("U").unwrap().with_folder(Some(old.id));
    m.save(&unexported).unwrap();
    ts::sync(&f, &m, Some(root)).unwrap();
    assert!(root.join("Clients/a.md").is_file());
    let got = m.get(mt.id).unwrap();
    assert_eq!(
        (got.category.as_deref(), got.folder_id),
        (Some("Clients"), Some(old.id))
    );
    assert_eq!(
        m.get(unexported.id).unwrap().category.as_deref(),
        Some("Clients")
    );
    // idempotent
    ts::sync(&f, &m, Some(root)).unwrap();
    assert_eq!(f.list().unwrap().len(), 1);
}

#[test]
fn a_folder_whose_directory_vanished_is_forgotten_only_when_empty() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let st = Stores::new();
    let (f, m) = (st.folders(), st.meetings());
    ts::create_folder(&f, Some(root), "A", None).unwrap();
    ts::create_folder(&f, Some(root), "B", None).unwrap();
    let mt = exported(&m, root, "B/x.md");
    ts::sync(&f, &m, Some(root)).unwrap();
    fs::remove_dir_all(root.join("A")).unwrap();
    fs::remove_dir_all(root.join("B")).unwrap();
    ts::sync(&f, &m, Some(root)).unwrap();
    let names: Vec<_> = f.list().unwrap().into_iter().map(|x| x.name).collect();
    assert_eq!(names, vec!["B"]);
    assert!(m.get(mt.id).is_ok());
}
