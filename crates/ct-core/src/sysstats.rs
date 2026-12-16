use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Serialize;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const DEFAULT_SHELL_NAME: &str = "bash";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SysStatsSnapshot {
    pub shell: String,
    pub cpu_percent: f32,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
}

pub struct SysStatsHandle {
    latest: Arc<RwLock<SysStatsSnapshot>>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Default for SysStatsHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl SysStatsHandle {
    pub fn new() -> Self {
        let shell_name = resolve_shell_name();
        let initial = match create_system() {
            Ok(mut sys) => sample_once(&mut sys, &shell_name),
            Err(err) => {
                tracing::warn!(error = %err, "initial sysinfo creation failed");
                empty_snapshot(&shell_name)
            }
        };
        Self {
            latest: Arc::new(RwLock::new(initial)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }

    pub fn start_poller<F>(&mut self, on_update: F)
    where
        F: Fn(SysStatsSnapshot) + Send + 'static,
    {
        if self.worker.is_some() {
            return;
        }
        let latest = Arc::clone(&self.latest);
        let stop_flag = Arc::clone(&self.stop_flag);
        let shell_name = resolve_shell_name();

        let handle = thread::spawn(move || {
            let mut system = match create_system() {
                Ok(sys) => sys,
                Err(err) => {
                    tracing::error!(error = %err, "sysstats poller failed to initialize sysinfo");
                    return;
                }
            };
            // WHY: first sysinfo CPU refresh establishes baseline before 1s delta reads.
            system.refresh_cpu_usage();
            while !stop_flag.load(Ordering::Acquire) {
                thread::sleep(POLL_INTERVAL);
                if stop_flag.load(Ordering::Acquire) {
                    break;
                }
                let snapshot = sample_once(&mut system, &shell_name);
                if let Ok(mut guard) = latest.write() {
                    *guard = snapshot.clone();
                }
                on_update(snapshot);
            }
        });
        self.worker = Some(handle);
    }

    pub fn snapshot(&self) -> SysStatsSnapshot {
        self.latest
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| empty_snapshot(&resolve_shell_name()))
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take()
            && handle.join().is_err()
        {
            tracing::warn!("sysstats poller thread panicked on shutdown");
        }
    }
}

impl Drop for SysStatsHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
    }
}

fn empty_snapshot(shell_name: &str) -> SysStatsSnapshot {
    SysStatsSnapshot {
        shell: shell_name.to_string(),
        cpu_percent: 0.0,
        ram_used_bytes: 0,
        ram_total_bytes: 0,
    }
}

fn create_system() -> Result<System, sysinfo::Error> {
    let refresh = RefreshKind::nothing()
        .with_cpu(CpuRefreshKind::nothing().with_usage())
        .with_memory(MemoryRefreshKind::nothing().with_ram());
    System::new_with_specifics(refresh)
}

fn sample_once(system: &mut System, shell_name: &str) -> SysStatsSnapshot {
    system.refresh_cpu_usage();
    system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());

    let cpu = system.global_cpu_usage().clamp(0.0, 100.0);
    let ram_total_bytes = system.total_memory();
    let ram_used_bytes = system.used_memory();

    SysStatsSnapshot {
        shell: shell_name.to_string(),
        cpu_percent: (cpu * 10.0).round() / 10.0,
        ram_used_bytes,
        ram_total_bytes,
    }
}

pub fn resolve_shell_name() -> String {
    std::env::var("SHELL")
        .ok()
        .and_then(|raw| {
            Path::new(&raw)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_SHELL_NAME.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysstats_matches_linux_meminfo_within_tolerance() {
        let mut system = create_system().unwrap();
        let snap = sample_once(&mut system, &resolve_shell_name());
        assert!(!snap.shell.is_empty());
        assert!(snap.ram_total_bytes > 0);
        assert!(snap.ram_used_bytes > 0);
        assert!(snap.ram_used_bytes <= snap.ram_total_bytes);
        assert!((0.0..=100.0).contains(&snap.cpu_percent));

        if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
            let mut total_kb = 0u64;
            let mut avail_kb = 0u64;
            for line in meminfo.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total_kb = rest.split_whitespace().next().unwrap().parse().unwrap();
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    avail_kb = rest.split_whitespace().next().unwrap().parse().unwrap();
                }
            }
            let expected_used = total_kb.saturating_sub(avail_kb) * 1024;
            let diff_bytes = snap.ram_used_bytes.abs_diff(expected_used);
            let max_diff = 350 * 1024 * 1024;
            assert!(
                diff_bytes <= max_diff,
                "sysinfo RAM {} diverged from /proc/meminfo {} by {} bytes",
                snap.ram_used_bytes,
                expected_used,
                diff_bytes
            );
        }
    }
}
