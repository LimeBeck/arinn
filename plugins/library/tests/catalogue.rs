// SPDX-FileCopyrightText: 2026 Arinn contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Catalogue scans on temporary folders: names, NFO, availability, rename,
//! resume and import. No network mounts.

use arinn_plugin_library::{MountTables, Rules, Settings, Store, scan_shared, to_file_uri};
use arinn_protocol::{library::ImportCandidate, production::EntityRef, validation::ErrorCode};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("arinn-library-{}", Uuid::new_v4()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn concurrent_catalogue_fixtures_own_distinct_directories() {
    use std::{collections::HashSet, sync::Barrier, thread};

    const WORKERS: usize = 8;
    let start = Barrier::new(WORKERS);
    let fixtures: Vec<_> = thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    (0..16).map(|_| Scratch::new()).collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });

    let paths: HashSet<_> = fixtures.iter().map(Scratch::path).collect();
    assert_eq!(paths.len(), fixtures.len());
}

fn settings(root: &Path, probe: bool, ffprobe: PathBuf) -> Settings {
    Settings {
        autoscan: false,
        roots: vec![root.to_path_buf()],
        probe,
        ffprobe,
        ..Settings::default()
    }
}

/// A store that does not read the host's fstab and mountinfo (ADR-0115).
fn open(scratch: &Scratch) -> Store {
    let mut store = Store::open(&scratch.path().join("library.sqlite3")).unwrap();
    store.use_mount_tables(MountTables::default());
    store
}

/// One shared scan with the given mount tables.
fn scan_with(
    store: &Mutex<Store>,
    settings: &Settings,
    tables: &MountTables,
) -> Vec<(PathBuf, bool)> {
    store.lock().unwrap().use_mount_tables(tables.clone());
    scan_shared(store, settings).unwrap()
}

fn mount_line(point: &Path) -> String {
    format!("1 0 0:1 / {} rw - ext4 /dev/x rw\n", point.display())
}

fn file_uri(path: &Path) -> String {
    to_file_uri(path).unwrap()
}

fn kinds(store: &Store) -> Vec<String> {
    store
        .snapshot()
        .unwrap()
        .0
        .into_iter()
        .map(|collection| collection.kind)
        .collect()
}

#[test]
fn scans_films_series_artwork_and_hostile_nfo() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir_all(root.join("Show Name/Season 01")).unwrap();
    fs::write(root.join("Example (1999).mkv"), b"film").unwrap();
    fs::write(root.join("Example (1999)-poster.jpg"), b"poster").unwrap();
    fs::write(root.join("fanart.jpg"), b"fanart").unwrap();
    fs::write(root.join("Movie.1080p.mkv"), b"film").unwrap();
    fs::write(
        root.join("Show Name/Season 01/Show Name - S01E02 - Pilot.mkv"),
        b"episode",
    )
    .unwrap();
    fs::write(
        root.join("Show Name/tvshow.nfo"),
        b"<tvshow><title>Example Show</title><year>2010</year></tvshow>",
    )
    .unwrap();
    fs::write(
        root.join("Show Name/Season 01/Show Name - S01E02 - Pilot.nfo"),
        b"<episodedetails><title>The Pilot</title><season>1</season><episode>2</episode></episodedetails>",
    )
    .unwrap();
    let secret = scratch.path().join("secret.txt");
    fs::write(&secret, b"SECRET_FROM_ENTITY").unwrap();
    fs::write(root.join("Plain (2001).mkv"), b"film").unwrap();
    fs::write(
        root.join("Plain (2001).nfo"),
        format!(
            "<!DOCTYPE movie [<!ENTITY xxe SYSTEM \"file://{}\">]><movie><title>&xxe;</title><year>1999</year></movie>",
            secret.display()
        ),
    )
    .unwrap();
    let outside = scratch.path().join("outside.mkv");
    fs::write(&outside, b"outside").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("linked.mkv")).unwrap();

    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let (collections, items) = store.snapshot().unwrap();
    assert_eq!(
        collections
            .iter()
            .map(|collection| collection.kind.as_str())
            .collect::<Vec<_>>(),
        vec!["film", "series", "other"]
    );
    assert!(
        collections
            .iter()
            .all(|collection| !collection.id.is_empty())
    );

    let film = items.iter().find(|item| item.title == "Example").unwrap();
    assert_eq!(film.kind, "film");
    assert!(film.has_year && film.year == 1999);
    assert!(film.available);
    assert!(!film.poster.is_empty());
    assert!(!film.fanart.is_empty());
    assert_eq!(film.duration_us, -1);

    let resolution = items
        .iter()
        .find(|item| item.title == "Movie 1080p")
        .unwrap();
    assert!(!resolution.has_year);

    let episode = items.iter().find(|item| item.title == "The Pilot").unwrap();
    assert_eq!(episode.kind, "episode");
    assert_eq!(episode.season, 1);
    assert_eq!(episode.episode, 2);
    let series = items
        .iter()
        .find(|item| item.id == episode.parent_id)
        .unwrap();
    assert_eq!(series.kind, "series");
    assert_eq!(series.title, "Example Show");
    assert!(series.has_year && series.year == 2010);
    assert!(series.parent_id.is_empty());

    let plain = items.iter().find(|item| item.title == "Plain").unwrap();
    assert_eq!(plain.year, 2001);
    assert!(
        items
            .iter()
            .all(|item| !item.title.contains("SECRET_FROM_ENTITY"))
    );
    assert!(items.iter().all(|item| item.title != "linked"));
    assert_eq!(fs::read(&secret).unwrap(), b"SECRET_FROM_ENTITY");
}

// ADR-0085 (#311): anime `TVn` season folders beside each other form one
// series with a season each.
#[test]
fn tv_season_folders_form_one_series() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir_all(root.join("Show TV1")).unwrap();
    fs::create_dir_all(root.join("Show TV2")).unwrap();
    fs::write(root.join("Show TV1/01.mkv"), b"episode").unwrap();
    fs::write(
        root.join("Show TV1/[Group] Show - 02 [1080p].mkv"),
        b"episode",
    )
    .unwrap();
    fs::write(root.join("Show TV2/Show TV2 [01].mkv"), b"episode").unwrap();

    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let (_, items) = store.snapshot().unwrap();
    let series: Vec<_> = items.iter().filter(|item| item.kind == "series").collect();
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].title, "Show");
    let mut episodes: Vec<(u32, u32)> = items
        .iter()
        .filter(|item| item.kind == "episode")
        .map(|item| {
            assert_eq!(item.parent_id, series[0].id);
            (item.season, item.episode)
        })
        .collect();
    episodes.sort();
    assert_eq!(episodes, vec![(1, 1), (1, 2), (2, 1)]);
    assert!(items.iter().all(|item| item.kind != "film"));
}

// ADR-0109 (#361): release folders `<Title> [...] S01` and `<Title> S02`
// form one series; their files' ` - NN` numbers are the episodes.
#[test]
fn season_only_folders_form_one_series() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    let first = root.join("Show Name [WEB-DL 1080p] S01");
    let second = root.join("Show Name S02");
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&second).unwrap();
    for number in 1..=2 {
        fs::write(
            first.join(format!("Short - {number:02} [1080p AVC] [ENG SUB].mkv")),
            b"episode",
        )
        .unwrap();
    }
    fs::write(second.join("Short - 01 [1080p].mkv"), b"episode").unwrap();

    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let (_, items) = store.snapshot().unwrap();
    let series: Vec<_> = items.iter().filter(|item| item.kind == "series").collect();
    assert_eq!(series.len(), 1);
    assert_eq!(series[0].title, "Show Name");
    let mut episodes: Vec<(u32, u32)> = items
        .iter()
        .filter(|item| item.kind == "episode")
        .map(|item| {
            assert_eq!(item.parent_id, series[0].id);
            (item.season, item.episode)
        })
        .collect();
    episodes.sort();
    assert_eq!(episodes, vec![(1, 1), (1, 2), (2, 1)]);
    assert!(items.iter().all(|item| item.kind != "film"));
}

#[test]
fn hard_links_keep_one_resume_when_either_name_disappears() {
    for remove_original in [true, false] {
        let scratch = Scratch::new();
        let root = scratch.path().join("root");
        fs::create_dir(&root).unwrap();
        let original = root.join("Film.mkv");
        let alias = root.join("Alias.mkv");
        fs::write(&original, b"film").unwrap();
        fs::hard_link(&original, &alias).unwrap();
        let scan = settings(&root, false, PathBuf::from("ffprobe"));
        let mut store = open(&scratch);
        store.scan(&scan).unwrap();
        let items = store.snapshot().unwrap().1;
        assert_eq!(items.len(), 1);
        let id = &items[0].id;
        store.set_progress(id, 18_000_000, -1, false).unwrap();
        store.scan(&scan).unwrap();
        assert_eq!(store.snapshot().unwrap().1.len(), 1);
        drop(store);
        let (removed, kept) = if remove_original {
            (&original, &alias)
        } else {
            (&alias, &original)
        };
        fs::remove_file(removed).unwrap();
        let mut store = open(&scratch);
        store.scan(&scan).unwrap();
        assert_eq!(store.snapshot().unwrap().1.len(), 1);
        assert_eq!(store.resumes().unwrap().len(), 1);
        let launch = store.launch(id).unwrap();
        assert_eq!(launch.uri, file_uri(kept));
        assert_eq!(launch.start_position_us, 18_000_000);
    }
}

#[test]
fn hard_links_converging_on_two_known_paths_keep_the_matching_item() {
    check_converged_links(LinkUpdate::Rescan);
}

#[test]
fn importing_the_surviving_hard_link_keeps_the_matching_item() {
    check_converged_links(LinkUpdate::ImportAfterRemoval);
}

#[test]
fn importing_a_hard_link_does_not_restore_the_displaced_item() {
    check_converged_links(LinkUpdate::ImportBothPresent);
}

#[test]
fn remapping_an_import_to_a_hard_link_preserves_history() {
    check_converged_links(LinkUpdate::Remap);
}

#[test]
fn hard_links_keep_the_matching_history_after_mount_recovery() {
    check_converged_links(LinkUpdate::Remount);
}

enum LinkUpdate {
    Rescan,
    ImportAfterRemoval,
    ImportBothPresent,
    Remap,
    Remount,
}

fn check_converged_links(update: LinkUpdate) {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    let other = scratch.path().join("other");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&other).unwrap();
    let film = root.join("Original.mkv");
    let alias = root.join("Alias.mkv");
    fs::write(&film, b"film").unwrap();
    fs::copy(&film, &alias).unwrap();
    let timestamp = fs::metadata(&film).unwrap().modified().unwrap();
    fs::File::options()
        .write(true)
        .open(&alias)
        .unwrap()
        .set_modified(timestamp)
        .unwrap();
    fs::hard_link(&film, other.join("Separate.mkv")).unwrap();
    let mut scan = settings(&root, false, PathBuf::from("ffprobe"));
    scan.roots.push(other);
    let mut store = open(&scratch);
    store.scan(&scan).unwrap();
    let items = store.snapshot().unwrap().1;
    assert_eq!(items.len(), 3);
    let id = &items.iter().find(|row| row.title == "Original").unwrap().id;
    let replaced = &items.iter().find(|row| row.title == "Alias").unwrap().id;
    store.set_progress(replaced, 7_000_000, -1, false).unwrap();
    store.set_progress(id, 18_000_000, -1, false).unwrap();
    fs::remove_file(&alias).unwrap();
    fs::hard_link(&film, &alias).unwrap();
    for _ in 0..2 {
        store.scan(&scan).unwrap();
        let items = store.snapshot().unwrap().1;
        assert_eq!(items.iter().filter(|row| row.available).count(), 2);
        assert!(
            items
                .iter()
                .any(|row| row.available && row.title == "Separate")
        );
        assert_eq!(store.launch(id).unwrap().start_position_us, 18_000_000);
    }
    let candidate = |path: &Path| ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "links".into(),
        },
        file_uri: file_uri(path),
        completion_id: "output".into(),
    };
    if matches!(update, LinkUpdate::Remap) {
        assert_eq!(
            store.import(&[candidate(&film)]).unwrap(),
            std::slice::from_ref(id)
        );
    }
    if matches!(update, LinkUpdate::Remount) {
        let away = scratch.path().join("away");
        fs::rename(&root, &away).unwrap();
        store.scan(&scan).unwrap();
        fs::rename(&away, &root).unwrap();
        store.scan(&scan).unwrap();
        assert_eq!(store.launch(id).unwrap().start_position_us, 18_000_000);
    }
    if !matches!(update, LinkUpdate::ImportBothPresent) {
        fs::remove_file(&film).unwrap();
    }
    if !matches!(update, LinkUpdate::Rescan | LinkUpdate::Remount) {
        let candidate = candidate(&alias);
        for _ in 0..2 {
            let ids = store.import(std::slice::from_ref(&candidate)).unwrap();
            assert_eq!(ids, std::slice::from_ref(id));
            assert!(store.launch(replaced).is_err());
        }
    }
    if matches!(update, LinkUpdate::ImportBothPresent) {
        fs::remove_file(&film).unwrap();
    }
    drop(store);
    let mut store = open(&scratch);
    for _ in 0..2 {
        store.scan(&scan).unwrap();
        let continued = store.launch(id).unwrap();
        assert_eq!(continued.uri, file_uri(&alias));
        assert_eq!(continued.start_position_us, 18_000_000);
        assert!(store.launch(replaced).is_err());
        let resumes = store.resumes().unwrap();
        assert_eq!(
            resumes
                .iter()
                .find(|r| &r.content_id == replaced)
                .unwrap()
                .position_us,
            7_000_000
        );
    }
}

#[test]
fn in_root_symlink_is_one_catalogue_item() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let video = root.join("Feature (2008).mkv");
    fs::write(&video, b"film").unwrap();
    std::os::unix::fs::symlink(&video, root.join("alias.mkv")).unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let films: Vec<_> = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .filter(|item| item.kind == "film")
        .collect();
    assert_eq!(films.len(), 1);
    assert!(films[0].available);
}

#[test]
fn an_unmounted_share_is_unavailable_not_empty() {
    // #556 (ADR-0115, AC-15): a share listed in fstab with `nofail` leaves an
    // empty mount point behind. The mount tables are given to the scan, so
    // no real mount is needed.
    let scratch = Scratch::new();
    let root = scratch.path().join("share");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Kept (2004).mkv"), b"a").unwrap();
    fs::write(root.join("Other (2005).mkv"), b"b").unwrap();
    let fstab = format!("//nas/films {} cifs nofail 0 0\n", root.display());
    let mounted = MountTables::from_text(
        &fstab,
        Some(&format!(
            "{}{}",
            mount_line(Path::new("/")),
            mount_line(&root)
        )),
    );
    let away = MountTables::from_text(&fstab, Some(&mount_line(Path::new("/"))));
    let store = Mutex::new(open(&scratch));
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    assert_eq!(
        scan_with(&store, &configured, &mounted),
        vec![(root.clone(), true)]
    );
    let before = store.lock().unwrap().snapshot().unwrap().1;
    assert_eq!(before.len(), 2);
    assert!(before.iter().all(|item| item.available));

    // The share goes away: its mount point is an empty folder.
    fs::remove_file(root.join("Kept (2004).mkv")).unwrap();
    fs::remove_file(root.join("Other (2005).mkv")).unwrap();
    assert_eq!(
        scan_with(&store, &configured, &away),
        vec![(root.clone(), false)]
    );
    let after = store.lock().unwrap().snapshot().unwrap().1;
    assert_eq!(after.len(), 2);
    assert!(after.iter().all(|item| !item.available));
    for item in &before {
        assert!(after.iter().any(|kept| kept.id == item.id));
    }

    // The share is back with its files: the same items are available again.
    fs::write(root.join("Kept (2004).mkv"), b"a").unwrap();
    fs::write(root.join("Other (2005).mkv"), b"b").unwrap();
    scan_with(&store, &configured, &mounted);
    let back = store.lock().unwrap().snapshot().unwrap().1;
    assert_eq!(back.len(), 2);
    assert!(back.iter().all(|item| item.available));
    for item in &before {
        assert!(back.iter().any(|kept| kept.id == item.id));
    }
}

#[test]
fn a_really_empty_folder_stays_available() {
    // No fstab entry covers it: emptied by the user, it stays available and
    // its items are missing one by one, as before (ADR-0056).
    let scratch = Scratch::new();
    let root = scratch.path().join("plain");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Kept (2004).mkv"), b"a").unwrap();
    let store = Mutex::new(open(&scratch));
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    let tables = MountTables::from_text(
        "UUID=1 / ext4 defaults 0 1\n//nas/films /mnt/elsewhere cifs nofail 0 0\n",
        Some("1 0 0:1 / / rw - ext4 /dev/x rw\n"),
    );
    scan_with(&store, &configured, &tables);
    fs::remove_file(root.join("Kept (2004).mkv")).unwrap();
    assert_eq!(
        scan_with(&store, &configured, &tables),
        vec![(root.clone(), true)]
    );
    let items = store.lock().unwrap().snapshot().unwrap().1;
    assert_eq!(items.len(), 1);
    assert!(!items[0].available);
}

#[test]
fn a_folder_with_files_under_an_away_fstab_entry_stays_available() {
    // Review of #557: a stale `nofail` entry whose mount point now holds real
    // files on the parent filesystem, or any share fstab does not list,
    // mounted there, is never the empty mount point of an away share.
    let scratch = Scratch::new();
    let root = scratch.path().join("stale");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Local (2006).mkv"), b"a").unwrap();
    let store = Mutex::new(open(&scratch));
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    let away = MountTables::from_text(
        &format!("/dev/old {} ext4 nofail 0 0\n", root.display()),
        Some(&mount_line(Path::new("/"))),
    );
    assert_eq!(
        scan_with(&store, &configured, &away),
        vec![(root.clone(), true)]
    );
    let items = store.lock().unwrap().snapshot().unwrap().1;
    assert_eq!(items.len(), 1);
    assert!(items[0].available);
}

#[test]
fn import_under_an_unavailable_nested_root_is_refused() {
    // Codex review of #557: an unavailable inner root never falls back to
    // the outer root, whose walk skips the inner one.
    if !run_without_root("import_under_an_unavailable_nested_root_is_refused") {
        return;
    }
    let scratch = Scratch::new();
    let outer = scratch.path().join("outer");
    let inner = outer.join("inner");
    fs::create_dir_all(&inner).unwrap();
    let mut store = open(&scratch);
    let mut configured = settings(&outer, false, PathBuf::from("ffprobe"));
    configured.roots.push(inner.clone());
    store.scan(&configured).unwrap();
    // A finished download lands in the inner root, which then cannot be
    // listed; the file is still reachable.
    let video = inner.join("Fresh (2012).mkv");
    fs::write(&video, b"film").unwrap();
    let _restore = ModeGuard(inner.clone());
    fs::set_permissions(&inner, fs::Permissions::from_mode(0o300)).unwrap();
    assert!(video.is_file());
    let candidate = ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-nested".into(),
        },
        file_uri: file_uri(&video),
        completion_id: "done-nested".into(),
    };
    assert_eq!(store.import(&[candidate]), Err(ErrorCode::Unavailable));
    assert!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .all(|item| item.title != "Fresh")
    );
}

#[test]
fn missing_file_and_unavailable_root_keep_the_uuid() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Kept (2004).mkv"), b"a").unwrap();
    fs::write(root.join("Gone (2005).mkv"), b"b").unwrap();
    let mut store = open(&scratch);
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    store.scan(&configured).unwrap();
    let (_, items) = store.snapshot().unwrap();
    let kept = items
        .iter()
        .find(|item| item.title == "Kept")
        .unwrap()
        .id
        .clone();
    let gone = items
        .iter()
        .find(|item| item.title == "Gone")
        .unwrap()
        .id
        .clone();
    store
        .set_progress(&gone, 5_000_000, 60_000_000, false)
        .unwrap();

    fs::remove_file(root.join("Gone (2005).mkv")).unwrap();
    store.scan(&configured).unwrap();
    let (_, items) = store.snapshot().unwrap();
    let missing = items.iter().find(|item| item.id == gone).unwrap();
    assert!(!missing.available);
    assert!(items.iter().find(|item| item.id == kept).unwrap().available);
    let resume = store
        .resumes()
        .unwrap()
        .into_iter()
        .find(|resume| resume.content_id == gone)
        .unwrap();
    assert_eq!(resume.position_us, 5_000_000);

    fs::write(root.join("Gone (2005).mkv"), b"b").unwrap();
    store.scan(&configured).unwrap();
    assert!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .find(|item| item.id == gone)
            .unwrap()
            .available
    );

    let away = scratch.path().join("away");
    fs::rename(&root, &away).unwrap();
    store.scan(&configured).unwrap();
    let (_, items) = store.snapshot().unwrap();
    assert!(items.iter().all(|item| !item.available));
    assert!(items.iter().any(|item| item.id == kept));
    assert_eq!(
        store
            .resumes()
            .unwrap()
            .iter()
            .find(|resume| resume.content_id == gone)
            .unwrap()
            .position_us,
        5_000_000
    );
    fs::rename(&away, &root).unwrap();
    store.scan(&configured).unwrap();
    assert!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .find(|item| item.id == kept)
            .unwrap()
            .available
    );
}

#[test]
fn rename_inside_a_root_keeps_the_uuid() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Before (1991).mkv"), b"same").unwrap();
    let mut store = open(&scratch);
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    store.scan(&configured).unwrap();
    let id = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.kind == "film")
        .unwrap()
        .id;
    fs::rename(
        root.join("Before (1991).mkv"),
        root.join("After (1991).mkv"),
    )
    .unwrap();
    store.scan(&configured).unwrap();
    let items = store.snapshot().unwrap().1;
    let renamed = items.iter().find(|item| item.id == id).unwrap();
    assert_eq!(renamed.title, "After");
    assert!(renamed.available);
    assert_eq!(items.iter().filter(|item| item.kind == "film").count(), 1);
}

// #658 (ADR-0128): a rule change reclassifies a film as an episode at the
// next scan. The item keeps its id, resume position and discovery time; no
// duplicate is left and nothing on disk changes.
#[test]
fn changed_rules_reclassify_without_losing_identity_or_progress() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    let folder = root.join("Synthetic Show 2nd Season");
    fs::create_dir_all(&folder).unwrap();
    let video = folder.join("Synthetic Show 2nd Season - 01.mkv");
    fs::write(&video, b"episode").unwrap();
    let mut store = open(&scratch);
    let mut without_ordinal = settings(&root, false, PathBuf::from("ffprobe"));
    without_ordinal.recognition = Rules::from_value(&serde_json::json!({
        "disable": ["ordinal-season"]
    }))
    .unwrap();
    store.scan(&without_ordinal).unwrap();
    let (_, items) = store.snapshot().unwrap();
    let film = items
        .iter()
        .find(|item| item.kind == "film")
        .unwrap()
        .clone();
    assert!(items.iter().all(|item| item.kind != "episode"));
    let duration = 24 * 60 * 1_000_000;
    store
        .set_progress(&film.id, 300_000_000, duration, false)
        .unwrap();
    let added = store.additions().unwrap()[0].added_at_us;

    // The default rules know `2nd Season`.
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let (_, items) = store.snapshot().unwrap();
    assert!(items.iter().all(|item| item.kind != "film"), "{items:?}");
    let episode = items.iter().find(|item| item.kind == "episode").unwrap();
    assert_eq!(episode.id, film.id);
    assert_eq!((episode.season, episode.episode), (2, 1));
    let series = items.iter().find(|item| item.kind == "series").unwrap();
    assert_eq!(series.title, "Synthetic Show");
    assert_eq!(episode.parent_id, series.id);
    assert_eq!(
        items.iter().filter(|item| item.kind == "episode").count(),
        1
    );
    let resume = store
        .resumes()
        .unwrap()
        .into_iter()
        .find(|resume| resume.content_id == film.id)
        .unwrap();
    assert_eq!(resume.position_us, 300_000_000);
    let additions = store.additions().unwrap();
    assert_eq!(additions[0].id, series.id);
    assert_eq!(additions[0].added_at_us, added);
    assert!(video.is_file());
}

#[test]
fn paused_seek_survives_reopen_until_playback_in_the_credits() {
    const S: i64 = 1_000_000;
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Feature.mkv"), b"film").unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let id = store.snapshot().unwrap().1[0].id.clone();
    for second in [205, 215, 215, 299, 215] {
        store.set_position(&id, second * S, 300 * S).unwrap();
        assert!(!store.resumes().unwrap()[0].completed);
    }
    drop(store);
    let mut store = open(&scratch);
    let row = &store.resumes().unwrap()[0];
    assert_eq!(row.position_us, 215 * S);
    assert!(!row.completed);
    assert_eq!(
        store.launch_for_playback(&id).unwrap().0.start_position_us,
        215 * S
    );
    store.set_progress(&id, 220 * S, 300 * S, false).unwrap();
    assert!(store.resumes().unwrap()[0].completed);
    store.set_position(&id, 205 * S, 300 * S).unwrap();
    assert!(store.resumes().unwrap()[0].completed);
}

#[test]
fn resume_rules_and_launch_position() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Feature (2020).mkv"), b"film").unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let id = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.kind == "film")
        .unwrap()
        .id;
    let duration = 2 * 60 * 60 * 1_000_000;
    store
        .set_progress(&id, duration - 1_000_000, duration, false)
        .unwrap();
    assert!(!store.resumes().unwrap()[0].completed);
    store
        .set_progress(&id, duration - 100_000_000, duration, false)
        .unwrap();
    store
        .set_progress(&id, duration - 86_000_000, duration, false)
        .unwrap();
    assert!(store.resumes().unwrap()[0].completed);
    let source = store.launch(&id).unwrap();
    assert_eq!(source.local_id, id);
    assert!(source.uri.starts_with("file:///"));
    assert!(!source.uri.contains(' '));
    assert_eq!(source.start_position_us, 0);

    store.restart(&id).unwrap();
    let resume = &store.resumes().unwrap()[0];
    assert!(!resume.completed);
    assert_eq!(resume.position_us, 0);
    store.set_progress(&id, 8_000_000, duration, false).unwrap();
    assert_eq!(store.launch(&id).unwrap().start_position_us, 8_000_000);

    store.set_progress(&id, 1_000, 60_000_000, false).unwrap();
    assert!(!store.resumes().unwrap()[0].completed);
    store
        .set_progress(&id, 60_000_000, 60_000_000, true)
        .unwrap();
    assert!(store.resumes().unwrap()[0].completed);
    assert_eq!(store.launch(&id).unwrap().start_position_us, 0);
}

// #373 / ADR-0090: playing a completed item again is a rewatch. Its position
// is kept when the viewer stops in the middle, and the end completes it again.
#[test]
fn rewatching_a_completed_item_resumes_where_it_stopped() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Show S01E01.mkv"), b"episode").unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let id = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.kind == "episode")
        .unwrap()
        .id;
    let duration = 24 * 60 * 1_000_000;
    store.set_progress(&id, duration, duration, true).unwrap();
    assert!(store.resumes().unwrap()[0].completed);

    let (source, restarted) = store.launch_for_playback(&id).unwrap();
    assert_eq!(source.start_position_us, 0);
    assert!(restarted);
    let resume = &store.resumes().unwrap()[0];
    assert!(!resume.completed);
    assert_eq!(resume.position_us, 0);

    // Watched to the middle, then stopped: Continue resumes there.
    store
        .set_progress(&id, 10_000_000, duration, false)
        .unwrap();
    store
        .set_progress(&id, 16 * 60 * 1_000_000, duration, false)
        .unwrap();
    let (again, restarted) = store.launch_for_playback(&id).unwrap();
    assert!(!restarted);
    assert_eq!(again.start_position_us, 16 * 60 * 1_000_000);

    // Reaching the end completes it again.
    store.set_progress(&id, duration, duration, true).unwrap();
    assert!(store.resumes().unwrap()[0].completed);
}

#[test]
fn import_is_idempotent_per_completion_id() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let video = root.join("Imported (2012).mkv");
    fs::write(&video, b"imported").unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let candidate = ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-1".into(),
        },
        file_uri: file_uri(&video),
        completion_id: "done-1".into(),
    };
    let first = store.import(std::slice::from_ref(&candidate)).unwrap();
    let second = store.import(std::slice::from_ref(&candidate)).unwrap();
    assert_eq!(first, second);
    assert_eq!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .filter(|item| item.kind == "film")
            .count(),
        1
    );
    let mut again = candidate.clone();
    again.completion_id = "done-2".into();
    let third = store.import(std::slice::from_ref(&again)).unwrap();
    assert_eq!(third, first);
    assert_eq!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .filter(|item| item.kind == "film")
            .count(),
        1
    );
    let outside = scratch.path().join("outside.mkv");
    fs::write(&outside, b"nope").unwrap();
    let mut rejected = candidate.clone();
    rejected.completion_id = "done-3".into();
    rejected.file_uri = file_uri(&outside);
    assert_eq!(
        store.import(std::slice::from_ref(&rejected)),
        Err(ErrorCode::InvalidArgument)
    );
}

#[test]
fn remapped_completion_tracks_a_rename_then_a_different_target() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let settings = settings(&root, false, PathBuf::from("ffprobe"));
    let mut store = open(&scratch);
    store.scan(&settings).unwrap();
    let original = root.join("Original.mkv");
    let moved = root.join("Moved.mkv");
    let replacement = root.join("Other.mkv");
    let candidate = |path: &Path| ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-remap".into(),
        },
        file_uri: file_uri(path),
        completion_id: "output".into(),
    };
    fs::write(&original, b"original").unwrap();
    let first = store.import(&[candidate(&original)]).unwrap();
    store
        .set_progress(&first[0], 12_000_000, -1, false)
        .unwrap();
    let added = store.additions().unwrap();
    fs::rename(&original, &moved).unwrap();
    assert_eq!(store.import(&[candidate(&moved)]).unwrap(), first);
    let source = store.launch(&first[0]).unwrap();
    assert_eq!(source.uri, file_uri(&moved));
    assert_eq!(source.start_position_us, 12_000_000);
    assert_eq!(store.additions().unwrap(), added);
    assert_eq!(store.snapshot().unwrap().1.len(), 1);
    drop(store);

    let mut store = open(&scratch);
    store.scan(&settings).unwrap();
    assert_eq!(store.import(&[candidate(&moved)]).unwrap(), first);
    assert_eq!(
        store.launch(&first[0]).unwrap().start_position_us,
        12_000_000
    );
    fs::write(&replacement, b"unrelated").unwrap();
    fs::remove_file(&moved).unwrap();
    // The next scan might still be discovering files when the remap arrives.
    let changed = store.import(&[candidate(&replacement)]).unwrap();
    assert_ne!(first, changed);
    let source = store.launch(&changed[0]).unwrap();
    assert_eq!(source.uri, file_uri(&replacement));
    assert_eq!(source.start_position_us, 0);
    assert_eq!(store.import(&[candidate(&replacement)]).unwrap(), changed);
    assert_eq!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .filter(|i| i.available)
            .count(),
        1
    );
    drop(store);

    let mut store = open(&scratch);
    store.scan(&settings).unwrap();
    assert_eq!(store.import(&[candidate(&replacement)]).unwrap(), changed);
    assert_eq!(
        store.launch(&changed[0]).unwrap().uri,
        file_uri(&replacement)
    );
}

#[test]
fn remapped_completion_never_bypasses_root_or_file_checks() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let mut store = open(&scratch);
    let settings = settings(&root, false, PathBuf::from("ffprobe"));
    store.scan(&settings).unwrap();
    let video = root.join("Video.mkv");
    fs::write(&video, b"video").unwrap();
    let mut candidate = ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job".into(),
        },
        file_uri: file_uri(&video),
        completion_id: "output".into(),
    };
    let first = store.import(std::slice::from_ref(&candidate)).unwrap();
    let offline = scratch.path().join("offline");
    fs::rename(&root, &offline).unwrap();
    store.scan(&settings).unwrap();
    assert_eq!(
        store.import(std::slice::from_ref(&candidate)),
        Err(ErrorCode::Unavailable)
    );
    fs::rename(&offline, &root).unwrap();
    assert_eq!(
        store.import(std::slice::from_ref(&candidate)).unwrap(),
        first
    );
    assert_eq!(store.launch(&first[0]).unwrap().uri, file_uri(&video));
    let outside = scratch.path().join("Outside.mkv");
    fs::write(&outside, b"outside").unwrap();
    candidate.file_uri = file_uri(&outside);
    assert_eq!(store.import(&[candidate]), Err(ErrorCode::InvalidArgument));
    assert_eq!(store.launch(&first[0]).unwrap().uri, file_uri(&video));
}

#[test]
fn imports_with_the_same_output_id_from_other_jobs_stay_distinct() {
    // Transmission output ids are "{index}-{path hash}", so two torrents
    // with the same relative path share one; the ledger keys on the
    // provider and job as well (#599, ADR-0067).
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    for name in ["First Show", "Second Show", "Third Show"] {
        fs::create_dir_all(root.join(name).join("Season 1")).unwrap();
        fs::write(root.join(name).join("Season 1/Episode 01.mkv"), name).unwrap();
    }
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let candidate = |provider: &str, job: &str, show: &str| ImportCandidate {
        source: EntityRef {
            provider_id: provider.into(),
            capability: "download".into(),
            local_id: job.into(),
        },
        file_uri: file_uri(&root.join(show).join("Season 1/Episode 01.mkv")),
        completion_id: "0-5f2b9c1d7e3a4b6c".into(),
    };
    let first = store
        .import(&[candidate("downloads", "job-a", "First Show")])
        .unwrap();
    let second = store
        .import(&[candidate("downloads", "job-b", "Second Show")])
        .unwrap();
    let third = store
        .import(&[candidate("other-downloads", "job-a", "Third Show")])
        .unwrap();
    assert_eq!(first.len(), 1);
    assert_ne!(first, second);
    assert_ne!(first, third);
    assert_ne!(second, third);
    // A repeated completion of the same job still returns its item.
    assert_eq!(
        store
            .import(&[candidate("downloads", "job-b", "Second Show")])
            .unwrap(),
        second
    );
}

#[test]
fn a_ledger_keyed_on_the_output_id_alone_is_migrated() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let video = root.join("Migrated (2015).mkv");
    fs::write(&video, b"migrated").unwrap();
    let candidate = ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-new".into(),
        },
        file_uri: file_uri(&video),
        completion_id: "0-5f2b9c1d7e3a4b6c".into(),
    };
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    let mut first = open(&scratch);
    first.scan(&configured).unwrap();
    let imported = first.import(std::slice::from_ref(&candidate)).unwrap();
    drop(first);
    {
        // The pre-#599 ledger, holding the same output id for another job's
        // item.
        let conn = rusqlite::Connection::open(scratch.path().join("library.sqlite3")).unwrap();
        conn.execute_batch(
            "DROP TABLE import_ledger;
             CREATE TABLE imports (completion_id TEXT PRIMARY KEY, item_id TEXT NOT NULL);
             INSERT INTO imports VALUES ('0-5f2b9c1d7e3a4b6c', '00000000-0000-4000-8000-000000000000');",
        )
        .unwrap();
    }
    let mut store = open(&scratch);
    store.scan(&configured).unwrap();
    assert_eq!(
        store.import(std::slice::from_ref(&candidate)).unwrap(),
        imported
    );
    let conn = rusqlite::Connection::open(scratch.path().join("library.sqlite3")).unwrap();
    let legacy: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'imports'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(legacy, 0);
}

#[test]
fn missing_sidecars_do_not_cancel_a_video_or_mask_a_missing_video() {
    for reverse in [false, true] {
        let scratch = Scratch::new();
        let root = scratch.path().join("root");
        fs::create_dir(&root).unwrap();
        let mut store = open(&scratch);
        store
            .scan(&settings(&root, false, PathBuf::from("ffprobe")))
            .unwrap();
        let video = root.join("Video.mkv");
        fs::write(&video, b"content").unwrap();
        let candidate = |path: &Path, key: &str| ImportCandidate {
            source: EntityRef {
                provider_id: "downloads".into(),
                capability: "download".into(),
                local_id: "job".into(),
            },
            file_uri: file_uri(path),
            completion_id: key.into(),
        };
        let extras = candidate(&root.join("Video.srt"), "subtitle");
        let mut batch = [candidate(&video, "video"), extras.clone()];
        if reverse {
            batch.reverse();
        }
        let ids = store.import(&batch).unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(store.launch(&ids[0]).unwrap().uri, file_uri(&video));
        assert_eq!(store.import(&batch).unwrap(), ids);
        assert!(store.import(&[extras]).unwrap().is_empty());
        assert!(
            store
                .import(&[candidate(&root.join("subs/missing.srt"), "subs")])
                .unwrap()
                .is_empty()
        );
        assert_eq!(store.snapshot().unwrap().1.len(), 1);
        let outside = scratch.path().join("outside.srt");
        assert_eq!(
            store.import(&[candidate(&outside, "outside")]),
            Err(ErrorCode::InvalidArgument)
        );
        std::os::unix::fs::symlink(scratch.path(), root.join("escape")).unwrap();
        assert_eq!(
            store.import(&[candidate(&root.join("escape/missing.srt"), "escape")]),
            Err(ErrorCode::InvalidArgument)
        );
        fs::remove_file(video).unwrap();
        assert_eq!(store.import(&batch), Err(ErrorCode::Unavailable));
    }
}

#[test]
fn import_skips_non_media_outputs_of_a_completed_download() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let pack = root.join("Show");
    fs::create_dir(&pack).unwrap();
    let video = pack.join("Show S01E01.mkv");
    let subtitles = pack.join("Show S01E01.srt");
    let info = pack.join("tvshow.nfo");
    fs::write(&video, b"episode").unwrap();
    fs::write(&subtitles, b"1\n00:00:01,000 --> 00:00:02,000\nHi\n").unwrap();
    fs::write(&info, b"<tvshow><title>Show</title></tvshow>").unwrap();
    let candidate = |path: &Path, completion_id: &str| ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-pack".into(),
        },
        file_uri: file_uri(path),
        completion_id: completion_id.into(),
    };
    let batch = [
        candidate(&subtitles, "out-srt"),
        candidate(&video, "out-mkv"),
        candidate(&info, "out-nfo"),
    ];
    let ids = store.import(&batch).unwrap();
    assert_eq!(ids.len(), 1);
    let episodes: Vec<_> = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .filter(|item| item.kind == "episode")
        .collect();
    assert_eq!(episodes.len(), 1);
    assert_eq!(episodes[0].id, ids[0]);
    assert_eq!(store.import(&batch).unwrap(), ids);
    let only_extras = [
        candidate(&subtitles, "out-srt"),
        candidate(&info, "out-nfo"),
    ];
    assert_eq!(store.import(&only_extras).unwrap(), Vec::<String>::new());
}

#[test]
fn import_rejects_a_root_removed_from_settings() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let video = root.join("Kept (2011).mkv");
    fs::write(&video, b"film").unwrap();
    let mut store = open(&scratch);
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    store.scan(&configured).unwrap();
    let mut cleared = configured;
    cleared.roots.clear();
    store.scan(&cleared).unwrap();
    let candidate = ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-removed".into(),
        },
        file_uri: file_uri(&video),
        completion_id: "done-removed".into(),
    };
    assert_eq!(
        store.import(std::slice::from_ref(&candidate)),
        Err(ErrorCode::InvalidArgument)
    );
}

#[test]
fn ffprobe_supplies_duration_and_languages() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Timed (2018).mkv"), b"film").unwrap();
    let probe = scratch.path().join("ffprobe");
    fs::write(
        &probe,
        "#!/bin/sh\nprintf '%s\\n' '{\"format\":{\"duration\":\"12.5\"},\"streams\":[{\"codec_type\":\"audio\",\"tags\":{\"language\":\"en\"}},{\"codec_type\":\"subtitle\",\"tags\":{\"language\":\"de\"}}]}'\n",
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    let mut store = open(&scratch);
    store.scan(&settings(&root, true, probe)).unwrap();
    let film = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.kind == "film")
        .unwrap();
    assert_eq!(film.duration_us, 12_500_000);
    let source = store.launch(&film.id).unwrap();
    assert_eq!(source.audio_language, "en");
    assert_eq!(source.subtitle_language, "de");
    assert_eq!(source.start_position_us, 0);
}

#[test]
fn ffprobe_output_larger_than_the_pipe_buffer_is_read() {
    // A release with dozens of font attachments prints far more JSON than
    // the 64 KiB pipe buffer; ffprobe must not block on a full pipe (#600).
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Attached (2019).mkv"), b"film").unwrap();
    let attachments: Vec<String> = (0..4000)
        .map(|index| {
            format!(
                r#"{{"codec_type":"attachment","tags":{{"filename":"font-{index:04}.ttf","mimetype":"font/ttf"}}}}"#
            )
        })
        .collect();
    let json = format!(
        r#"{{"format":{{"duration":"7"}},"streams":[{{"codec_type":"audio","tags":{{"language":"ja"}}}},{}]}}"#,
        attachments.join(",")
    );
    assert!(json.len() > 4 * 65_536, "{}", json.len());
    let output = scratch.path().join("probe.json");
    fs::write(&output, json).unwrap();
    let probe = scratch.path().join("ffprobe");
    // dd writes through write(2); cat may splice page-cache folios into the
    // pipe and never fill it.
    fs::write(
        &probe,
        format!(
            "#!/bin/sh\ndd if='{}' bs=4096 status=none\n",
            output.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    let mut store = open(&scratch);
    let started = Instant::now();
    store.scan(&settings(&root, true, probe)).unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "the scan waited for the probe timeout"
    );
    let film = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.kind == "film")
        .unwrap();
    assert_eq!(film.duration_us, 7_000_000);
    assert_eq!(store.launch(&film.id).unwrap().audio_language, "ja");
}

#[test]
fn missing_ffprobe_keeps_the_catalogue_and_unknown_duration() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Feature (2016).mkv"), b"film").unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(
            &root,
            true,
            scratch.path().join("no-such-ffprobe"),
        ))
        .unwrap();
    let film = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.kind == "film")
        .unwrap();
    assert!(film.available);
    assert_eq!(film.title, "Feature");
    assert_eq!(film.duration_us, -1);
    let source = store.launch(&film.id).unwrap();
    assert_eq!(source.audio_language, "");
    assert_eq!(source.subtitle_language, "");
    assert_eq!(source.start_position_us, 0);
}

#[test]
fn an_unreadable_subdirectory_does_not_fail_the_scan() {
    if !run_without_root("an_unreadable_subdirectory_does_not_fail_the_scan") {
        return;
    }
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    let locked = root.join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(root.join("Visible (2001).mkv"), b"visible").unwrap();
    fs::write(locked.join("Hidden (2002).mkv"), b"hidden").unwrap();
    let mut store = open(&scratch);
    let configured = settings(&root, false, PathBuf::from("ffprobe"));
    store.scan(&configured).unwrap();
    let hidden_id = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.title == "Hidden")
        .unwrap()
        .id;
    let _restore = ModeGuard(locked.clone());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    store.scan(&configured).unwrap();
    let items = store.snapshot().unwrap().1;
    let visible = items.iter().find(|item| item.title == "Visible").unwrap();
    assert!(visible.available);
    let hidden = items.iter().find(|item| item.id == hidden_id).unwrap();
    assert!(!hidden.available);
}

#[test]
fn a_fifo_reached_through_a_symlink_is_not_catalogued() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let fifo = root.join("payload");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    std::os::unix::fs::symlink(&fifo, root.join("Clip (1998).mkv")).unwrap();
    fs::write(root.join("Real (1999).mkv"), b"film").unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let items = store.snapshot().unwrap().1;
    assert!(items.iter().all(|item| item.title != "Clip"));
    assert!(
        items
            .iter()
            .any(|item| item.title == "Real" && item.available)
    );
}

#[test]
fn sidecar_symlinks_outside_the_root_are_ignored() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Feature (2004).mkv"), b"film").unwrap();
    let outside = scratch.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(
        outside.join("leak.nfo"),
        b"<movie><title>LEAKED TITLE</title><year>1991</year></movie>",
    )
    .unwrap();
    fs::write(outside.join("poster.jpg"), b"jpg").unwrap();
    std::os::unix::fs::symlink(outside.join("leak.nfo"), root.join("Feature (2004).nfo")).unwrap();
    std::os::unix::fs::symlink(outside.join("poster.jpg"), root.join("poster.jpg")).unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let film = store
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.kind == "film")
        .unwrap();
    assert_eq!(film.title, "Feature");
    assert_eq!(film.year, 2004);
    assert!(film.poster.is_empty());
    assert!(film.fanart.is_empty());
}

#[test]
fn a_duplicate_import_batch_writes_nothing() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    let video = root.join("Batch (2014).mkv");
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    fs::write(&video, b"film").unwrap();
    let candidate = |completion_id: &str| ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-batch".into(),
        },
        file_uri: file_uri(&video),
        completion_id: completion_id.into(),
    };
    let first = candidate("done-a");
    let second = candidate("done-b");
    assert_eq!(
        store.import(&[first.clone(), second.clone()]),
        Err(ErrorCode::InvalidArgument)
    );
    assert_eq!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .filter(|item| item.kind == "film")
            .count(),
        0
    );
    let once = store.import(std::slice::from_ref(&first)).unwrap();
    assert_eq!(once.len(), 1);
    assert_eq!(
        store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .filter(|item| item.kind == "film")
            .count(),
        1
    );
    assert_eq!(store.import(std::slice::from_ref(&second)).unwrap(), once);
}

#[test]
fn scan_does_not_hold_the_catalogue_during_ffprobe() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Slow (2003).mkv"), b"film").unwrap();
    let marker = scratch.path().join("probe-started");
    let probe = scratch.path().join("ffprobe");
    fs::write(
        &probe,
        format!(
            "#!/bin/sh\ntouch '{}'\nsleep 2\nprintf '%s\\n' '{{\"format\":{{\"duration\":\"1\"}}}}'\n",
            marker.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    let store = Arc::new(Mutex::new(open(&scratch)));
    let worker = {
        let store = Arc::clone(&store);
        let configured = settings(&root, true, probe);
        std::thread::spawn(move || scan_shared(&store, &configured).unwrap())
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    while !marker.exists() {
        if Instant::now() > deadline {
            panic!("ffprobe did not start");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let guard = store
        .try_lock()
        .expect("scan held the catalogue lock during ffprobe");
    assert!(guard.snapshot().is_ok());
    drop(guard);
    worker.join().unwrap();
}

#[test]
fn import_during_ffprobe_stays_available() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Slow (2003).mkv"), b"film").unwrap();
    let mut store = open(&scratch);
    store
        .scan(&settings(&root, false, PathBuf::from("ffprobe")))
        .unwrap();
    let marker = scratch.path().join("probe-started");
    let probe = scratch.path().join("ffprobe");
    fs::write(
        &probe,
        format!(
            "#!/bin/sh\ntouch '{}'\nsleep 2\nprintf '%s\\n' '{{\"format\":{{\"duration\":\"1\"}}}}'\n",
            marker.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    let store = Arc::new(Mutex::new(store));
    let worker = {
        let store = Arc::clone(&store);
        let configured = settings(&root, true, probe);
        std::thread::spawn(move || scan_shared(&store, &configured).unwrap())
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    while !marker.exists() {
        if Instant::now() > deadline {
            panic!("ffprobe did not start");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let imported = root.join("Imported (2011).mkv");
    fs::write(&imported, b"imported").unwrap();
    let candidate = ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job-during-probe".into(),
        },
        file_uri: file_uri(&imported),
        completion_id: "done-during-probe".into(),
    };
    let imported_id = {
        let mut guard = store
            .lock()
            .expect("catalogue stayed locked during ffprobe");
        guard.import(std::slice::from_ref(&candidate)).unwrap()
    };
    worker.join().unwrap();
    let guard = store.lock().unwrap();
    let item = guard
        .snapshot()
        .unwrap()
        .1
        .into_iter()
        .find(|item| item.id == imported_id[0])
        .expect("imported item missing after the scan");
    assert!(item.available);
    assert_eq!(item.title, "Imported");
}

struct ModeGuard(PathBuf);
impl Drop for ModeGuard {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

fn run_without_root(test: &str) -> bool {
    let uid = std::process::Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .unwrap_or_default();
    if uid.trim() != "0" {
        return true;
    }
    if std::env::var_os("ARINN_LIBRARY_UNPRIVILEGED").is_some() {
        unsafe {
            assert_eq!(libc_setuid(), 0);
        }
        return true;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env("ARINN_LIBRARY_UNPRIVILEGED", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

unsafe fn libc_setuid() -> i32 {
    unsafe extern "C" {
        fn setgid(gid: u32) -> i32;
        fn setuid(uid: u32) -> i32;
    }
    unsafe {
        if setgid(65534) != 0 {
            return -1;
        }
        setuid(65534)
    }
}

#[test]
fn collections_exist_before_a_scan() {
    let scratch = Scratch::new();
    let store = open(&scratch);
    assert_eq!(
        kinds(&store),
        vec!["film".to_string(), "series".into(), "other".into()]
    );
    assert!(store.snapshot().unwrap().1.is_empty());
}

#[test]
fn discovery_dates_survive_rescans_rename_progress_restart_and_import_retry() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir_all(&root).unwrap();
    let original = root.join("First (2001).mkv");
    fs::write(&original, b"film").unwrap();
    let settings = settings(&root, false, PathBuf::from("ffprobe"));
    let mut store = open(&scratch);
    store.scan(&settings).unwrap();
    let first = store.additions().unwrap();
    assert_eq!(first.len(), 1);
    assert!(first[0].added_at_us > 0);
    fs::rename(&original, root.join("Renamed (2001).mkv")).unwrap();
    fs::write(
        root.join("Renamed (2001).nfo"),
        b"<movie><title>Edited</title></movie>",
    )
    .unwrap();
    store.scan(&settings).unwrap();
    store.set_progress(&first[0].id, 1000, -1, false).unwrap();
    assert_eq!(store.additions().unwrap(), first);
    drop(store);
    let mut store = open(&scratch);
    store.scan(&settings).unwrap();
    assert_eq!(store.additions().unwrap(), first);
    fs::write(root.join("Second (2002).mkv"), b"second").unwrap();
    store.scan(&settings).unwrap();
    let recent = store.additions().unwrap();
    assert_eq!(recent.len(), 2);
    assert_ne!(recent[0].id, first[0].id);
    assert!(recent[0].added_at_us > first[0].added_at_us);
    // A missing root hides dates without erasing them.
    fs::rename(&root, scratch.path().join("offline")).unwrap();
    store.scan(&settings).unwrap();
    assert!(store.additions().unwrap().is_empty());
    fs::rename(scratch.path().join("offline"), &root).unwrap();
    store.scan(&settings).unwrap();
    assert_eq!(store.additions().unwrap(), recent);
}

#[test]
fn a_new_episode_promotes_one_series_and_imports_keep_their_first_date() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Show - S01E01.mkv"), b"one").unwrap();
    let settings = settings(&root, false, PathBuf::from("ffprobe"));
    let mut store = open(&scratch);
    store.scan(&settings).unwrap();
    let first = store.additions().unwrap();
    assert_eq!(first.len(), 1);
    let imported = root.join("Show - S01E02.mkv");
    fs::write(&imported, b"two").unwrap();
    let candidate = ImportCandidate {
        source: EntityRef {
            provider_id: "downloads".into(),
            capability: "download".into(),
            local_id: "job".into(),
        },
        file_uri: to_file_uri(&imported).unwrap(),
        completion_id: "done-new".into(),
    };
    let ids = store.import(std::slice::from_ref(&candidate)).unwrap();
    let recent = store.additions().unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].id, first[0].id);
    assert!(recent[0].added_at_us > first[0].added_at_us);
    assert_eq!(store.import(&[candidate]).unwrap(), ids);
    store.scan(&settings).unwrap();
    assert_eq!(store.additions().unwrap(), recent);
}

#[test]
fn folder_hierarchy_preserves_identity_progress_and_unavailable_roots() {
    let scratch = Scratch::new();
    let a = scratch.path().join("a/Media");
    let b = scratch.path().join("b/Media");
    fs::create_dir_all(a.join("Nested/Empty")).unwrap();
    fs::create_dir_all(b.join("Nested")).unwrap();
    fs::write(a.join("Nested/Film.mkv"), b"video-a").unwrap();
    fs::write(b.join("Nested/Film.mkv"), b"video-b").unwrap();
    let mut config = settings(&a, false, PathBuf::from("ffprobe"));
    config.roots.push(b.clone());
    let database = scratch.path().join("library.sqlite3");
    let mut store = open(&scratch);
    store.scan(&config).unwrap();
    let (_, items) = store.snapshot().unwrap();
    let (folders, members) = store.hierarchy().unwrap();
    arinn_protocol::library::validate_hierarchy_items(&folders, &members, &items).unwrap();
    let roots: Vec<_> = folders.iter().filter(|f| f.parent_id.is_empty()).collect();
    assert_eq!(roots.len(), 2);
    assert!(roots.iter().all(|f| f.title == "Media"));
    assert_ne!(roots[0].id, roots[1].id);
    assert_eq!(folders.iter().filter(|f| f.title == "Nested").count(), 2);
    assert!(folders.iter().any(|f| f.title == "Empty" && f.available));
    assert_eq!(members.len(), 2);
    assert_ne!(members[0].folder_id, members[1].folder_id);
    let item = items.iter().find(|i| i.available).unwrap();
    store
        .set_progress(&item.id, 15_000_000, 120_000_000, false)
        .unwrap();
    let before = store.resumes().unwrap();
    store.scan(&config).unwrap();
    assert_eq!(
        store.hierarchy().unwrap(),
        (folders.clone(), members.clone())
    );
    drop(store);
    let mut store = Store::open(&database).unwrap();
    store.use_mount_tables(MountTables::default());
    assert_eq!(
        store.hierarchy().unwrap(),
        (folders.clone(), members.clone())
    );
    assert_eq!(store.resumes().unwrap(), before);
    fs::rename(&a, scratch.path().join("offline-a")).unwrap();
    store.scan(&config).unwrap();
    let (offline, links) = store.hierarchy().unwrap();
    assert_eq!(links, members);
    assert_eq!(
        offline.iter().map(|f| &f.id).collect::<Vec<_>>(),
        folders.iter().map(|f| &f.id).collect::<Vec<_>>()
    );
    assert!(offline.iter().any(|f| !f.available));
    assert_eq!(store.resumes().unwrap(), before);
    fs::rename(scratch.path().join("offline-a"), &a).unwrap();
    store.scan(&config).unwrap();
    assert_eq!(store.hierarchy().unwrap(), (folders, members));
}

#[test]
fn legacy_catalogue_keeps_nested_folder_membership_when_first_reopened_offline() {
    let scratch = Scratch::new();
    let root = scratch.path().join("media");
    fs::create_dir_all(root.join("Nested/Deep")).unwrap();
    fs::write(root.join("Nested/Deep/Film.mkv"), b"film").unwrap();
    let config = settings(&root, false, PathBuf::from("ffprobe"));
    let mut store = open(&scratch);
    store.scan(&config).unwrap();
    let (_, items) = store.snapshot().unwrap();
    let id = items[0].id.clone();
    store
        .set_progress(&id, 10_000_000, 120_000_000, false)
        .unwrap();
    let resumes = store.resumes().unwrap();
    drop(store);
    let conn = rusqlite::Connection::open(scratch.path().join("library.sqlite3")).unwrap();
    conn.execute_batch("DROP TABLE library_folders").unwrap();
    drop(conn);
    fs::rename(&root, scratch.path().join("offline")).unwrap();
    let mut store = open(&scratch);
    store.scan(&config).unwrap();
    let (folders, members) = store.hierarchy().unwrap();
    assert_eq!(folders.len(), 3);
    assert!(folders.iter().all(|f| !f.available));
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].item_id, id);
    assert_eq!(store.resumes().unwrap(), resumes);
}

#[test]
fn local_descriptions_refresh_without_changing_identity_or_resume() {
    let scratch = Scratch::new();
    let root = scratch.path().join("root");
    fs::create_dir_all(root.join("Show/Season 1")).unwrap();
    fs::write(root.join("Film.mkv"), b"fixture").unwrap();
    fs::write(
        root.join("Film.nfo"),
        "<movie><plot>Русское описание &#38; текст.</plot></movie>",
    )
    .unwrap();
    fs::write(root.join("Show/Season 1/Show S01E01.mkv"), b"fixture").unwrap();
    fs::write(
        root.join("Show/Season 1/Show S01E01.nfo"),
        "<episodedetails><plot>Episode plot</plot></episodedetails>",
    )
    .unwrap();
    fs::write(
        root.join("Show/tvshow.nfo"),
        "<tvshow><plot>Series plot</plot></tvshow>",
    )
    .unwrap();
    let cfg = settings(&root, false, PathBuf::new());
    let mut store = open(&scratch);
    store.scan(&cfg).unwrap();
    let (_, before) = store.snapshot().unwrap();
    let film = before.iter().find(|i| i.kind == "film").unwrap();
    let series = before.iter().find(|i| i.kind == "series").unwrap();
    let episode = before.iter().find(|i| i.kind == "episode").unwrap();
    store
        .set_progress(&film.id, 5_000_000, 600_000_000, false)
        .unwrap();
    let resumes = store.resumes().unwrap();
    let descriptions = store.descriptions().unwrap();
    assert_eq!(descriptions[&film.id], "Русское описание & текст.");
    assert_eq!(descriptions[&series.id], "Series plot");
    assert_eq!(descriptions[&episode.id], "Episode plot");
    fs::write(
        root.join("Film.nfo"),
        "<movie><plot>Changed plot</plot></movie>",
    )
    .unwrap();
    store.scan(&cfg).unwrap();
    assert_eq!(store.descriptions().unwrap()[&film.id], "Changed plot");
    assert_eq!(store.snapshot().unwrap().1, before);
    assert_eq!(store.resumes().unwrap(), resumes);
    fs::remove_file(root.join("Film.nfo")).unwrap();
    store.scan(&cfg).unwrap();
    assert!(!store.descriptions().unwrap().contains_key(&film.id));
    assert_eq!(store.resumes().unwrap(), resumes);
    // A missing series folder also keeps text while the rest of the root
    // remains readable, consistently with unavailable films and episodes.
    fs::rename(root.join("Show"), scratch.path().join("series-away")).unwrap();
    store.scan(&cfg).unwrap();
    assert!(
        !store
            .snapshot()
            .unwrap()
            .1
            .iter()
            .find(|i| i.id == series.id)
            .unwrap()
            .available
    );
    assert_eq!(store.descriptions().unwrap()[&series.id], "Series plot");
    // An unavailable root keeps previously known local descriptive metadata.
    fs::rename(&root, scratch.path().join("away")).unwrap();
    store.scan(&cfg).unwrap();
    assert_eq!(store.descriptions().unwrap()[&series.id], "Series plot");
    drop(store);
    let reopened = open(&scratch);
    assert_eq!(
        reopened.descriptions().unwrap()[&episode.id],
        "Episode plot"
    );
    assert_eq!(reopened.resumes().unwrap(), resumes);
}
