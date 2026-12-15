//! Integration tests of `folder_import`: a note without `mynota_id` is adopted
//! only inside the dedicated adoption folder; with none set, nothing is.

use std::collections::HashSet;
use std::fs;

use myna_app::export_link;
use myna_app::folder_import::import_folder;
use myna_app::store::folder_store::FsFolderStore;
use myna_app::store::fs_store::FsMeetingStore;
use myna_app::store::MeetingStore;

struct Fixture {
    data: tempfile::TempDir,
    kb: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let kb = tempfile::tempdir().unwrap();
        for (rel, text) in [
            ("README.md", "# Readme\n\nNot a meeting.\n"),
            ("Equipe/note.md", "# Une note\n\nTexte.\n"),
            ("Inbox/idee.md", "# Idee\n\nTexte a adopter.\n"),
        ] {
            let path = kb.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self {
            data: tempfile::tempdir().unwrap(),
            kb,
        }
    }

    fn run(&self, adopt_under: Option<&str>) -> (usize, usize) {
        let store = FsMeetingStore::new(self.data.path());
        let folders = FsFolderStore::new(self.data.path().to_path_buf());
        let report = import_folder(
            &store,
            &folders,
            self.kb.path(),
            &HashSet::new(),
            adopt_under,
        )
        .unwrap();
        (report.adopted, store.list().unwrap().len())
    }

    fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.kb.path().join(rel)).unwrap()
    }
}

#[test]
fn without_an_adoption_folder_no_note_is_adopted_or_modified() {
    let fx = Fixture::new();
    let before = ["README.md", "Equipe/note.md", "Inbox/idee.md"].map(|r| fx.text(r));

    let (adopted, meetings) = fx.run(None);

    assert_eq!((adopted, meetings), (0, 0));
    let after = ["README.md", "Equipe/note.md", "Inbox/idee.md"].map(|r| fx.text(r));
    assert_eq!(before, after);
}

#[test]
fn only_the_notes_of_the_adoption_folder_are_adopted() {
    let fx = Fixture::new();

    let (adopted, meetings) = fx.run(Some("Inbox"));

    assert_eq!((adopted, meetings), (1, 1));
    assert!(fx.text("Inbox/idee.md").contains("mynota_id"));
    assert!(fx.text("Inbox/idee.md").contains("Texte a adopter."));
    assert_eq!(fx.text("README.md"), "# Readme\n\nNot a meeting.\n");
    assert_eq!(fx.text("Equipe/note.md"), "# Une note\n\nTexte.\n");
    // A second pass adopts nothing more (the note now has its id).
    assert_eq!(fx.run(Some("Inbox")).0, 0);
    assert!(export_link::scan_untagged_under(fx.kb.path(), "Inbox").is_empty());
}
