use super::{allowed_name, directory, pin_root, verified_handle, Folders, Grant};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Component, Path},
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::Manager;

const STALE: &str = "The plan expired or a source changed. Refresh the index and review again.";
const CONFLICT: &str =
    "The destination already exists or cannot be verified. Choose a new folder name.";
const LIMIT: usize = 20;

#[derive(Default)]
pub struct Plans(Mutex<Option<Plan>>);

#[derive(Clone, Serialize)]
pub struct Review {
    pub(super) id: String,
    folder: String,
    copies: Vec<Copy>,
}

#[derive(Clone, Serialize, PartialEq)]
struct Copy {
    source: String,
    target: String,
    bytes: u64,
    #[serde(skip)]
    fingerprint: [u8; 32],
}

struct Plan {
    review: Review,
    files: Vec<(String, String)>,
    destination: String,
    name: String,
    expires: Instant,
    approved: bool,
}

fn fingerprint(grant: &Grant, id: &str, folder: &Path) -> Result<Copy, &'static str> {
    let (relative, stamp) = grant.with_index(|db| db.source(id))?.ok_or(STALE)?;
    let (mut pins, identity) = pin_root(&grant.root)?;
    if identity != grant.identity {
        return Err(STALE);
    }
    let mut path = grant.root.clone();
    let mut parts = Path::new(&relative).components().peekable();
    while let Some(Component::Normal(part)) = parts.next() {
        let name = part.to_str().ok_or(STALE)?;
        if !allowed_name(name) || grant.excluded.iter().any(|x| x.eq_ignore_ascii_case(name)) {
            return Err(STALE);
        }
        path.push(part);
        if parts.peek().is_some() {
            pins.push(directory(&path).map_err(|_| STALE)?.0);
        }
    }
    if path.strip_prefix(&grant.root).ok() != Some(Path::new(&relative)) {
        return Err(STALE);
    }
    let (mut file, identity) = verified_handle(&path, false).map_err(|_| STALE)?;
    let meta = file.metadata().map_err(|_| STALE)?;
    if stamp != format!("{identity:?}:{}:{}", meta.last_write_time(), meta.len()) {
        return Err(STALE);
    }
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        grant.active()?;
        let n = file.read(&mut buffer).map_err(|_| STALE)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let target = folder.join(path.file_name().ok_or(STALE)?);
    Ok(Copy {
        source: path.display().to_string(),
        target: target.display().to_string(),
        bytes: meta.len(),
        fingerprint: hash.finalize().into(),
    })
}

fn preview(
    folders: &Folders,
    files: &[(String, String)],
    destination: &str,
    name: &str,
) -> Result<Review, &'static str> {
    if files.is_empty() || files.len() > LIMIT {
        return Err("Select 1 to 20 indexed files.");
    }
    let dest = folders.get(destination)?;
    if !dest.copy_enabled {
        return Err("Choose a folder enabled for copy plans.");
    }
    if !allowed_name(name)
        || name.encode_utf16().count() > 80
        || name.contains(['*', '?', '<', '>', '|', '"'])
        || name.trim() != name
        || dest.excluded.iter().any(|x| x.eq_ignore_ascii_case(name))
        || matches!(
            name.split('.')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase()
                .as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    {
        return Err("Enter a valid new folder name.");
    }
    let (_pins, identity) = pin_root(&dest.root)?;
    if identity != dest.identity {
        return Err(STALE);
    }
    let folder = dest.root.join(name);
    if !matches!(folder.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Err(CONFLICT);
    }
    let mut copies: Vec<Copy> = Vec::new();
    for (grant, id) in files {
        let source = folders.get(grant)?;
        let item = fingerprint(&source, id, &folder)?;
        if copies
            .iter()
            .any(|c| c.target.to_lowercase() == item.target.to_lowercase())
        {
            return Err("Two selected files have the same destination name.");
        }
        if dest.excluded.iter().any(|x| {
            x.eq_ignore_ascii_case(
                Path::new(&item.target)
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap(),
            )
        }) {
            return Err("A target name is excluded by the destination grant.");
        }
        copies.push(item);
    }
    dest.active()?;
    Ok(Review {
        id: uuid::Uuid::new_v4().to_string(),
        folder: folder.display().to_string(),
        copies,
    })
}

impl Plans {
    pub fn clear(&self) {
        if let Ok(mut slot) = self.0.lock() {
            slot.take();
        }
    }

    pub(super) fn prepare(
        &self,
        folders: &Folders,
        files: Vec<(String, String)>,
        destination: String,
        name: String,
    ) -> Result<Review, &'static str> {
        let mut slot = self.0.lock().map_err(|_| STALE)?;
        *slot = None;
        let review = preview(folders, &files, &destination, &name)?;
        *slot = Some(Plan {
            review: review.clone(),
            files,
            destination,
            name,
            expires: Instant::now() + Duration::from_secs(300),
            approved: false,
        });
        Ok(review)
    }

    pub(super) fn decide(
        &self,
        folders: &Folders,
        id: &str,
        approve: bool,
        confirm: impl FnOnce(&Review) -> bool,
    ) -> Result<bool, &'static str> {
        let mut slot = self.0.lock().map_err(|_| STALE)?;
        if !slot
            .as_ref()
            .is_some_and(|p| p.review.id == id && !p.approved)
        {
            return Err(STALE);
        }
        let mut plan = slot.take().ok_or(STALE)?;
        if !approve {
            return Ok(false);
        }
        if Instant::now() >= plan.expires {
            return Err(STALE);
        }
        drop(slot);
        if !confirm(&plan.review) {
            return Ok(false);
        }
        let mut slot = self.0.lock().map_err(|_| STALE)?;
        if slot.is_some() || Instant::now() >= plan.expires {
            return Err(STALE);
        }
        let current = preview(folders, &plan.files, &plan.destination, &plan.name)?;
        if current.folder != plan.review.folder || current.copies != plan.review.copies {
            return Err(STALE);
        }
        plan.approved = true;
        *slot = Some(plan);
        Ok(true)
    }
}

#[tauri::command]
pub async fn prepare_plan(
    app: tauri::AppHandle,
    files: Vec<(String, String)>,
    destination: String,
    name: String,
) -> Result<Review, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Plans>()
            .prepare(&app.state::<Folders>(), files, destination, name)
    })
    .await
    .map_err(|_| STALE)?
}

#[tauri::command]
pub async fn decide_plan(
    app: tauri::AppHandle,
    id: String,
    approve: bool,
) -> Result<bool, &'static str> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Plans>().decide(&app.state::<Folders>(), &id, approve, |review| {
        let mut text = format!("Approve this copy plan? Approval records your decision only.\n\nCreate folder: {}", review.folder);
        for item in &review.copies {
            text.push_str(&format!("\n\nCopy {} \nTo {}", item.source, item.target));
        }
        rfd::MessageDialog::new().set_title("Mahdero copy plan").set_description(text)
            .set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes
    })).await.map_err(|_| STALE)?
}
