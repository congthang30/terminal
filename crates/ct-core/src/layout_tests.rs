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
