//! Ctrl+F uses the focused or hovered Database section, behind the editor shortcuts.
use super::*;
use codisseu_core::remote::{CatalogGroup, CatalogPage, RemoteService};
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "database_search_tests.rs"]
mod tests;

pub(super) type CatalogKey = (String, CatalogGroup);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SearchTarget {
    Explorer,
    Group(CatalogKey),
    Files,
}

impl SearchTarget {
    fn input_id(&self) -> egui::Id {
        match self {
            Self::Explorer => egui::Id::unique("codisseu.database.find.explorer"),
            Self::Group(key) => egui::Id::unique(("codisseu.database.find.group", key)),
            Self::Files => egui::Id::unique("codisseu.database.find.files"),
        }
    }
}

struct Search {
    target: SearchTarget,
    entered: String,
    needle: String,
    focus: bool,
    return_focus: Option<egui::Id>,
    // Server-side search replaces a cached page. Keep the prior page and its
    // real cursors so Escape can restore it without another request.
    previous_page: Option<Option<CatalogPage>>,
}

#[derive(Default)]
pub(super) struct DatabaseSearch {
    search: Option<Search>,
    restoring: BTreeMap<CatalogKey, Option<CatalogPage>>,
    panel: Option<(egui::Rect, f32)>,
    files_top: Option<f32>,
    groups: Vec<(egui::Rect, CatalogKey)>,
    focused: Option<(egui::Id, SearchTarget)>,
    pointer_intent: bool,
}

impl DatabaseSearch {
    pub(super) fn begin_panel(&mut self, rect: egui::Rect, header_bottom: f32) {
        self.panel = Some((rect, header_bottom));
        self.files_top = None;
        self.groups.clear();
        self.focused = None;
    }

    pub(super) fn observe_files(&mut self, y: f32) {
        self.files_top = Some(y);
    }

    pub(super) fn observe_group(&mut self, rect: egui::Rect, key: CatalogKey) {
        if rect.is_positive() {
            self.groups.push((rect, key));
        }
    }

    pub(super) fn observe_focus(&mut self, response: &egui::Response, target: SearchTarget) {
        if response.has_focus() {
            self.focused = Some((response.id, target));
        }
    }

    fn hovered(&self, ctx: &egui::Context) -> Option<SearchTarget> {
        let position = ctx.input(|input| input.pointer.hover_pos())?;
        let (panel, header_bottom) = self.panel?;
        if !panel.contains(position) {
            return None;
        }
        if position.y <= header_bottom {
            return Some(SearchTarget::Explorer);
        }
        if self.files_top.is_some_and(|top| position.y >= top) {
            return Some(SearchTarget::Files);
        }
        self.groups
            .iter()
            .find(|(rect, _)| rect.contains(position))
            .map_or(Some(SearchTarget::Explorer), |(_, key)| {
                Some(SearchTarget::Group(key.clone()))
            })
    }

    fn input_focused(&self, ctx: &egui::Context) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| ctx.memory(|memory| memory.has_focus(search.target.input_id())))
    }

    fn locate(&self, ctx: &egui::Context, editor_focused: bool) -> Option<SearchTarget> {
        let hovered = self.hovered(ctx);
        if self.pointer_intent && hovered.is_some() {
            return hovered;
        }
        if self.input_focused(ctx) {
            return self.search.as_ref().map(|search| search.target.clone());
        }
        if editor_focused {
            return None;
        }
        hovered.or_else(|| {
            let (id, target) = self.focused.as_ref()?;
            ctx.memory(|memory| memory.has_focus(*id))
                .then(|| target.clone())
        })
    }

    fn close(&mut self, ctx: &egui::Context) {
        if let Some(search) = self.search.take() {
            ctx.memory_mut(|memory| {
                memory.surrender_focus(search.target.input_id());
                if let Some(id) = search.return_focus {
                    memory.request_focus(id);
                }
            });
            if let (SearchTarget::Group(key), Some(page)) = (search.target, search.previous_page) {
                self.restoring.insert(key, page);
            }
        }
    }

    pub(super) fn open(&mut self, ctx: &egui::Context, target: SearchTarget) {
        self.pointer_intent = false;
        if let Some(search) = self
            .search
            .as_mut()
            .filter(|search| search.target == target)
        {
            search.focus = true;
            return;
        }
        self.close(ctx);
        self.search = Some(Search {
            target,
            entered: String::new(),
            needle: String::new(),
            focus: true,
            return_focus: ctx.memory(|memory| memory.focused()),
            previous_page: None,
        });
    }

    pub(super) fn showing(&self, target: &SearchTarget) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| &search.target == target)
    }

    pub(super) fn active_group(&self) -> Option<&CatalogKey> {
        match &self.search.as_ref()?.target {
            SearchTarget::Group(key) => Some(key),
            _ => None,
        }
    }

    pub(super) fn invalidate_catalog_pages(&mut self) {
        self.restoring.clear();
        if let Some(search) = &mut self.search {
            search.previous_page = None;
        }
    }

    pub(super) fn reset_catalog_search(&mut self) {
        self.invalidate_catalog_pages();
        self.groups.clear();
        if !self.showing(&SearchTarget::Files) {
            self.search = None;
        }
    }

    pub(super) fn restore_pages(&mut self, service: &mut RemoteService) {
        if service.is_busy() {
            return;
        }
        for (key, page) in std::mem::take(&mut self.restoring) {
            if let Some(page) = page {
                service.explorer_catalog.insert(key, page);
            } else {
                service.explorer_catalog.remove(&key);
            }
        }
    }

    pub(super) fn preserving_page(&self, key: &CatalogKey) -> Option<&Option<CatalogPage>> {
        self.restoring.get(key)
    }

    pub(super) fn remember_group_page(&mut self, key: &CatalogKey, page: Option<CatalogPage>) {
        if let Some(search) = self.search.as_mut()
            && search.target == SearchTarget::Group(key.clone())
            && search.previous_page.is_none()
        {
            search.previous_page = Some(page);
        }
    }

    pub(super) fn query(&self, target: &SearchTarget) -> Option<&str> {
        self.search
            .as_ref()
            .filter(|search| &search.target == target && !search.needle.is_empty())
            .map(|search| search.needle.as_str())
    }

    pub(super) fn field(
        &mut self,
        ui: &mut egui::Ui,
        target: &SearchTarget,
        label: &str,
        indent: f32,
        apply: bool,
        busy: bool,
    ) -> Option<String> {
        let search = self
            .search
            .as_mut()
            .filter(|search| &search.target == target)?;
        ui.horizontal(|ui| {
            ui.add_space(indent);
            let width = (ui.available_width() - if apply { 34. } else { 12. }).max(40.);
            let response = ui.add(
                egui::TextEdit::singleline(&mut search.entered)
                    .id(target.input_id())
                    .char_limit(256)
                    .hint_text("Filtrar por nome…")
                    .margin(egui::vec2(6., 4.))
                    .desired_width(width),
            );
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
            if std::mem::take(&mut search.focus) {
                response.request_focus();
                response.scroll_to_me(None);
            }
            if response.changed() {
                search.needle = search.entered.trim().to_lowercase();
            }
            let enter = apply
                && (response.has_focus() || response.lost_focus())
                && consume_exact(ui.ctx(), Modifiers::NONE, Key::Enter);
            let clicked = apply
                && ui
                    .add_enabled_ui(!busy, |ui| {
                        let description = label.strip_prefix("Filtrar ").unwrap_or(label);
                        components::icon_button(
                            ui,
                            Icon::Search,
                            &format!("Aplicar filtro · {description}"),
                            false,
                            24.,
                        )
                    })
                    .inner
                    .clicked();
            if (enter || clicked) && !busy {
                response.request_focus();
                Some(search.entered.clone())
            } else {
                None
            }
        })
        .inner
    }
}

pub(super) fn name_matches(name: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if name.is_ascii() && needle.is_ascii() {
        name.as_bytes()
            .windows(needle.len())
            .any(|part| part.eq_ignore_ascii_case(needle.as_bytes()))
    } else {
        name.to_lowercase().contains(needle)
    }
}

impl CodisseuApp {
    pub(super) fn database_search_focused(&self, ctx: &egui::Context) -> bool {
        self.show_database && self.database_ui.search.input_focused(ctx)
    }

    pub(super) fn database_search_shortcuts(&mut self, ctx: &egui::Context) -> bool {
        if !self.show_database
            || self.ai_chat.open
            || (self.jira_ui.open && self.service.jira.profile.enabled)
            || (self.show_activity
                && self.tool_tab == ToolTab::Terminal
                && self.terminal_ui.maximized)
            || self.query_library_modal_open()
            || egui::Popup::is_any_open(ctx)
        {
            return false;
        }
        let editor_focused = self.editor_focused(ctx);
        let search = &mut self.database_ui.search;
        let (pointer_moved, editing) = ctx.input(|input| {
            let mut pointer_moved = false;
            let mut editing = false;
            for event in &input.events {
                match event {
                    egui::Event::PointerMoved(_) => pointer_moved = true,
                    egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } if *key != Key::F || !modifiers.command => editing = true,
                    _ => (),
                }
            }
            (pointer_moved, editing)
        });
        // A pointer deliberately moved into the panel can target it even when
        // the editor still owns the caret. Later typing makes the editor the
        // shortcut owner again when the pointer merely rests over Database.
        if pointer_moved {
            search.pointer_intent = search.hovered(ctx).is_some();
        } else if editor_focused && editing {
            search.pointer_intent = false;
        }
        let target = search.locate(ctx, editor_focused);
        if target.is_none() {
            return false;
        }
        if search.search.is_some() && consume_exact(ctx, Modifiers::NONE, Key::Escape) {
            search.close(ctx);
            return true;
        }
        if let Some(target) = target
            && consume_exact(ctx, Modifiers::COMMAND, Key::F)
        {
            search.open(ctx, target);
            return true;
        }
        false
    }
}
