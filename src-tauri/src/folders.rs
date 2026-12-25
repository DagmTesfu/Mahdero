use serde::Serialize;
#[cfg(test)]
mod tests;
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io,
    os::windows::{fs::{MetadataExt, OpenOptionsExt}, io::AsRawHandle},
    path::{Component, Path, PathBuf, Prefix},
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
};
use uuid::Uuid;
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetFileInformationByHandle, GetFinalPathNameByHandleW,
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
};

const BLOCKED: u32 = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_REPARSE_POINT;
const MAX_ENTRIES: usize = 10_000;
const MAX_DEPTH: usize = 32;
const DENIED: &str = "Choose a visible folder on a local fixed drive outside system and credential locations.";

fn allowed_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with([' ', '.'])
        && !name.contains(['/', '\\', ':', '\0'])
        && !matches!(name.to_ascii_lowercase().as_str(),
            "windows" | "program files" | "program files (x86)" | "programdata" |
            "appdata" | "system volume information" | "$recycle.bin" |
            "credentials" | "passwords" | "secrets" | "node_modules" |
            "ntuser.dat" | "id_rsa" | "id_ed25519")
}

fn validate_root(root: &Path) -> Result<(), &'static str> {
    let mut parts = root.components();
    let Some(Component::Prefix(prefix)) = parts.next() else { return Err(DENIED) };
    let Prefix::Disk(letter) = prefix.kind() else { return Err(DENIED) };
    if parts.next() != Some(Component::RootDir) || parts.clone().next().is_none() {
        return Err(DENIED);
    }
    let drive = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // DRIVE_FIXED is the only supported volume type.
    if unsafe { GetDriveTypeW(drive.as_ptr()) } != 3 {
        return Err(DENIED);
    }
    let mut rebuilt = PathBuf::from(format!("{}:\\", letter as char));
    for part in parts {
        let Component::Normal(name) = part else { return Err(DENIED) };
        if !name.to_str().is_some_and(allowed_name) { return Err(DENIED); }
        rebuilt.push(name);
    }
    if rebuilt.as_os_str() != root.as_os_str() { return Err(DENIED); }
    Ok(())
}

#[derive(PartialEq, Eq)]
struct Identity(u32, u32, u32);

fn directory(path: &Path) -> io::Result<(File, Identity)> {
    // Open the directory itself, never its reparse target. Denying write/delete
    // sharing pins each component until the directory walk returns.
    let handle = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let meta = handle.metadata()?;
    if !meta.is_dir() || meta.file_attributes() & BLOCKED != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let mut final_path = vec![0u16; 32768];
    // The buffers are live for the calls and the file owns the Windows handle.
    let len = unsafe {
        if GetFileInformationByHandle(handle.as_raw_handle(), &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        GetFinalPathNameByHandleW(handle.as_raw_handle(), final_path.as_mut_ptr(), final_path.len() as u32, 0)
    } as usize;
    let expected = format!(r"\\?\{}", path.display());
    if len == 0 || len >= final_path.len() || !final_path[..len].iter().copied().eq(expected.encode_utf16()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok((handle, Identity(info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow)))
}

fn pin_root(root: &Path) -> Result<(Vec<File>, Identity), &'static str> {
    validate_root(root)?;
    let mut handles = Vec::new();
    let mut identity = Identity(0, 0, 0);
    // Check every ancestor in order so a junction cannot redirect the next open.
    for path in root.ancestors().collect::<Vec<_>>().into_iter().rev().skip(1) {
        let (handle, id) = directory(path).map_err(|_| DENIED)?;
        handles.push(handle);
        identity = id;
    }
    Ok((handles, identity))
}

#[derive(Serialize)]
struct Entry {
    id: String,
    name: String,
}

#[derive(Default, Serialize)]
pub struct Listing {
    files: Vec<Entry>,
    skipped: usize,
    limited: bool,
    #[serde(skip)]
    visited: usize,
}

struct Grant {
    root: PathBuf,
    identity: Identity,
    excluded: Vec<String>,
    revoked: AtomicBool,
}

impl Grant {
    fn new(root: PathBuf, excluded: Vec<String>) -> Result<Self, &'static str> {
        let (_, identity) = pin_root(&root)?;
        Ok(Self { root, identity, excluded, revoked: AtomicBool::new(false) })
    }

    fn active(&self) -> Result<(), &'static str> {
        if self.revoked.load(Ordering::Acquire) { Err("Folder access was revoked.") } else { Ok(()) }
    }

    fn scan(&self) -> Result<Listing, &'static str> {
        self.active()?;
        let (_pins, identity) = pin_root(&self.root)?;
        if self.identity != identity { return Err("Folder changed. Remove it and approve it again."); }
        let mut listing = Listing::default();
        self.walk(&self.root, 0, &mut listing)?;
        listing.files.sort_by(|a,b| a.name.cmp(&b.name));
        self.active()?;
        Ok(listing)
    }

    fn walk(&self, path: &Path, depth: usize, listing: &mut Listing) -> Result<(), &'static str> {
        self.active()?;
        let entries = fs::read_dir(path).map_err(|_| "Folder unavailable.")?;
        for entry in entries {
            self.active()?;
            if listing.visited >= MAX_ENTRIES {
                listing.limited = true;
                break;
            }
            listing.visited += 1;
            let Ok(entry) = entry else { listing.skipped += 1; continue };
            let name = entry.file_name();
            let Some(name) = name.to_str() else { listing.skipped += 1; continue };
            if !allowed_name(name) || self.excluded.iter().any(|x| x.eq_ignore_ascii_case(name)) {
                listing.skipped += 1;
                continue;
            }
            let Ok(metadata) = entry.metadata() else { listing.skipped += 1; continue };
            if metadata.file_attributes() & BLOCKED != 0 {
                listing.skipped += 1;
                continue;
            }
            let child = path.join(name);
            if metadata.is_dir() && depth < MAX_DEPTH {
                let Ok((_pin, _)) = directory(&child) else { listing.skipped += 1; continue };
                if self.walk(&child, depth + 1, listing).is_err() {
                    self.active()?;
                    listing.skipped += 1;
                }
                if listing.limited { break; }
            } else if metadata.is_file() {
                let relative = child.strip_prefix(&self.root).map_err(|_| DENIED)?;
                listing.files.push(Entry { id: Uuid::new_v4().to_string(), name: relative.display().to_string() });
            } else {
                listing.skipped += 1;
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Folders(Mutex<HashMap<String, Arc<Grant>>>);

#[derive(Serialize)]
pub struct Folder {
    id: String,
    path: String,
    excluded: Vec<String>,
}

impl Folders {
    fn add(&self, grant: Grant) -> Result<(), &'static str> {
        let mut map = self.0.lock().map_err(|_| "Folder access unavailable.")?;
        if map.values().any(|g| g.root == grant.root) { return Err("Folder already approved."); }
        map.insert(Uuid::new_v4().to_string(), Arc::new(grant));
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Arc<Grant>, &'static str> {
        self.0.lock().map_err(|_| "Folder access unavailable.")?
            .get(id).cloned().ok_or("Folder access unavailable.")
    }

    fn remove(&self, id: &str) -> Result<(), &'static str> {
        let mut map = self.0.lock().map_err(|_| "Folder access unavailable.")?;
        let grant = map.remove(id).ok_or("Folder access unavailable.")?;
        grant.revoked.store(true, Ordering::Release);
        Ok(())
    }
}

#[tauri::command]
pub fn folders(state: tauri::State<'_, Folders>) -> Result<Vec<Folder>, &'static str> {
    let map = state.0.lock().map_err(|_| "Folder access unavailable.")?;
    let mut folders: Vec<_> = map.iter().map(|(id, g)| Folder {
        id: id.clone(), path: g.root.display().to_string(), excluded: g.excluded.clone(),
    }).collect();
    folders.sort_by(|a,b| a.path.cmp(&b.path));
    Ok(folders)
}

#[tauri::command]
pub async fn choose_folder(app: tauri::AppHandle, excluded: Vec<String>) -> Result<bool, &'static str> {
    use tauri::Manager;
    if excluded.len() > 64 || excluded.iter().any(|name| name.len() > 255 || !allowed_name(name)) {
        return Err("Enter up to 64 plain folder or file names.");
    }
    tauri::async_runtime::spawn_blocking(move || {
        let Some(root) = rfd::FileDialog::new().set_title("Choose a folder for Mahdero").pick_folder() else { return Ok(false) };
        let grant = Grant::new(root, excluded)?;
        let question = format!("Allow Mahdero to list files in this folder and its subfolders until you close the app?\n\n{}", grant.root.display());
        if rfd::MessageDialog::new().set_title("Mahdero folder access")
            .set_description(question).set_buttons(rfd::MessageButtons::YesNo).show() != rfd::MessageDialogResult::Yes {
            return Ok(false);
        }
        app.state::<Folders>().add(grant)?;
        Ok(true)
    }).await.map_err(|_| "Could not open the folder picker.")?
}

#[tauri::command]
pub async fn list_files(app: tauri::AppHandle, id: String) -> Result<Listing, &'static str> {
    use tauri::Manager;
    let grant = app.state::<Folders>().get(&id)?;
    tauri::async_runtime::spawn_blocking(move || grant.scan()).await.map_err(|_| "Could not list files.")?
}

#[tauri::command]
pub fn revoke_folder(state: tauri::State<'_, Folders>, id: String) -> Result<(), &'static str> {
    state.remove(&id)
}
