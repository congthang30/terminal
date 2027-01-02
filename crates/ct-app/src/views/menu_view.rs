use std::sync::Arc;

use crate::theme::ui_px as px;
use ct_core::config_types::AppConfig;
use ct_core::shortcuts::shortcut_entries;
use gpui::{Context, Entity, FontWeight, MouseButton, SharedString, Window, div, prelude::*};

use crate::theme::{
    FONT_SIZE_PROFILE, FONT_SIZE_SMALL, RADIUS_CONTROL, RADIUS_PANEL, SPACE_LG, SPACE_MD, SPACE_SM,
    ThemeTokens,
};
use crate::views::menu_general::{header_btn, render_general_section};
use crate::views::menu_lists::render_workspaces_section;
use crate::views::menu_palette::render_palette_section;
use crate::views::menu_shortcuts::render_shortcuts_section;
use crate::views::text_field::InlineTextField;

pub type ThemeSelectCallback = Arc<dyn Fn(String, &mut gpui::App) + Send + Sync>;
pub type ConfigSaveCallback = Arc<dyn Fn(AppConfig, &mut gpui::App) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSection {
    Palette,
    General,
    Workspaces,
    Shortcuts,
}

const SECTIONS: &[(MenuSection, &str)] = &[
    (MenuSection::Palette, "Palette"),
    (MenuSection::General, "General"),
    (MenuSection::Workspaces, "Workspaces"),
    (MenuSection::Shortcuts, "Shortcuts"),
];

pub struct MenuView {
    pub(crate) active_section: MenuSection,
    pub(crate) active_theme_id: String,
    pub(crate) show_all_palettes: bool,
    pub(crate) saved_config: AppConfig,
    pub(crate) draft: AppConfig,
    pub(crate) palette_search: Entity<InlineTextField>,
    pub(crate) title_input: Entity<InlineTextField>,
    pub(crate) avatar_input: Entity<InlineTextField>,
    pub(crate) new_ws_name: Entity<InlineTextField>,
    pub(crate) new_ws_root: Entity<InlineTextField>,
    pub(crate) shortcut_fields: Vec<(&'static str, Entity<InlineTextField>)>,
    pub(crate) status_banner: Option<(bool, String)>,
    pub(crate) theme: ThemeTokens,
    pub(crate) on_select_theme: ThemeSelectCallback,
    pub(crate) on_save_config: ConfigSaveCallback,
}

impl MenuView {
    pub fn new(
        config: AppConfig,
        active_theme_id: String,
        theme: ThemeTokens,
        on_select_theme: ThemeSelectCallback,
        on_save_config: ConfigSaveCallback,
        cx: &mut Context<Self>,
    ) -> Self {
        let avatar_val = config.avatar_path.as_deref().unwrap_or("");
        let shortcut_fields = shortcut_entries(&config.shortcuts)
            .into_iter()
            .map(|e| {
                let id = format!("sc-{}", e.key);
                (e.key, make_input(id, "Key combo", &e.value, &theme, cx))
            })
            .collect();

        Self {
            active_section: MenuSection::General,
            active_theme_id,
            show_all_palettes: false,
            palette_search: make_input("palette-search", "Filter palettes…", "", &theme, cx),
            title_input: make_input("cfg-title", "Header title", &config.app_title, &theme, cx),
            avatar_input: make_input(
                "cfg-avatar",
                "~/Pictures/avatar.png",
                avatar_val,
                &theme,
                cx,
            ),
            new_ws_name: make_input("ws-new-name", "Workspace name", "", &theme, cx),
            new_ws_root: make_input("ws-new-root", "/path/to/workspace", "", &theme, cx),
            shortcut_fields,
            saved_config: config.clone(),
            draft: config,
            status_banner: None,
            theme,
            on_select_theme,
            on_save_config,
        }
    }

    pub fn set_config_load_warning(&mut self, err: String, cx: &mut Context<Self>) {
        self.status_banner = Some((
            true,
            format!(
                "Failed to load config.toml ({err}). Using defaults — saving will prompt to back up & overwrite."
            ),
        ));
        cx.notify();
    }

    pub fn set_status_banner(&mut self, is_err: bool, msg: String, cx: &mut Context<Self>) {
        self.status_banner = Some((is_err, msg));
        cx.notify();
    }

    pub fn mark_config_saved(&mut self, saved: AppConfig, msg: String, cx: &mut Context<Self>) {
        self.title_input
            .update(cx, |f, cx| f.set_value(saved.app_title.clone(), cx));
        self.saved_config = saved.clone();
        self.draft = saved;
        self.status_banner = Some((false, msg));
        cx.notify();
    }

    pub fn set_theme(&mut self, theme_id: String, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.active_theme_id = theme_id.clone();
        self.draft.theme = theme_id;
        self.theme = theme.clone();
        for inp in self.all_inputs() {
            inp.update(cx, |f, cx| f.set_theme(theme.clone(), cx));
        }
        cx.notify();
    }

    fn all_inputs(&self) -> Vec<Entity<InlineTextField>> {
        let mut all = vec![
            self.palette_search.clone(),
            self.title_input.clone(),
            self.avatar_input.clone(),
            self.new_ws_name.clone(),
            self.new_ws_root.clone(),
        ];
        for (_, f) in &self.shortcut_fields {
            all.push(f.clone());
        }
        all
    }
}

impl Render for MenuView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let header = render_header(self, theme, cx);
        let body: gpui::AnyElement = match self.active_section {
            MenuSection::Palette => render_palette_section(self, cx).into_any_element(),
            MenuSection::General => render_general_section(self, cx).into_any_element(),
            MenuSection::Workspaces => render_workspaces_section(self, cx).into_any_element(),
            MenuSection::Shortcuts => render_shortcuts_section(self, cx).into_any_element(),
        };

        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS_PANEL))
            .border_1()
            .border_color(theme.border_unfocused)
            .bg(theme.bg_window)
            .overflow_hidden()
            .child(header);

        if let Some((is_err, msg)) = &self.status_banner {
            root = root.child(
                div()
                    .px(px(SPACE_LG))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(if *is_err {
                        theme.status_error
                    } else {
                        theme.border_subtle
                    })
                    .bg(theme.bg_overlay)
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(if *is_err {
                        theme.status_error
                    } else {
                        theme.status_ready
                    })
                    .child(msg.clone()),
            );
        }

        root.child(body)
    }
}

fn render_header(
    view: &MenuView,
    theme: &ThemeTokens,
    cx: &mut Context<MenuView>,
) -> impl IntoElement + use<> {
    let mut tabs = div().flex().items_center().gap(px(SPACE_SM));
    for &(sec, label) in SECTIONS {
        let active = view.active_section == sec;
        tabs = tabs.child(
            div()
                .id(SharedString::from(format!("menu-sec-{label}")))
                .px(px(SPACE_MD))
                .py(px(4.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(if active {
                    theme.border_focused
                } else {
                    theme.border_subtle
                })
                .bg(if active {
                    theme.bg_active_surface
                } else {
                    theme.bg_overlay
                })
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active {
                    theme.accent_cyan_bright
                } else {
                    theme.text_muted
                })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.active_section = sec;
                        cx.notify();
                    }),
                )
                .child(label),
        );
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(SPACE_LG))
        .py(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_pane_header)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_LG))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_PROFILE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Settings"),
                )
                .child(tabs),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(header_btn(
                    "menu-revert",
                    "Revert",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.revert_draft(cx)),
                ))
                .child(header_btn(
                    "menu-save",
                    "Save Settings",
                    true,
                    theme,
                    cx.listener(|this, _, _, cx| this.save_draft(cx)),
                )),
        )
}

fn make_input(
    id: impl Into<SharedString>,
    placeholder: &'static str,
    initial: &str,
    theme: &ThemeTokens,
    cx: &mut Context<MenuView>,
) -> Entity<InlineTextField> {
    let val = initial.to_string();
    let t = theme.clone();
    let id = id.into();
    cx.new(|cx| InlineTextField::new(id, placeholder, t, None, None, cx).with_value(val))
}
