//! Process filtering, multi-column sorting, and parent-child Tree View builder.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::model::ProcessInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Cpu,
    Mem,
    Pid,
    Name,
    DiskIo,
    User,
}

impl SortColumn {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU%",
            Self::Mem => "MEM",
            Self::Pid => "PID",
            Self::Name => "NAME",
            Self::DiskIo => "I/O",
            Self::User => "USER",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessRow {
    pub info: ProcessInfo,
    pub depth: usize,
    pub has_children: bool,
    pub is_collapsed: bool,
}

fn cmp_proc(a: &ProcessInfo, b: &ProcessInfo, col: SortColumn, desc: bool) -> Ordering {
    let ord = match col {
        SortColumn::Cpu => a
            .cpu_pct
            .partial_cmp(&b.cpu_pct)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.pid.cmp(&b.pid)),
        SortColumn::Mem => a
            .mem_rss_bytes
            .cmp(&b.mem_rss_bytes)
            .then_with(|| a.pid.cmp(&b.pid)),
        SortColumn::Pid => a.pid.cmp(&b.pid),
        SortColumn::Name => a
            .name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.pid.cmp(&b.pid)),
        SortColumn::DiskIo => (a.disk_read_bps + a.disk_write_bps)
            .partial_cmp(&(b.disk_read_bps + b.disk_write_bps))
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.pid.cmp(&b.pid)),
        SortColumn::User => a
            .user
            .to_ascii_lowercase()
            .cmp(&b.user.to_ascii_lowercase())
            .then_with(|| a.pid.cmp(&b.pid)),
    };
    if desc { ord.reverse() } else { ord }
}

fn matches_filter(p: &ProcessInfo, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    if p.pid.to_string().contains(query_lower) {
        return true;
    }
    if p.name.to_ascii_lowercase().contains(query_lower) {
        return true;
    }
    if p.user.to_ascii_lowercase().contains(query_lower) {
        return true;
    }
    if p.cmdline.to_ascii_lowercase().contains(query_lower) {
        return true;
    }
    false
}

/// Builds either a flat sorted list or an indented parent-child process tree.
pub fn build_process_rows(
    processes: &[ProcessInfo],
    filter: &str,
    sort_col: SortColumn,
    sort_desc: bool,
    tree_mode: bool,
    collapsed: &HashSet<i32>,
) -> Vec<ProcessRow> {
    let q = filter.trim().to_ascii_lowercase();

    if !tree_mode {
        let mut filtered: Vec<&ProcessInfo> = processes
            .iter()
            .filter(|p| matches_filter(p, &q))
            .collect();
        filtered.sort_by(|a, b| cmp_proc(a, b, sort_col, sort_desc));
        return filtered
            .into_iter()
            .map(|p| ProcessRow {
                info: p.clone(),
                depth: 0,
                has_children: false,
                is_collapsed: false,
            })
            .collect();
    }

    let by_pid: HashMap<i32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut children_map: HashMap<i32, Vec<i32>> = HashMap::new();
    let mut roots: Vec<i32> = Vec::new();

    for p in processes {
        if p.ppid != p.pid && by_pid.contains_key(&p.ppid) {
            children_map.entry(p.ppid).or_default().push(p.pid);
        } else {
            roots.push(p.pid);
        }
    }

    for list in children_map.values_mut() {
        list.sort_by(|a, b| cmp_proc(by_pid[a], by_pid[b], sort_col, sort_desc));
    }
    roots.sort_by(|a, b| cmp_proc(by_pid[a], by_pid[b], sort_col, sort_desc));

    // When filtering in tree mode, keep matching nodes and all their ancestors so hierarchy stays intact.
    let visible: Option<HashSet<i32>> = if q.is_empty() {
        None
    } else {
        let mut keep = HashSet::new();
        for p in processes {
            if matches_filter(p, &q) {
                let mut cur = p.pid;
                let mut guard = 0;
                while guard < 64 && keep.insert(cur) {
                    guard += 1;
                    if let Some(node) = by_pid.get(&cur) {
                        if node.ppid != cur && by_pid.contains_key(&node.ppid) {
                            cur = node.ppid;
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
        }
        Some(keep)
    };

    let mut out = Vec::with_capacity(processes.len());
    let mut visited = HashSet::new();

    #[allow(clippy::too_many_arguments)]
    fn dfs(
        pid: i32,
        depth: usize,
        by_pid: &HashMap<i32, &ProcessInfo>,
        children_map: &HashMap<i32, Vec<i32>>,
        visible: &Option<HashSet<i32>>,
        collapsed: &HashSet<i32>,
        visited: &mut HashSet<i32>,
        out: &mut Vec<ProcessRow>,
    ) {
        if !visited.insert(pid) {
            return;
        }
        if let Some(v) = visible && !v.contains(&pid) {
            return;
        }
        let Some(&info) = by_pid.get(&pid) else {
            return;
        };
        let kids = children_map.get(&pid);
        let has_children = kids.is_some_and(|k| {
            k.iter()
                .any(|c| visible.as_ref().is_none_or(|v| v.contains(c)))
        });
        let is_collapsed = collapsed.contains(&pid) && visible.is_none();

        out.push(ProcessRow {
            info: info.clone(),
            depth: depth.min(12),
            has_children,
            is_collapsed,
        });

        if !is_collapsed && let Some(kids) = kids {
            for &kid in kids {
                dfs(
                    kid,
                    depth + 1,
                    by_pid,
                    children_map,
                    visible,
                    collapsed,
                    visited,
                    out,
                );
            }
        }
    }

    for r in roots {
        dfs(
            r,
            0,
            &by_pid,
            &children_map,
            &visible,
            collapsed,
            &mut visited,
            &mut out,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ProcessState;

    fn mock_proc(pid: i32, ppid: i32, name: &str, cpu: f32) -> ProcessInfo {
        ProcessInfo {
            pid,
            ppid,
            name: name.to_string(),
            cmdline: format!("/usr/bin/{name}"),
            user: "avrlln".to_string(),
            uid: 1000,
            state: ProcessState::Running,
            cpu_pct: cpu,
            mem_rss_bytes: 1024 * 1024,
            mem_pct: 1.0,
            disk_read_bps: 0.0,
            disk_write_bps: 0.0,
            threads: 1,
            nice: 0,
            cpu_time_secs: 1.0,
        }
    }

    #[test]
    fn tree_view_preserves_parent_child_depth() {
        let procs = vec![
            mock_proc(1, 0, "systemd", 0.5),
            mock_proc(100, 1, "hyprland", 5.0),
            mock_proc(101, 100, "kitty", 2.0),
            mock_proc(102, 101, "fish", 0.2),
        ];
        let rows = build_process_rows(&procs, "", SortColumn::Cpu, true, true, &HashSet::new());
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].info.pid, 1);
        assert_eq!(rows[0].depth, 0);
        assert_eq!(rows[1].info.pid, 100);
        assert_eq!(rows[1].depth, 1);
        assert_eq!(rows[2].info.pid, 101);
        assert_eq!(rows[2].depth, 2);
        assert_eq!(rows[3].info.pid, 102);
        assert_eq!(rows[3].depth, 3);
    }

    #[test]
    fn tree_filter_keeps_ancestors() {
        let procs = vec![
            mock_proc(1, 0, "systemd", 0.5),
            mock_proc(100, 1, "hyprland", 5.0),
            mock_proc(101, 100, "firefox", 12.0),
            mock_proc(200, 1, "dbus", 0.1),
        ];
        let rows = build_process_rows(
            &procs,
            "firefox",
            SortColumn::Cpu,
            true,
            true,
            &HashSet::new(),
        );
        let pids: Vec<i32> = rows.iter().map(|r| r.info.pid).collect();
        assert_eq!(pids, vec![1, 100, 101]);
    }
}
