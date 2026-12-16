use serde::{Deserialize, Serialize};

pub const DEFAULT_MIN_PANE_WIDTH_PX: f64 = 260.0;
pub const DEFAULT_FOUR_PANE_RATIOS: [f64; 4] = [23.0, 24.0, 28.0, 25.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutPreset {
    Columns,
    #[serde(rename = "grid-2x2")]
    Grid2x2,
    MainStack,
    Single,
}

impl LayoutPreset {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "grid-2x2" => Self::Grid2x2,
            "main-stack" => Self::MainStack,
            "single" => Self::Single,
            _ => Self::Columns,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Columns => "columns",
            Self::Grid2x2 => "grid-2x2",
            Self::MainStack => "main-stack",
            Self::Single => "single",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Columns => "Columns",
            Self::Grid2x2 => "2x2 Grid",
            Self::MainStack => "Main + Stack",
            Self::Single => "Single",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusDirection {
    Prev,
    Next,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutPlan {
    pub preset: LayoutPreset,
    pub ratios: Vec<f64>,
    pub main_ratio: f64,
    pub stack_ratios: Vec<f64>,
    pub visible_indices: Vec<usize>,
}

pub fn normalize_ratios(ratios: &[f64]) -> Vec<f64> {
    if ratios.is_empty() {
        return Vec::new();
    }
    let positive: Vec<f64> = ratios
        .iter()
        .map(|&value| {
            if value.is_finite() && value > 0.0 {
                value
            } else {
                1.0
            }
        })
        .collect();
    let total: f64 = positive.iter().sum();
    if total <= 0.0 {
        let equal = 100.0 / positive.len() as f64;
        return vec![equal; positive.len()];
    }
    positive.into_iter().map(|v| (v * 100.0) / total).collect()
}

pub fn append_pane_ratio(ratios: &[f64]) -> Vec<f64> {
    if ratios.is_empty() {
        return vec![100.0];
    }
    let normalized = normalize_ratios(ratios);
    let new_share = 100.0 / (normalized.len() + 1) as f64;
    let scale = (100.0 - new_share) / 100.0;
    let mut next: Vec<f64> = normalized.into_iter().map(|v| v * scale).collect();
    next.push(new_share);
    next
}

pub fn remove_pane_ratio(ratios: &[f64], remove_index: usize) -> Vec<f64> {
    if remove_index >= ratios.len() {
        return normalize_ratios(ratios);
    }
    let remaining: Vec<f64> = ratios
        .iter()
        .enumerate()
        .filter_map(|(idx, &v)| (idx != remove_index).then_some(v))
        .collect();
    normalize_ratios(&remaining)
}

pub fn apply_splitter_delta(
    ratios: &[f64],
    left_index: usize,
    delta_px: f64,
    container_size_px: f64,
    min_pane_size_px: f64,
) -> Vec<f64> {
    let mut next = normalize_ratios(ratios);
    let right_index = left_index + 1;
    if right_index >= next.len() || container_size_px <= 0.0 {
        return next;
    }
    let left_ratio = next[left_index];
    let right_ratio = next[right_index];
    let pair_total = left_ratio + right_ratio;

    let raw_min_pct = (min_pane_size_px / container_size_px) * 100.0;
    let min_pct = raw_min_pct.min(pair_total / 2.0);
    let delta_pct = (delta_px / container_size_px) * 100.0;

    let clamped_left = (left_ratio + delta_pct).clamp(min_pct, pair_total - min_pct);
    next[left_index] = clamped_left;
    next[right_index] = pair_total - clamped_left;
    next
}

pub fn clamp_single_split_ratio(
    current_percent: f64,
    delta_px: f64,
    container_size_px: f64,
    min_pane_size_px: f64,
) -> f64 {
    if container_size_px <= 0.0 {
        return current_percent.clamp(20.0, 80.0);
    }
    let min_pct = ((min_pane_size_px / container_size_px) * 100.0).min(45.0);
    let delta_pct = (delta_px / container_size_px) * 100.0;
    (current_percent + delta_pct).clamp(min_pct, 100.0 - min_pct)
}

pub fn cycle_focus_index(
    current_index: Option<usize>,
    pane_count: usize,
    direction: FocusDirection,
) -> Option<usize> {
    if pane_count == 0 {
        return None;
    }
    let safe = current_index.filter(|&i| i < pane_count).unwrap_or(0);
    let next = match direction {
        FocusDirection::Next => (safe + 1) % pane_count,
        FocusDirection::Prev => (safe + pane_count - 1) % pane_count,
    };
    Some(next)
}

pub fn compute_layout_plan(
    preset: LayoutPreset,
    pane_count: usize,
    focused_index: usize,
    ratios: &[f64],
    main_ratio: f64,
    is_zoomed: bool,
) -> LayoutPlan {
    if pane_count == 0 {
        return LayoutPlan {
            preset,
            ratios: Vec::new(),
            main_ratio: 55.0,
            stack_ratios: Vec::new(),
            visible_indices: Vec::new(),
        };
    }
    let safe_focus = focused_index.min(pane_count - 1);
    if is_zoomed || preset == LayoutPreset::Single || pane_count == 1 {
        return LayoutPlan {
            preset: LayoutPreset::Single,
            ratios: vec![100.0],
            main_ratio: 100.0,
            stack_ratios: Vec::new(),
            visible_indices: vec![safe_focus],
        };
    }
    let all_indices: Vec<usize> = (0..pane_count).collect();
    let normalized = if ratios.len() == pane_count {
        normalize_ratios(ratios)
    } else {
        normalize_ratios(&vec![1.0; pane_count])
    };
    let stack_count = pane_count.saturating_sub(1);
    let stack_ratios = normalize_ratios(&vec![1.0; stack_count]);
    LayoutPlan {
        preset,
        ratios: normalized,
        main_ratio: main_ratio.clamp(25.0, 80.0),
        stack_ratios,
        visible_indices: all_indices,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() <= tol,
            "expected {expected} ± {tol}, got {actual}"
        );
    }

    #[test]
    fn normalizes_ratios_to_sum_to_100() {
        assert_eq!(normalize_ratios(&[2.0, 3.0, 5.0]), vec![20.0, 30.0, 50.0]);
    }

    #[test]
    fn preserves_screenshot_default_four_pane_ratios() {
        assert_eq!(
            normalize_ratios(&DEFAULT_FOUR_PANE_RATIOS),
            vec![23.0, 24.0, 28.0, 25.0]
        );
    }

    #[test]
    fn rebalances_cleanly_on_append_and_remove() {
        let after_add = append_pane_ratio(&[50.0, 50.0]);
        assert_eq!(after_add.len(), 3);
        assert_close(after_add.iter().sum(), 100.0, 1e-6);

        let after_remove = remove_pane_ratio(&[23.0, 24.0, 28.0, 25.0], 1);
        assert_eq!(after_remove.len(), 3);
        assert_close(after_remove.iter().sum(), 100.0, 1e-6);
    }

    #[test]
    fn clamps_splitter_drags_to_enforce_min_260px_width() {
        let container_px = 1600.0;
        let resized = apply_splitter_delta(
            &[25.0, 25.0, 25.0, 25.0],
            0,
            -500.0,
            container_px,
            DEFAULT_MIN_PANE_WIDTH_PX,
        );
        let left_px = (resized[0] / 100.0) * container_px;
        let right_px = (resized[1] / 100.0) * container_px;
        assert_close(left_px, DEFAULT_MIN_PANE_WIDTH_PX, 1e-4);
        assert_close(right_px, 800.0 - DEFAULT_MIN_PANE_WIDTH_PX, 1e-4);
        assert_close(resized[2], 25.0, 1e-6);
        assert_close(resized[3], 25.0, 1e-6);
    }

    #[test]
    fn clamps_main_stack_ratio_within_safe_bounds() {
        let widened = clamp_single_split_ratio(55.0, 900.0, 1200.0, DEFAULT_MIN_PANE_WIDTH_PX);
        assert_close(widened, 100.0 - (260.0 / 1200.0) * 100.0, 1e-4);

        let narrowed = clamp_single_split_ratio(55.0, -900.0, 1200.0, DEFAULT_MIN_PANE_WIDTH_PX);
        assert_close(narrowed, (260.0 / 1200.0) * 100.0, 1e-4);
    }

    #[test]
    fn cycles_pane_focus_in_both_directions_with_wrap_around() {
        assert_eq!(cycle_focus_index(Some(0), 4, FocusDirection::Prev), Some(3));
        assert_eq!(cycle_focus_index(Some(3), 4, FocusDirection::Next), Some(0));
        assert_eq!(cycle_focus_index(Some(1), 4, FocusDirection::Next), Some(2));
        assert_eq!(cycle_focus_index(Some(0), 0, FocusDirection::Next), None);
    }

    #[test]
    fn computes_single_zoomed_and_main_stack_plans() {
        let zoomed = compute_layout_plan(
            LayoutPreset::Columns,
            4,
            2,
            &[23.0, 24.0, 28.0, 25.0],
            55.0,
            true,
        );
        assert_eq!(zoomed.preset, LayoutPreset::Single);
        assert_eq!(zoomed.visible_indices, vec![2]);

        let main_stack = compute_layout_plan(
            LayoutPreset::MainStack,
            4,
            1,
            &[23.0, 24.0, 28.0, 25.0],
            60.0,
            false,
        );
        assert_eq!(main_stack.preset, LayoutPreset::MainStack);
        assert_close(main_stack.main_ratio, 60.0, 1e-6);
        assert_eq!(main_stack.stack_ratios.len(), 3);
    }

    #[test]
    fn forces_single_full_width_layout_for_one_pane() {
        let grid = compute_layout_plan(LayoutPreset::Grid2x2, 1, 0, &[100.0], 55.0, false);
        assert_eq!(grid.preset, LayoutPreset::Single);
        assert_eq!(grid.ratios, vec![100.0]);
        assert_eq!(grid.visible_indices, vec![0]);

        let stack = compute_layout_plan(LayoutPreset::MainStack, 1, 0, &[100.0], 55.0, false);
        assert_eq!(stack.preset, LayoutPreset::Single);
    }
}
