//! The folders of the sidebar follow the export folder tree (P4, ADR 0025).
//!
//! A folder is a category (no parent) or a series (its parent is a category);
//! its directory is `<root>/<category>[/<series>]`. The disk is the truth: a
//! directory the knowledge base created becomes a folder at the next
//! [`sync`], a file it moved changes its meeting's folder (the meeting is
//! found by `mynota_id`, see [`crate::export_link`]).
//!
//! Creating, renaming, deleting and filing act on the disk first. Without an
//! export folder (`root` is `None`) only the stores change.

use std::fs;
use std::path::Path;

use crate::classement::{self, Location};
use crate::domain::{Folder, FolderId, Meeting, MeetingId};
use crate::error::AppError;
use crate::store::{FolderStore, MeetingStore};

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn store_err(message: impl Into<String>) -> AppError {
    AppError::Store(message.into())
}

/// The location a folder stands for.
pub fn location_of_folder(folders: &[Folder], id: FolderId) -> Option<Location> {
    let folder = folders.iter().find(|f| f.id == id)?;
    match folder.parent_id {
        None => Some(Location::new(Some(&folder.name), None)),
        Some(parent) => {
            let parent = folders.iter().find(|f| f.id == parent)?;
            Some(Location::new(Some(&parent.name), Some(&folder.name)))
        }
    }
}

/// The folder standing for `location`, `None` at the root.
pub fn folder_at(folders: &[Folder], location: &Location) -> Option<FolderId> {
    let category = location.category.as_deref()?;
    let category = folders
        .iter()
        .find(|f| f.parent_id.is_none() && same_name(&f.name, category))?;
    match location.series.as_deref() {
        None => Some(category.id),
        Some(series) => folders
            .iter()
            .find(|f| f.parent_id == Some(category.id) && same_name(&f.name, series))
            .map(|f| f.id),
    }
}

/// Creates the folder entries of `location` that are missing.
fn ensure_folders(
    folders: &dyn FolderStore,
    all: &mut Vec<Folder>,
    location: &Location,
) -> Result<(), AppError> {
    let Some(category) = location.category.as_deref() else {
        return Ok(());
    };
    let category_id = match folder_at(all, &Location::new(Some(category), None)) {
        Some(id) => id,
        None => {
            let created = folders.create_in(category, None)?;
            let id = created.id;
            all.push(created);
            id
        }
    };
    if let Some(series) = location.series.as_deref() {
        if folder_at(all, &Location::new(Some(category), Some(series))).is_none() {
            all.push(folders.create_in(series, Some(category_id))?);
        }
    }
    Ok(())
}

/// Brings the folders and the meetings in step with the export tree under
/// `root`. Safe to call often: it only writes what differs.
pub fn sync(
    folders: &dyn FolderStore,
    meetings: &dyn MeetingStore,
    root: Option<&Path>,
) -> Result<(), AppError> {
    let mut all = folders.list()?;
    let list = meetings.list()?;

    // Folders of the old flat layout: each becomes a category, its meetings
    // are filed there (and their files moved) before anything else.
    for meeting in &list {
        if meeting.category.is_none() && meeting.export_path.is_none() {
            if let Some(location) = meeting
                .folder_id
                .and_then(|id| location_of_folder(&all, id))
            {
                let updated = meeting.with_location(location.category, location.series);
                meetings.save(&updated)?;
            }
        } else if meeting.category.is_none()
            && meeting.folder_id.is_some()
            && meeting
                .export_path
                .as_deref()
                .is_some_and(|p| !p.contains('/'))
        {
            if let Some(location) = meeting
                .folder_id
                .and_then(|id| location_of_folder(&all, id))
            {
                if let Err(err) = refile_meeting(meetings, &all, root, meeting.id, &location) {
                    eprintln!("myna-app: moving a meeting into its category failed: {err}");
                }
            }
        }
    }
    let list = meetings.list()?;

    if let Some(root) = root.filter(|r| r.is_dir()) {
        let safe = |name: &str| classement::sanitize_segment(name).as_deref() == Some(name);
        for (category, series) in classement::scan_tree(root) {
            if !safe(&category) {
                continue;
            }
            ensure_folders(folders, &mut all, &Location::new(Some(&category), None))?;
            for name in series.into_iter().filter(|n| safe(n)) {
                ensure_folders(
                    folders,
                    &mut all,
                    &Location::new(Some(&category), Some(&name)),
                )?;
            }
        }
    }

    for meeting in &list {
        let location = match &meeting.export_path {
            Some(relative) => classement::location_of(relative),
            None => Location::new(meeting.category.as_deref(), meeting.series.as_deref()),
        };
        ensure_folders(folders, &mut all, &location)?;
        let folder_id = folder_at(&all, &location);
        if folder_id != meeting.folder_id
            || location.category != meeting.category
            || location.series != meeting.series
        {
            // Read again: a save made since the listing must not be lost.
            let current = meetings.get(meeting.id)?;
            meetings.save(
                &current
                    .with_location(location.category, location.series)
                    .with_folder(folder_id),
            )?;
        }
    }

    // A folder whose directory is gone and that holds nothing is forgotten.
    if let Some(root) = root.filter(|r| r.is_dir()) {
        let list = meetings.list()?;
        for folder in all.clone() {
            let dir = location_of_folder(&all, folder.id).map(|l| l.dir());
            let gone = dir.is_some_and(|d| !d.is_empty() && !root.join(&d).is_dir());
            let used = list.iter().any(|m| m.folder_id == Some(folder.id))
                || all.iter().any(|f| f.parent_id == Some(folder.id));
            if gone && !used {
                folders.delete(folder.id)?;
                all.retain(|f| f.id != folder.id);
            }
        }
    }
    Ok(())
}

/// `relative` moved into the folder of `location`, under a free name.
/// Returns the new relative path; the file is untouched when it is already
/// there or missing.
fn move_file(root: &Path, relative: &str, location: &Location) -> Result<String, AppError> {
    let name = classement::file_name_of(relative);
    let wanted = location.file(name);
    if wanted == relative {
        return Ok(relative.to_string());
    }
    let from = root.join(relative);
    if !from.is_file() {
        return Ok(relative.to_string());
    }
    classement::check_length(root, &wanted).map_err(AppError::Path)?;
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.to_string(), String::new()),
    };
    let mut target = wanted;
    let mut n = 1;
    while root.join(&target).exists() {
        n += 1;
        target = location.file(&format!("{stem}-{n}{ext}"));
        if n > 999 {
            return Err(store_err("no free file name in the destination folder"));
        }
    }
    let to = root.join(&target);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(&from, &to)?;
    Ok(target)
}

/// Files meeting `id` under `location`: its file moves there, its link and
/// its folder follow. The meeting's `category` and `series` are set even when
/// there is no file yet (the first export puts it there).
pub fn refile_meeting(
    meetings: &dyn MeetingStore,
    folders: &[Folder],
    root: Option<&Path>,
    id: MeetingId,
    location: &Location,
) -> Result<Meeting, AppError> {
    let meeting = meetings.get(id)?;
    let mut relative = meeting.export_path.clone();
    if let (Some(root), Some(current)) = (root, meeting.export_path.as_deref()) {
        relative = Some(move_file(root, current, location)?);
    }
    let updated = meeting
        .with_location(location.category.clone(), location.series.clone())
        .with_folder(folder_at(folders, location))
        .with_export_path(relative);
    if updated != meeting {
        meetings.save(&updated)?;
    }
    Ok(updated)
}

/// Files meeting `id` under folder `target` (`None`: the root).
pub fn set_meeting_folder(
    folders: &dyn FolderStore,
    meetings: &dyn MeetingStore,
    root: Option<&Path>,
    id: MeetingId,
    target: Option<FolderId>,
) -> Result<Meeting, AppError> {
    let all = folders.list()?;
    let location = match target {
        Some(folder) => location_of_folder(&all, folder)
            .ok_or_else(|| AppError::NotFound(folder.to_string()))?,
        None => Location::default(),
    };
    refile_meeting(meetings, &all, root, id, &location)
}

fn parent_of(all: &[Folder], parent: Option<FolderId>) -> Result<Option<&Folder>, AppError> {
    match parent {
        None => Ok(None),
        Some(id) => {
            let folder = all
                .iter()
                .find(|f| f.id == id)
                .ok_or_else(|| AppError::NotFound(id.to_string()))?;
            if folder.parent_id.is_some() {
                return Err(store_err("a series cannot contain another folder"));
            }
            Ok(Some(folder))
        }
    }
}

/// Creates a category (`parent` is `None`) or a series, directory included.
pub fn create_folder(
    folders: &dyn FolderStore,
    root: Option<&Path>,
    name: &str,
    parent: Option<FolderId>,
) -> Result<Folder, AppError> {
    let name = classement::sanitize_segment(name)
        .ok_or_else(|| store_err("folder name must not be blank or reserved"))?;
    let all = folders.list()?;
    let parent_folder = parent_of(&all, parent)?;
    if all
        .iter()
        .any(|f| f.parent_id == parent && same_name(&f.name, &name))
    {
        return Err(store_err("a folder with this name already exists"));
    }
    if let Some(root) = root {
        let location = Location::new(
            Some(parent_folder.map_or(name.as_str(), |p| p.name.as_str())),
            parent_folder.map(|_| name.as_str()),
        );
        classement::check_length(root, &format!("{}/x.md", location.dir()))
            .map_err(AppError::Path)?;
        fs::create_dir_all(root.join(location.dir()))?;
    }
    folders.create_in(&name, parent)
}

/// Renames a folder and its directory; the meetings below follow.
pub fn rename_folder(
    folders: &dyn FolderStore,
    meetings: &dyn MeetingStore,
    root: Option<&Path>,
    id: FolderId,
    name: &str,
) -> Result<Folder, AppError> {
    let all = folders.list()?;
    let existing = all
        .iter()
        .find(|f| f.id == id)
        .ok_or_else(|| AppError::NotFound(id.to_string()))?
        .clone();
    let Some(name) = classement::sanitize_segment(name) else {
        return Ok(existing);
    };
    if name == existing.name {
        return Ok(existing);
    }
    if all
        .iter()
        .any(|f| f.id != id && f.parent_id == existing.parent_id && same_name(&f.name, &name))
    {
        return Err(store_err("a folder with this name already exists"));
    }
    let old = location_of_folder(&all, id).unwrap_or_default();
    let updated = existing.with_name(&name);
    let mut renamed_all = all.clone();
    if let Some(slot) = renamed_all.iter_mut().find(|f| f.id == id) {
        *slot = updated.clone();
    }
    let new = location_of_folder(&renamed_all, id).unwrap_or_default();
    if let Some(root) = root {
        if root.join(old.dir()).is_dir() {
            classement::check_length(root, &format!("{}/x.md", new.dir()))
                .map_err(AppError::Path)?;
            fs::rename(root.join(old.dir()), root.join(new.dir())).map_err(|e| {
                store_err(format!(
                    "the folder could not be renamed (is it open elsewhere?): {e}"
                ))
            })?;
        }
    }
    for meeting in meetings.list()? {
        let inside = meeting.category.as_deref() == old.category.as_deref()
            && (old.series.is_none() || meeting.series.as_deref() == old.series.as_deref());
        if !inside || old.category.is_none() {
            continue;
        }
        let relative = meeting
            .export_path
            .as_deref()
            .and_then(|r| classement::rebase(r, &old.dir(), &new.dir()))
            .or(meeting.export_path.clone());
        let (category, series) = if old.series.is_none() {
            (new.category.clone(), meeting.series.clone())
        } else {
            (meeting.category.clone(), new.series.clone())
        };
        meetings.save(
            &meeting
                .with_location(category, series)
                .with_export_path(relative),
        )?;
    }
    folders.save(&updated)?;
    Ok(updated)
}

/// Deletes an empty folder (no meeting, no sub-folder, an empty directory).
pub fn delete_folder(
    folders: &dyn FolderStore,
    meetings: &dyn MeetingStore,
    root: Option<&Path>,
    id: FolderId,
) -> Result<(), AppError> {
    let all = folders.list()?;
    let location =
        location_of_folder(&all, id).ok_or_else(|| AppError::NotFound(id.to_string()))?;
    if all.iter().any(|f| f.parent_id == Some(id)) {
        return Err(store_err(
            "the folder still contains series: delete them first",
        ));
    }
    if meetings.list()?.iter().any(|m| m.folder_id == Some(id)) {
        return Err(store_err(
            "the folder is not empty: move its meetings first",
        ));
    }
    if let Some(root) = root {
        let dir = root.join(location.dir());
        if dir.is_dir() {
            // Only succeeds on an empty directory: a file of the knowledge
            // base in there is never removed.
            fs::remove_dir(&dir)
                .map_err(|_| store_err("the folder is not empty on disk: files are left in it"))?;
        }
    }
    folders.delete(id)
}

#[cfg(test)]
mod tests {
    // Exercised with in-memory stores in `tests/tree_sync.rs`.
}
