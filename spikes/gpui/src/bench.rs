use std::fs;
use std::time::{Duration, Instant};

use crate::terminal_engine::TerminalEngine;

pub fn run_headless_benchmarks() -> Result<(), String> {
    println!("=== G0 BENCHMARK 1: yes | head -n 500000 ===");
    let yes_res = run_flood_command("sh", &["-c", "yes | head -n 500000"])?;
    println!(
        "  bytes={} elapsed_ms={} throughput={:.1} MB/s snapshots={} avg_snap_us={}",
        yes_res.bytes,
        yes_res.elapsed.as_millis(),
        yes_res.mb_per_sec(),
        yes_res.snapshots,
        yes_res.avg_snapshot_us(),
    );

    println!("=== G0 BENCHMARK 2: 50MB cat ===");
    let tmp_path = "/tmp/ct_terminal_g0_50mb.txt";
    let chunk = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n".repeat(1024);
    {
        let mut buf = Vec::with_capacity(50 * 1024 * 1024);
        while buf.len() < 50 * 1024 * 1024 {
            buf.extend_from_slice(chunk.as_bytes());
        }
        buf.truncate(50 * 1024 * 1024);
        fs::write(tmp_path, &buf).map_err(|e| format!("write 50MB tmp failed: {e}"))?;
    }
    let cat_res = run_flood_command("cat", &[tmp_path])?;
    if let Err(err) = fs::remove_file(tmp_path) {
        eprintln!("[gpui-spike] failed to remove temp benchmark file: {err}");
    }
    println!(
        "  bytes={} elapsed_ms={} throughput={:.1} MB/s snapshots={} avg_snap_us={}",
        cat_res.bytes,
        cat_res.elapsed.as_millis(),
        cat_res.mb_per_sec(),
        cat_res.snapshots,
        cat_res.avg_snapshot_us(),
    );

    println!("=== G0 BENCHMARK 3: 4 idle PTY panes CPU over 10s ===");
    let mut panes = Vec::with_capacity(4);
    for _ in 0..4 {
        panes.push(TerminalEngine::spawn(120, 36, None)?);
    }
    std::thread::sleep(Duration::from_millis(800));
    for pane in &mut panes {
        let _ = pane.drain_output();
    }
    let cpu_before = read_self_cpu_ticks().unwrap_or(0);
    let wall_start = Instant::now();
    while wall_start.elapsed() < Duration::from_secs(10) {
        for pane in &mut panes {
            let _ = pane.drain_output();
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    let cpu_after = read_self_cpu_ticks().unwrap_or(cpu_before);
    let wall_secs = wall_start.elapsed().as_secs_f64();
    let cpu_secs = (cpu_after.saturating_sub(cpu_before)) as f64 / 100.0;
    let cpu_pct = (cpu_secs / wall_secs) * 100.0;
    println!(
        "  4 idle panes over {:.2}s: cpu_pct={:.2}%",
        wall_secs, cpu_pct
    );
    Ok(())
}

struct FloodResult {
    bytes: usize,
    elapsed: Duration,
    snapshots: u64,
    total_snap_us: u64,
}

impl FloodResult {
    fn mb_per_sec(&self) -> f64 {
        let secs = self.elapsed.as_secs_f64().max(0.0001);
        (self.bytes as f64 / (1024.0 * 1024.0)) / secs
    }

    fn avg_snapshot_us(&self) -> u64 {
        self.total_snap_us.checked_div(self.snapshots).unwrap_or(0)
    }
}

fn run_flood_command(prog: &str, args: &[&str]) -> Result<FloodResult, String> {
    let start = Instant::now();
    let mut engine = TerminalEngine::spawn(120, 36, Some((prog, args)))?;
    let mut total_bytes = 0usize;
    let mut snapshots = 0u64;
    let mut total_snap_us = 0u64;
    let mut last_frame = Instant::now();

    loop {
        let drained = engine.drain_output();
        total_bytes += drained;
        if last_frame.elapsed() >= Duration::from_millis(16) {
            let snap_start = Instant::now();
            let _ = engine.snapshot();
            total_snap_us += snap_start.elapsed().as_micros() as u64;
            snapshots += 1;
            last_frame = Instant::now();
        }
        if engine.is_exited() && drained == 0 {
            std::thread::sleep(Duration::from_millis(10));
            if engine.drain_output() == 0 {
                break;
            }
        } else if drained == 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    Ok(FloodResult {
        bytes: total_bytes,
        elapsed: start.elapsed(),
        snapshots,
        total_snap_us,
    })
}

fn read_self_cpu_ticks() -> Option<u64> {
    let stat = fs::read_to_string("/proc/self/stat").ok()?;
    let after_comm = stat.rsplit_once(')')?.1;
    let fields: Vec<&str> = after_comm.split_whitespace().collect();
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some(utime + stime)
}
