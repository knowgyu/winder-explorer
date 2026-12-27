//! 빠른 이동 폴더 확인 (FR-48, 이슈 #5): 확실히 없어진 폴더만 기록에서 뺀다.

use std::path::Path;

use winder_shell::known::{FolderCheck, check_folder, drive_roots};

#[test]
fn only_a_folder_missing_from_an_open_root_is_gone() {
    let dir = std::env::temp_dir().join(format!("winder-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("file.txt");
    std::fs::write(&file, "x").unwrap();
    let check = |path: &Path| check_folder(&path.display().to_string());
    assert_eq!(check(&dir), FolderCheck::Exists);
    assert_eq!(check(&file), FolderCheck::Gone);
    assert_eq!(check(&dir.join("none").join("deep")), FolderCheck::Gone);
    std::fs::remove_dir_all(&dir).unwrap();

    let roots = drive_roots();
    let unplugged = (b'D'..=b'Z')
        .map(|c| format!("{}:\\", char::from(c)))
        .find(|root| !roots.contains(root))
        .unwrap();
    let on_unplugged = format!("{unplugged}work");
    assert_eq!(check_folder(&on_unplugged), FolderCheck::Unreachable);
}
