//! Cancellable discovery of drawing files within the current project roots.
use crate::drawings::{checked_drawing, is_drawing};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

const MAX_ENTRIES: usize = 100_000;
const MAX_DRAWINGS: usize = 2_048;
const MAX_DEPTH: usize = 64;

#[derive(Default)]
pub(super) struct KnownDrawings {
    pub revision: u64,
    pub paths: Vec<PathBuf>,
}

#[derive(Default)]
pub(super) struct DrawingInventory {
    pub paths: Vec<PathBuf>,
    pub incomplete: bool,
    pub confirmed_links: Option<KnownDrawings>,
    running: Option<Scan>,
    pending: Option<(Vec<PathBuf>, KnownDrawings)>,
}

struct Scan {
    canceled: Arc<AtomicBool>,
    result: Receiver<Discovery>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Relaxed);
    }
}

impl DrawingInventory {
    pub fn is_scanning(&self) -> bool {
        self.pending.is_some()
            || self
                .running
                .as_ref()
                .is_some_and(|scan| !scan.canceled.load(Ordering::Relaxed))
    }

    pub fn clear(&mut self) {
        self.request(Vec::new(), KnownDrawings::default());
        self.paths.clear();
        self.incomplete = false;
        self.confirmed_links = None;
    }

    pub fn request(&mut self, roots: Vec<PathBuf>, links: KnownDrawings) {
        if let Some(scan) = &self.running {
            scan.canceled.store(true, Ordering::Relaxed);
        }
        self.pending = (!roots.is_empty()).then_some((roots, links));
        self.start_pending();
    }

    pub fn poll(&mut self) -> bool {
        let Some(scan) = &self.running else {
            return false;
        };
        let result = match scan.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Discovery {
                incomplete: true,
                ..Discovery::default()
            },
        };
        let changed = !scan.canceled.load(Ordering::Relaxed);
        if changed {
            self.paths = result.paths;
            self.incomplete = result.incomplete;
            self.confirmed_links = result.confirmed_links;
        }
        self.running = None;
        self.start_pending();
        changed
    }

    fn start_pending(&mut self) {
        if self.running.is_some() {
            return;
        }
        let Some((roots, mut links)) = self.pending.take() else {
            return;
        };
        let (send, result) = mpsc::sync_channel(1);
        let canceled = Arc::new(AtomicBool::new(false));
        let stop = canceled.clone();
        std::thread::spawn(move || {
            let mut found = Discovery::default();
            for root in &roots {
                found.walk(root, 0, &stop);
            }
            links.paths.retain(|path| {
                !stop.load(Ordering::Relaxed)
                    && checked_drawing(path, &roots).is_ok()
                    && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
            });
            found.confirmed_links = Some(links);
            let _ = send.send(found);
        });
        self.running = Some(Scan { canceled, result });
    }
}

#[derive(Default)]
struct Discovery {
    paths: Vec<PathBuf>,
    entries: usize,
    incomplete: bool,
    confirmed_links: Option<KnownDrawings>,
}

impl Discovery {
    fn exhausted(&self, canceled: &AtomicBool) -> bool {
        canceled.load(Ordering::Relaxed)
            || self.entries >= MAX_ENTRIES
            || self.paths.len() >= MAX_DRAWINGS
    }

    fn walk(&mut self, directory: &Path, depth: usize, canceled: &AtomicBool) {
        if self.exhausted(canceled) || depth > MAX_DEPTH {
            self.incomplete = true;
            return;
        }
        let Ok(entries) = fs::read_dir(directory) else {
            self.incomplete = true;
            return;
        };
        for entry in entries {
            if self.exhausted(canceled) {
                self.incomplete = true;
                break;
            }
            self.entries += 1;
            let Ok(entry) = entry else {
                self.incomplete = true;
                continue;
            };
            let Ok(kind) = entry.file_type() else {
                self.incomplete = true;
                continue;
            };
            if kind.is_dir() && !excluded_directory(Path::new(&entry.file_name())) {
                self.walk(&entry.path(), depth + 1, canceled);
            } else if kind.is_file() && is_drawing(Path::new(&entry.file_name())) {
                self.paths.push(entry.path());
            }
        }
    }
}

fn excluded_directory(name: &Path) -> bool {
    matches!(
        name.to_str(),
        Some(
            ".git"
                | ".hg"
                | ".svn"
                | ".codisseu"
                | "node_modules"
                | "vendor"
                | "target"
                | ".venv"
                | "venv"
                | "dist"
                | "build"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn only_the_latest_project_scan_updates_the_inventory() {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("old");
        let new = temp.path().join("new");
        fs::create_dir(&old).unwrap();
        fs::create_dir(&new).unwrap();
        fs::write(old.join("old.excalidraw"), "").unwrap();
        let current = new.join("new.excalidraw");
        fs::write(&current, "").unwrap();

        let mut inventory = DrawingInventory::default();
        inventory.request(vec![old], KnownDrawings::default());
        inventory.clear();
        inventory.request(vec![new], KnownDrawings::default());
        let deadline = Instant::now() + Duration::from_secs(5);
        while inventory.is_scanning() {
            inventory.poll();
            assert!(
                Instant::now() < deadline,
                "drawing inventory scan timed out"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(inventory.paths, [current]);
        assert!(!inventory.incomplete);
    }
}
