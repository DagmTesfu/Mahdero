use super::*;
use tempfile::TempDir;

#[test]
fn copy_review_requires_consent_and_never_writes() {
    let (_temp, root) = fixture();
    fs::write(root.join("notes.txt"), "original").unwrap();
    let mut grant = Grant::new(root.clone(), vec![]).unwrap();
    let file = grant.refresh().unwrap().files[0].id.clone();
    grant.copy_enabled = true;
    let folders = Folders::default();
    folders.add(grant).unwrap();
    let id = folders.0.lock().unwrap().keys().next().unwrap().clone();
    let plans = plan::Plans::default();
    let create = |name: &str| {
        plans.prepare(
            &folders,
            vec![(id.clone(), file.clone())],
            id.clone(),
            name.into(),
        )
    };
    assert!(create("../escape").is_err());
    assert!(create("notes.txt").is_err());
    let first = create("Pack").unwrap();
    assert!(!plans
        .decide(&folders, &first.id, false, |_| panic!())
        .unwrap());
    assert!(plans.decide(&folders, &first.id, true, |_| true).is_err());
    let second = create("Pack").unwrap();
    assert!(plans.decide(&folders, &second.id, true, |_| true).unwrap());
    assert!(plans.decide(&folders, &second.id, true, |_| true).is_err());
    assert!(!root.join("Pack").exists());
    let third = create("Pack").unwrap();
    fs::write(root.join("notes.txt"), "changed source").unwrap();
    assert!(plans.decide(&folders, &third.id, true, |_| true).is_err());
    assert!(!root.join("Pack").exists());
}

pub(crate) fn fixture() -> (TempDir, PathBuf) {
    // Windows normally places temp directories inside the blocked AppData tree.
    let temp = tempfile::Builder::new()
        .prefix("mahdero-test-")
        .tempdir_in(std::env::current_dir().unwrap())
        .unwrap();
    let canonical = fs::canonicalize(temp.path()).unwrap();
    let root =
        PathBuf::from(canonical.to_str().unwrap().strip_prefix(r"\\?\").unwrap()).join("approved");
    fs::create_dir(&root).unwrap();
    (temp, root)
}

#[test]
fn rejects_unsafe_roots_and_names() {
    let (_temp, root) = fixture();
    for path in [
        root.join(".."),
        root.join("data\\..\\outside"),
        root.join(".git"),
        PathBuf::from(r"C:\"),
        PathBuf::from(r"C:\Windows"),
        PathBuf::from(r"\\server\share"),
        PathBuf::from(r"\\?\C:\users"),
        PathBuf::from(r"C:\Users\me\AppData"),
    ] {
        assert!(validate_root(&path).is_err(), "{path:?}");
    }
    for name in [
        "..",
        ".",
        ".ssh",
        "a/b",
        "a\\b",
        "file:stream",
        "AppData",
        "credentials",
    ] {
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
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&link)
        .arg(&outside)
        .status()
        .unwrap();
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
    state
        .add(Grant::new(root.clone(), vec![]).unwrap())
        .unwrap();
    assert!(state.get(root.to_str().unwrap()).is_err());
    let id = state.0.lock().unwrap().keys().next().unwrap().clone();
    let retained = state.get(&id).unwrap();
    assert!(retained.scan().is_ok());
    state.remove(&id).unwrap();
    assert!(state.get(&id).is_err());
    assert!(retained.scan().is_err());
}

#[test]
fn index_is_isolated_and_purged_on_revoke() {
    let (_temp, first) = fixture();
    let second = first.with_file_name("second");
    fs::create_dir(&second).unwrap();
    fs::write(first.join("alpha.txt"), "orchid ocean").unwrap();
    fs::write(second.join("beta.md"), "orchid mountain").unwrap();
    fs::write(first.with_file_name("outside.txt"), "orchid outside").unwrap();
    fs::hard_link(first.with_file_name("outside.txt"), first.join("link.txt")).unwrap();
    fs::create_dir(first.join("excluded")).unwrap();
    fs::write(first.join("excluded/secret.txt"), "orchid private").unwrap();
    let state = Folders::default();
    state
        .add(Grant::new(first.clone(), vec!["excluded".into()]).unwrap())
        .unwrap();
    state.add(Grant::new(second, vec![]).unwrap()).unwrap();
    let id = state
        .0
        .lock()
        .unwrap()
        .iter()
        .find(|(_, g)| g.root == first)
        .unwrap()
        .0
        .clone();
    let grant = state.get(&id).unwrap();
    let other = state
        .0
        .lock()
        .unwrap()
        .values()
        .find(|g| g.root != first)
        .unwrap()
        .clone();
    assert!(grant.search("orchid").unwrap().is_empty());
    grant.refresh().unwrap();
    other.refresh().unwrap();
    assert_eq!(grant.search("orchid").unwrap().len(), 1);
    assert_eq!(other.search("orchid").unwrap().len(), 1);
    assert!(grant.search("private").unwrap().is_empty());
    assert!(grant.search("outside").unwrap().is_empty());
    state.remove(&id).unwrap();
    assert!(grant.index.lock().unwrap().is_none());
    assert!(grant.search("orchid").is_err());
    assert!(grant.refresh().is_err());
    assert_eq!(other.search("mountain").unwrap().len(), 1);
}

#[test]
fn refresh_reuses_unchanged_rows_and_drops_stale_content() {
    let (_temp, root) = fixture();
    let file = root.join("notes.md");
    fs::write(&file, "azure sea").unwrap();
    fs::write(root.join("broken.docx"), "invalid archive").unwrap();
    fs::write(root.join("broken.pdf"), "invalid document").unwrap();
    fs::write(root.join("unknown.bin"), "secret").unwrap();
    let grant = Grant::new(root, vec![]).unwrap();
    let initial = grant.refresh().unwrap();
    assert_eq!(
        initial.files.iter().filter(|f| f.error.is_some()).count(),
        3
    );
    assert_eq!(grant.search("azure sea").unwrap().len(), 1);
    assert_eq!(grant.search("notes").unwrap().len(), 1);
    assert!(grant.search("secret").unwrap().is_empty());
    assert!(grant.search("\"*").unwrap().is_empty());
    let next = grant.refresh().unwrap();
    assert_eq!(initial.files[2].id, next.files[2].id);
    fs::write(&file, "new mountain text").unwrap();
    grant.refresh().unwrap();
    assert!(grant.search("azure").unwrap().is_empty());
    assert_eq!(grant.search("mount").unwrap().len(), 1);
    fs::remove_file(file).unwrap();
    grant.refresh().unwrap();
    assert!(grant.search("").unwrap().is_empty());
}

#[test]
fn docx_indexes_visible_text_and_decodes_entities() {
    use std::io::Write;
    let (_temp, root) = fixture();
    let mut archive = zip::ZipWriter::new(File::create(root.join("report.docx")).unwrap());
    archive
        .start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    archive.write_all(br#"<w:document xmlns:w="urn:test"><w:body><w:p><w:r><w:t>violet &amp; indigo</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
    archive.finish().unwrap();
    let grant = Grant::new(root, vec![]).unwrap();
    grant.refresh().unwrap();
    assert_eq!(grant.search("indigo").unwrap().len(), 1);
    assert!(grant.search("amp").unwrap().is_empty());
}
