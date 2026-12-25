use super::*;
use tempfile::TempDir;

fn fixture() -> (TempDir, PathBuf) {
    // Windows normally places temp directories inside the blocked AppData tree.
    let temp = tempfile::Builder::new()
        .prefix("mahdero-test-")
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let canonical = fs::canonicalize(temp.path()).unwrap();
    let root = PathBuf::from(canonical.to_str().unwrap().strip_prefix(r"\\?\").unwrap()).join("approved");
    fs::create_dir(&root).unwrap();
    (temp, root)
}

#[test]
fn rejects_unsafe_roots_and_names() {
    let (_temp, root) = fixture();
    for path in [root.join(".."), root.join("data\\..\\outside"), root.join(".git"),
        PathBuf::from(r"C:\"), PathBuf::from(r"C:\Windows"), PathBuf::from(r"\\server\share"),
        PathBuf::from(r"\\?\C:\users"), PathBuf::from(r"C:\Users\me\AppData")] {
        assert!(validate_root(&path).is_err(), "{path:?}");
    }
    for name in ["..", ".", ".ssh", "a/b", "a\\b", "file:stream", "AppData", "credentials"] {
        assert!(!allowed_name(name));
    }
}

#[test]
fn enumerates_only_visible_approved_entries() {
    let (_temp, root) = fixture();
    fs::write(root.with_file_name("outside.txt"), "outside").unwrap();
    for folder in ["visible", "private", ".git", "credentials"] {
        fs::create_dir(root.join(folder)).unwrap();
        fs::write(root.join(folder).join("sample.txt"), "contents").unwrap();
    }
    fs::write(root.join(".hidden"), "hidden").unwrap();
    let grant = Grant::new(root, vec!["PRIVATE".into()]).unwrap();
    let listing = grant.scan().unwrap();
    assert_eq!(listing.files.len(), 1);
    assert_eq!(listing.files[0].name, r"visible\sample.txt");
    assert_eq!(listing.skipped, 4);
}

#[test]
fn junctions_cannot_be_selected_or_followed() {
    let (_temp, root) = fixture();
    let outside = root.with_file_name("outside");
    fs::create_dir(&outside).unwrap();
    fs::create_dir(outside.join("child")).unwrap();
    fs::write(outside.join("secret.txt"), "secret").unwrap();
    let link = root.join("junction");
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"]).arg(&link).arg(&outside).status().unwrap();
    assert!(status.success());
    assert!(Grant::new(link.clone(), vec![]).is_err());
    assert!(Grant::new(link.join("child"), vec![]).is_err());
    let listing = Grant::new(root, vec![]).unwrap().scan().unwrap();
    assert!(listing.files.is_empty());
    assert_eq!(listing.skipped, 1);
    fs::remove_dir(link).unwrap();
}

#[test]
fn moved_root_and_replacement_lose_access() {
    let (_temp, root) = fixture();
    let grant = Grant::new(root.clone(), vec![]).unwrap();
    fs::rename(&root, root.with_file_name("moved")).unwrap();
    fs::create_dir(&root).unwrap();
    assert!(grant.scan().is_err());
}

#[test]
fn unknown_and_revoked_ids_cannot_scan() {
    let (_temp, root) = fixture();
    let state = Folders::default();
    state.add(Grant::new(root.clone(), vec![]).unwrap()).unwrap();
    assert!(state.get(root.to_str().unwrap()).is_err());
    let id = state.0.lock().unwrap().keys().next().unwrap().clone();
    let retained = state.get(&id).unwrap();
    assert!(retained.scan().is_ok());
    state.remove(&id).unwrap();
    assert!(state.get(&id).is_err());
    assert!(retained.scan().is_err());
}
