//! Fast, same-filesystem largest-file scanner for a chosen mountpoint/directory.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use tr_core::LargestFileEntry;

const SKIP_PREFIXES: &[&str] = &[
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/tmp",
    "/var/lib/docker/overlay2",
];

#[derive(Eq, PartialEq)]
struct HeapItem {
    size: u64,
    path: PathBuf,
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.size
            .cmp(&other.size)
            .then_with(|| self.path.cmp(&other.path))
    }
}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Scans `root` staying strictly on the same filesystem (`st_dev`), returning the top `limit` largest files.
pub fn scan_largest_files(root: &Path, limit: usize) -> Vec<LargestFileEntry> {
    let limit = limit.clamp(1, 200);
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return Vec::new();
    };
    let root_dev = root_meta.dev();

    let mut heap: BinaryHeap<Reverse<HeapItem>> = BinaryHeap::with_capacity(limit + 1);
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let mut visited_entries: usize = 0;
    const MAX_ENTRIES: usize = 180_000;
    const MAX_DEPTH: usize = 10;

    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_DEPTH || visited_entries >= MAX_ENTRIES {
            continue;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };

        for entry in rd.flatten() {
            visited_entries += 1;
            if visited_entries >= MAX_ENTRIES {
                break;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let ft = meta.file_type();
            if ft.is_symlink() {
                continue;
            }
            if meta.dev() != root_dev {
                continue;
            }

            if ft.is_dir() {
                if let Some(s) = path.to_str() {
                    if SKIP_PREFIXES.iter().any(|p| s == *p || s.starts_with(&format!("{p}/"))) {
                        continue;
                    }
                }
                stack.push((path, depth + 1));
            } else if ft.is_file() {
                let sz = meta.len();
                if sz < 1024 * 1024 {
                    // Ignore files smaller than 1 MiB to keep heap churn tiny
                    continue;
                }
                if heap.len() < limit {
                    heap.push(Reverse(HeapItem { size: sz, path }));
                } else if let Some(Reverse(smallest)) = heap.peek() {
                    if sz > smallest.size {
                        heap.pop();
                        heap.push(Reverse(HeapItem { size: sz, path }));
                    }
                }
            }
        }
    }

    let mut items: Vec<HeapItem> = heap.into_iter().map(|Reverse(x)| x).collect();
    items.sort_by(|a, b| b.size.cmp(&a.size));

    items
        .into_iter()
        .map(|it| {
            let name = it
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| it.path.display().to_string());
            let parent = it
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "/".to_string());
            LargestFileEntry {
                path: it.path.display().to_string(),
                name,
                parent,
                size_bytes: it.size,
            }
        })
        .collect()
}
