use std::collections::{HashMap, HashSet};

use ct_core::views::files::{FileEntry, FilePreview, list_directory, read_file_preview};
use gpui::{
    ClipboardItem, Context, Entity, MouseButton, MouseMoveEvent, MouseUpEvent, Window, div,
    prelude::*,
};

use crate::theme::{
    FILES_SIDEBAR_DEFAULT, FILES_SIDEBAR_MAX, FILES_SIDEBAR_MIN, FONT_SIZE_SMALL, FONT_SIZE_STATUS,
    RADIUS_PANEL, SPACE_MD, SPACE_SM, ThemeTokens, ui_px as px,
};
use crate::views::files_preview::{format_file_size, format_relative_path, render_preview_body};
use crate::views::files_tree::{files_toolbar_btn, render_files_sidebar, render_files_splitter};
use crate::views::text_field::InlineTextField;

pub struct FilesView {
    pub(crate) workspace_root: String,
    pub(crate) show_hidden: bool,
    filter_query: String,
    pub(crate) selected_path: Option<String>,
    selected_ext: Option<String>,
    preview: Option<FilePreview>,
    preview_error: Option<String>,
    pub(crate) expanded_dirs: HashSet<String>,
    pub(crate) dir_cache: HashMap<String, Vec<FileEntry>>,
    pub(crate) sidebar_width: f32,
    pub(crate) drag_start_x: Option<f32>,
    pub(crate) search_input: Entity<InlineTextField>,
    pub(crate) theme: ThemeTokens,
}

impl FilesView {
    pub fn new(workspace_root: String, theme: ThemeTokens, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InlineTextField::new(
                "files-search",
                "Filter files in opened folders…",
                theme.clone(),
                None,
                None,
                cx,
            )
        });
        let mut view = Self {
            workspace_root,
            show_hidden: true,
            filter_query: String::new(),
            selected_path: None,
            selected_ext: None,
            preview: None,
            preview_error: None,
            expanded_dirs: HashSet::new(),
            dir_cache: HashMap::new(),
            sidebar_width: FILES_SIDEBAR_DEFAULT,
            drag_start_x: None,
            search_input,
            theme,
        };
        view.refresh_root(cx);
        view
    }

    pub fn set_workspace_root(&mut self, next_root: String, cx: &mut Context<Self>) {
        self.workspace_root = next_root;
        self.selected_path = None;
        self.selected_ext = None;
        self.preview = None;
        self.preview_error = None;
        self.expanded_dirs.clear();
        self.dir_cache.clear();
        self.refresh_root(cx);
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        self.search_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    pub fn refresh_root(&mut self, cx: &mut Context<Self>) {
        let root = self.workspace_root.clone();
        let show_hidden = self.show_hidden;
        let open_dirs: Vec<String> = self.expanded_dirs.iter().cloned().collect();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let mut map = HashMap::new();
                    let root_entries = list_directory(&root, &root, show_hidden)?;
                    map.insert(root.clone(), root_entries);
                    for dir in open_dirs {
                        if let Ok(items) = list_directory(&root, &dir, show_hidden) {
                            map.insert(dir, items);
                        }
                    }
                    Ok::<_, ct_core::error::AppError>(map)
                })
                .await;
            if let Err(err) = this.update(cx, |view, cx| {
                match loaded {
                    Ok(map) => view.dir_cache = map,
                    Err(err) => view.preview_error = Some(err.to_string()),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "files root update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn toggle_dir(&mut self, path: String, cx: &mut Context<Self>) {
        self.selected_path = Some(path.clone());
        if self.expanded_dirs.remove(&path) {
            cx.notify();
            return;
        }
        self.expanded_dirs.insert(path.clone());
        if self.dir_cache.contains_key(&path) {
            cx.notify();
            return;
        }
        let root = self.workspace_root.clone();
        let show_hidden = self.show_hidden;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { list_directory(&root, &path, show_hidden).map(|v| (path, v)) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| {
                match res {
                    Ok((dir_path, items)) => {
                        view.dir_cache.insert(dir_path, items);
                    }
                    Err(err) => view.preview_error = Some(err.to_string()),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "files dir toggle update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn open_file(&mut self, entry: FileEntry, cx: &mut Context<Self>) {
        self.selected_path = Some(entry.path.clone());
        self.selected_ext = entry.extension.clone();
        self.preview_error = None;
        let root = self.workspace_root.clone();
        let path = entry.path;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { read_file_preview(&root, &path) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(prev) => {
                    view.preview = Some(prev);
                    view.preview_error = None;
                    cx.notify();
                }
                Err(err) => {
                    view.preview = None;
                    view.preview_error = Some(err.to_string());
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "files preview update dropped");
            }
        })
        .detach();
    }

    fn collect_visible_rows(
        &self,
        dir_path: &str,
        depth: usize,
        out: &mut Vec<(FileEntry, usize, bool)>,
    ) {
        let Some(items) = self.dir_cache.get(dir_path) else {
            return;
        };
        let query = self.filter_query.as_str();
        for entry in items {
            let is_expanded = entry.is_dir && self.expanded_dirs.contains(&entry.path);
            let is_match =
                query.is_empty() || entry.name.to_ascii_lowercase().contains(query) || is_expanded;
            if !is_match {
                continue;
            }
            out.push((entry.clone(), depth, is_expanded));
            if is_expanded {
                self.collect_visible_rows(&entry.path, depth + 1, out);
            }
        }
    }
}

impl Render for FilesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.filter_query = self
            .search_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let mut rows = Vec::new();
        self.collect_visible_rows(&self.workspace_root, 0, &mut rows);

        let theme = &self.theme;
        let breadcrumb = self
            .selected_path
            .as_deref()
            .map(|p| format_relative_path(&self.workspace_root, p))
            .unwrap_or_else(|| "Explorer".to_string());
        let meta = self
            .preview
            .as_ref()
            .map(|p| format_file_size(p.size_bytes))
            .unwrap_or_default();

        let mut right_meta = div().flex().items_center().gap(px(SPACE_SM)).child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(meta),
        );
        if let Some(path_str) = self.selected_path.clone() {
            right_meta = right_meta.child(files_toolbar_btn(
                "files-copy-path",
                "Copy path",
                false,
                theme,
                move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(path_str.clone())),
            ));
        }

        let preview_pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_pane_header)
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_STATUS))
                            .text_color(theme.text_primary)
                            .child(breadcrumb),
                    )
                    .child(right_meta),
            )
            .child(render_preview_body(
                self.preview.as_ref(),
                self.selected_ext.as_deref(),
                self.preview_error.as_deref(),
                theme,
            ));

        div()
            .id("files-view-root")
            .flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS_PANEL))
            .border_1()
            .border_color(theme.border_unfocused)
            .bg(theme.bg_window)
            .overflow_hidden()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Some(prev_x) = this.drag_start_x {
                    let cur_x = f32::from(ev.position.x);
                    this.sidebar_width = (this.sidebar_width + (cur_x - prev_x))
                        .clamp(FILES_SIDEBAR_MIN, FILES_SIDEBAR_MAX);
                    this.drag_start_x = Some(cur_x);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.drag_start_x = None),
            )
            .child(render_files_sidebar(self, rows, cx))
            .child(render_files_splitter(theme, cx))
            .child(preview_pane)
    }
}
