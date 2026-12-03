//! Saved query catalog, available independently of a live datasource or workspace.
use super::*;
use crate::database_search::{DatabaseSearch, SearchTarget, name_matches};
use codisseu_core::remote::{ConnectionConfig, DatabaseFileKind, RemoteCommand};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
pub(super) struct QueryLibrary {
    scratches_and_consoles: bool,
    scratches: bool,
    consoles: bool,
    extensions: bool,
    sql_tools: bool,
    templates: bool,
    expanded_project_paths: BTreeSet<PathBuf>,
    collapsed_sources: BTreeSet<String>,
    rename: Option<Rename>,
    delete: Option<ConnectionConfig>,
    delete_query: Option<DeleteQuery>,
}

struct DeleteQuery {
    path: PathBuf,
    sql_file: bool,
    submitted: bool,
    error: Option<String>,
}
struct Rename {
    path: PathBuf,
    sql_file: bool,
    name: String,
    focus: bool,
    submitted: Option<PathBuf>,
    error: Option<String>,
}
impl Default for QueryLibrary {
    fn default() -> Self {
        Self {
            scratches_and_consoles: true,
            scratches: true,
            consoles: true,
            extensions: true,
            sql_tools: true,
            templates: true,
            expanded_project_paths: Default::default(),
            collapsed_sources: Default::default(),
            rename: None,
            delete: None,
            delete_query: None,
        }
    }
}
fn query_source_caption(service: &codisseu_core::remote::RemoteService, id: &str) -> String {
    let profiles = &service.profiles;
    if let Some(config) = profiles.iter().find(|config| config.id == id) {
        if profiles
            .iter()
            .filter(|other| other.name == config.name)
            .count()
            > 1
        {
            let location = format!(
                "{} · {}@{}:{}",
                config.name, config.database, config.host, config.port
            );
            let mut same: Vec<_> = profiles
                .iter()
                .filter(|other| {
                    other.name == config.name
                        && other.database == config.database
                        && other.host == config.host
                        && other.port == config.port
                })
                .map(|other| &other.id)
                .collect();
            same.sort();
            if same.len() > 1 {
                return format!(
                    "{location} · {}",
                    same.iter()
                        .position(|other| other.as_str() == id)
                        .unwrap_or(0)
                        + 1
                );
            }
            return location;
        }
        return config.name.clone();
    }
    format!("Conexão removida · {id}")
}
pub(super) fn query_engine(
    service: &codisseu_core::remote::RemoteService,
    path: &std::path::Path,
) -> Option<codisseu_core::remote::Engine> {
    let id = service.console_bindings.get(path)?;
    service
        .profiles
        .iter()
        .find(|config| config.id == *id)
        .map(|config| config.engine)
}
pub(super) fn query_label(
    service: &codisseu_core::remote::RemoteService,
    path: &std::path::Path,
    tab: bool,
) -> String {
    let name = if tab
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sql"))
    {
        path.file_stem()
    } else {
        path.file_name()
    }
    .unwrap_or_default()
    .to_string_lossy();
    match service.console_bindings.get(path) {
        Some(id) => format!("{name} [{}]", query_source_caption(service, id)),
        // Unbound files keep the ordinary editor's filename, including extension.
        None => path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    }
}

fn toggle_database_folder(ui: &egui::Ui, row: &egui::Response, expanded: bool) -> bool {
    if row.clicked() {
        row.request_focus();
        return true;
    }
    row.has_focus()
        && ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::Enter)
                || input.consume_key(
                    Modifiers::NONE,
                    if expanded {
                        Key::ArrowLeft
                    } else {
                        Key::ArrowRight
                    },
                )
        })
}

fn file_matches(path: &Path, needle: &str) -> bool {
    path.file_name()
        .is_some_and(|name| name_matches(&name.to_string_lossy(), needle))
}

fn loaded_project_matches(entries: &[codisseu_core::TreeEntry], needle: &str) -> BTreeSet<usize> {
    let mut visible = BTreeSet::new();
    let mut ancestors: Vec<(usize, usize, bool)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        while ancestors
            .last()
            .is_some_and(|(_, depth, _)| entry.depth <= *depth)
        {
            ancestors.pop();
        }
        let matched = file_matches(&entry.path, needle)
            || ancestors.last().is_some_and(|(_, _, matched)| *matched);
        if matched {
            visible.insert(index);
            visible.extend(ancestors.iter().map(|(index, _, _)| *index));
        }
        if entry.is_dir {
            ancestors.push((index, entry.depth, matched));
        }
    }
    visible
}

fn database_folder(
    ui: &mut egui::Ui,
    tokens: &Tokens,
    (id, name, depth): (&str, &str, usize),
    expanded: &mut bool,
    force_open: bool,
    search: &mut DatabaseSearch,
) -> bool {
    let row = components::database_object_row(
        ui,
        egui::Id::unique(id),
        components::TreeObjectRow {
            name,
            detail: "",
            description: "",
            depth,
            expanded: Some(force_open || *expanded),
            selected: false,
            icon: Icon::Folder,
        },
        color(tokens.text),
        color(tokens.muted),
    );
    search.observe_focus(&row, SearchTarget::Files);
    if !force_open && toggle_database_folder(ui, &row, *expanded) {
        *expanded = !*expanded;
    }
    force_open || *expanded
}

impl CodisseuApp {
    pub(super) fn query_library_modal_open(&self) -> bool {
        self.query_library.rename.is_some()
            || self.query_library.delete.is_some()
            || self.query_library.delete_query.is_some()
    }
    pub(super) fn rename_query_dialog(&mut self, path: PathBuf) {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.query_library.rename = Some(Rename {
            sql_file: self.service.remote_db.database_files.contains_key(&path),
            path,
            name,
            focus: true,
            submitted: None,
            error: None,
        });
    }
    pub(super) fn delete_query_dialog(&mut self, path: PathBuf) {
        self.query_library.delete_query = Some(DeleteQuery {
            sql_file: self.service.remote_db.database_files.contains_key(&path),
            path,
            submitted: false,
            error: None,
        });
    }
    pub(super) fn delete_datasource_dialog(&mut self, config: ConnectionConfig) {
        self.query_library.delete = Some(config);
    }
    pub(super) fn query_file_label(&self, path: &std::path::Path) -> String {
        query_label(&self.service.remote_db, path, false)
    }
    pub(super) fn database_files(&mut self, ui: &mut egui::Ui) {
        let enabled = !self.service.remote_db.is_busy();
        ui.horizontal(|ui| {
            ui.set_min_height(self.tokens.tool_header_height);
            ui.add_space(12.);
            ui.label(RichText::new("Files").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.);
                let new = ui
                    .add_enabled_ui(enabled, |ui| {
                        components::icon_button(ui, Icon::NewFile, "Novo arquivo SQL", false, 24.)
                    })
                    .inner;
                egui::Popup::menu(&new).show(|ui| {
                    for (label, kind) in [
                        ("Novo scratch SQL", DatabaseFileKind::Scratch),
                        ("Novo template SQL", DatabaseFileKind::Template),
                    ] {
                        if ui.button(label).clicked() {
                            self.create_database_file(kind);
                            ui.close();
                        }
                    }
                });
                let refresh = ui
                    .add_enabled_ui(enabled, |ui| {
                        components::icon_button(
                            ui,
                            Icon::Refresh,
                            "Atualizar arquivos SQL",
                            false,
                            24.,
                        )
                    })
                    .inner;
                if refresh.clicked() {
                    self.remote_send(RemoteCommand::RefreshDatabaseFiles);
                }
            });
        });
        self.database_ui.search.field(
            ui,
            &SearchTarget::Files,
            "Buscar em Files",
            12.,
            false,
            !enabled,
        );
        let filter = self
            .database_ui
            .search
            .query(&SearchTarget::Files)
            .map(str::to_owned);
        let needle = filter.as_deref();
        let filtered = needle.is_some();
        let projects = self.database_project_files(ui, needle);
        if let Some(error) = &self.service.remote_db.database_files_error {
            ui.label(RichText::new(error).color(color(self.tokens.error)));
        }
        let workbench = ("database.files.workbench", "Scratches and Consoles", 0);
        let consoles = ("database.files.consoles", "Database Consoles", 1);
        let scratches = ("database.files.scratches", "Scratches", 1);
        let extensions = ("database.files.extensions", "Extensions", 0);
        let sql_tools = ("database.files.sql-tools", "Database Tools and SQL", 1);
        let templates = ("database.files.templates", "SQL Templates", 2);
        let scratch_files = self.filtered_database_files(
            DatabaseFileKind::Scratch,
            needle.filter(|needle| {
                !name_matches(scratches.1, needle) && !name_matches(workbench.1, needle)
            }),
        );
        let template_files = self.filtered_database_files(
            DatabaseFileKind::Template,
            needle.filter(|needle| {
                ![extensions.1, sql_tools.1, templates.1]
                    .iter()
                    .any(|name| name_matches(name, needle))
            }),
        );
        let console_groups = self.console_groups(needle.filter(|needle| {
            !name_matches(consoles.1, needle) && !name_matches(workbench.1, needle)
        }));
        let show_consoles = !filtered || !console_groups.is_empty();
        let show_scratches = !filtered || !scratch_files.is_empty();
        let show_workbench = show_consoles || show_scratches;
        if show_workbench
            && database_folder(
                ui,
                &self.tokens,
                workbench,
                &mut self.query_library.scratches_and_consoles,
                filtered,
                &mut self.database_ui.search,
            )
        {
            if show_consoles
                && database_folder(
                    ui,
                    &self.tokens,
                    consoles,
                    &mut self.query_library.consoles,
                    filtered,
                    &mut self.database_ui.search,
                )
            {
                self.saved_queries_tree(ui, console_groups, filtered);
            }
            if show_scratches
                && database_folder(
                    ui,
                    &self.tokens,
                    scratches,
                    &mut self.query_library.scratches,
                    filtered,
                    &mut self.database_ui.search,
                )
            {
                for path in scratch_files {
                    self.database_file_row(ui, path, None, 2, true);
                }
            }
        }
        let show_extensions = !filtered || !template_files.is_empty();
        if show_extensions
            && database_folder(
                ui,
                &self.tokens,
                extensions,
                &mut self.query_library.extensions,
                filtered,
                &mut self.database_ui.search,
            )
            && database_folder(
                ui,
                &self.tokens,
                sql_tools,
                &mut self.query_library.sql_tools,
                filtered,
                &mut self.database_ui.search,
            )
            && database_folder(
                ui,
                &self.tokens,
                templates,
                &mut self.query_library.templates,
                filtered,
                &mut self.database_ui.search,
            )
        {
            for path in template_files {
                self.database_file_row(ui, path, None, 3, true);
            }
        }
        if filtered && !projects && !show_workbench && !show_extensions {
            ui.horizontal(|ui| {
                ui.add_space(12.);
                ui.weak("Nenhum arquivo carregado corresponde à busca");
            });
        }
    }

    fn create_database_file(&mut self, kind: DatabaseFileKind) {
        match kind {
            DatabaseFileKind::Scratch => {
                self.query_library.scratches_and_consoles = true;
                self.query_library.scratches = true;
            }
            DatabaseFileKind::Template => {
                self.query_library.extensions = true;
                self.query_library.sql_tools = true;
                self.query_library.templates = true;
            }
        }
        self.remote_send(RemoteCommand::CreateDatabaseFile(kind));
    }

    fn filtered_database_files(
        &self,
        kind: DatabaseFileKind,
        needle: Option<&str>,
    ) -> Vec<PathBuf> {
        self.service
            .remote_db
            .database_files
            .iter()
            .filter(|(path, entry)| {
                **entry == kind && needle.is_none_or(|needle| file_matches(path, needle))
            })
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn database_project_files(&mut self, ui: &mut egui::Ui, needle: Option<&str>) -> bool {
        let declarative = self.service.workspace_file.is_some();
        let mut any_visible = false;
        for root in self.service.workspace_roots() {
            let name = self
                .service
                .workspace_folder_name(&root)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    root.file_name()
                        .unwrap_or(root.as_os_str())
                        .to_string_lossy()
                        .into_owned()
                });
            if needle.is_none() {
                any_visible = true;
                self.database_project_folder(ui, &root, &name, 0, false);
                if !self.query_library.expanded_project_paths.contains(&root) {
                    continue;
                }
            }
            let entries = &self.service.entries;
            let (start, depth_offset) = if declarative {
                let Some(index) = entries
                    .iter()
                    .position(|entry| entry.depth == 0 && entry.path == root)
                else {
                    continue;
                };
                (index + 1, 0)
            } else {
                (0, 1)
            };
            let end = if declarative {
                entries[start..]
                    .iter()
                    .position(|entry| entry.depth == 0)
                    .map_or(entries.len(), |index| start + index)
            } else {
                entries.len()
            };
            let root_matches = needle.is_some_and(|needle| name_matches(&name, needle));
            let searched = needle.map(|needle| {
                loaded_project_matches(&entries[start..end], if root_matches { "" } else { needle })
            });
            if !root_matches && searched.as_ref().is_some_and(BTreeSet::is_empty) {
                continue;
            }
            if needle.is_some() {
                any_visible = true;
                self.database_project_folder(ui, &root, &name, 0, true);
            }
            let visible = if let Some(searched) = searched {
                searched
                    .into_iter()
                    .map(|index| start + index)
                    .collect::<Vec<_>>()
            } else {
                let mut hidden_depth = None;
                self.service.entries[start..end]
                    .iter()
                    .enumerate()
                    .filter_map(|(index, entry)| {
                        if hidden_depth.is_some_and(|depth| entry.depth > depth) {
                            return None;
                        }
                        hidden_depth = (entry.is_dir
                            && !self
                                .query_library
                                .expanded_project_paths
                                .contains(&entry.path))
                        .then_some(entry.depth);
                        Some(start + index)
                    })
                    .collect()
            };
            // The shared outer scroller clips rows. Do not construct every widget
            // when an opened directory has thousands of immediate children.
            let height = 24. + ui.spacing().item_spacing.y;
            let offset = ui.next_widget_position().y;
            let clip = ui.clip_rect();
            let first =
                (((clip.top() - offset) / height).floor().max(0.) as usize).min(visible.len());
            let last = ((clip.bottom() - offset) / height).ceil().max(0.) as usize;
            let last = last.saturating_add(1).clamp(first, visible.len());
            ui.add_space(first as f32 * height);
            for &index in &visible[first..last] {
                let entry = self.service.entries[index].clone();
                let depth = entry.depth + depth_offset;
                if entry.is_dir {
                    let name = entry
                        .path
                        .file_name()
                        .unwrap_or(entry.path.as_os_str())
                        .to_string_lossy();
                    self.database_project_folder(ui, &entry.path, &name, depth, needle.is_some());
                } else {
                    self.database_file_row(ui, entry.path, None, depth, false);
                }
            }
            ui.add_space((visible.len() - last) as f32 * height);
        }
        any_visible
    }

    fn database_project_folder(
        &mut self,
        ui: &mut egui::Ui,
        path: &Path,
        name: &str,
        depth: usize,
        force_open: bool,
    ) {
        let expanded = force_open || self.query_library.expanded_project_paths.contains(path);
        let row = components::database_object_row(
            ui,
            egui::Id::unique(("database.files.project-folder", path)),
            components::TreeObjectRow {
                name,
                detail: "",
                description: "Pasta do projeto",
                depth,
                expanded: Some(expanded),
                selected: false,
                icon: Icon::Folder,
            },
            color(self.tokens.text),
            color(self.tokens.muted),
        )
        .on_hover_text(path.display().to_string());
        self.database_ui
            .search
            .observe_focus(&row, SearchTarget::Files);
        if !force_open && toggle_database_folder(ui, &row, expanded) {
            if expanded {
                self.query_library.expanded_project_paths.remove(path);
            } else {
                self.query_library
                    .expanded_project_paths
                    .insert(path.to_path_buf());
                if !self.service.tree_directory_loaded(path) {
                    self.send(Command::LoadDirectory(path.to_path_buf()));
                }
            }
        }
        if expanded && let Some(error) = self.service.tree_directory_error(path) {
            row.on_hover_text(error);
        }
    }

    fn console_groups(&self, needle: Option<&str>) -> Vec<(String, String, Vec<PathBuf>)> {
        let mut groups: BTreeMap<String, Vec<PathBuf>> = self
            .service
            .remote_db
            .profiles
            .iter()
            .map(|profile| (profile.id.clone(), Vec::new()))
            .collect();
        for (path, id) in &self.service.remote_db.console_bindings {
            groups.entry(id.clone()).or_default().push(path.clone());
        }
        let mut groups: Vec<_> = groups
            .into_iter()
            .filter_map(|(id, mut files)| {
                let caption = query_source_caption(&self.service.remote_db, &id);
                if let Some(needle) = needle
                    && !name_matches(&caption, needle)
                {
                    files.retain(|path| file_matches(path, needle));
                    if files.is_empty() {
                        return None;
                    }
                }
                Some((caption, id, files))
            })
            .collect();
        groups.sort_by(|a, b| {
            a.0.to_lowercase()
                .cmp(&b.0.to_lowercase())
                .then(a.1.cmp(&b.1))
        });
        groups
    }

    fn saved_queries_tree(
        &mut self,
        ui: &mut egui::Ui,
        groups: Vec<(String, String, Vec<PathBuf>)>,
        filtered: bool,
    ) {
        for (caption, id, mut files) in groups {
            let expanded = filtered || !self.query_library.collapsed_sources.contains(&id);
            let engine = self
                .service
                .remote_db
                .profiles
                .iter()
                .find(|config| config.id == id)
                .map(|config| config.engine);
            let row = components::database_query_row(
                ui,
                egui::Id::unique(("database.queries.source", &id)),
                components::TreeObjectRow {
                    name: &caption,
                    detail: "",
                    description: "Queries desta conexão",
                    depth: 2,
                    expanded: (!files.is_empty()).then_some(expanded),
                    selected: false,
                    icon: Icon::Folder,
                },
                engine,
                &self.tokens,
            );
            row.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::TreeItem,
                    ui.is_enabled(),
                    format!("Consoles de {caption}"),
                )
            });
            self.database_ui
                .search
                .observe_focus(&row, SearchTarget::Files);
            if !filtered && !files.is_empty() && toggle_database_folder(ui, &row, expanded) {
                if expanded {
                    self.query_library.collapsed_sources.insert(id.clone());
                } else {
                    self.query_library.collapsed_sources.remove(&id);
                }
            }
            if engine.is_some() {
                row.context_menu(|ui| {
                    if ui
                        .add_enabled(
                            !self.service.remote_db.is_busy(),
                            egui::Button::new("Nova query"),
                        )
                        .clicked()
                    {
                        self.query_library.collapsed_sources.remove(&id);
                        self.remote_send(RemoteCommand::CreateConsoleFor(id.clone()));
                        ui.close();
                    }
                });
            }
            if !expanded {
                continue;
            }
            files.sort_by(|a, b| a.file_name().cmp(&b.file_name()).then(a.cmp(b)));
            for path in files {
                self.database_file_row(ui, path, Some(&caption), 3, true);
            }
        }
    }
    fn database_file_row(
        &mut self,
        ui: &mut egui::Ui,
        path: PathBuf,
        source: Option<&str>,
        depth: usize,
        managed: bool,
    ) {
        let label = self.query_file_label(&path);
        let template =
            self.service.remote_db.database_files.get(&path) == Some(&DatabaseFileKind::Template);
        let selected = self
            .service
            .active_document()
            .is_some_and(|doc| doc.path == path);
        let detail = source.map_or_else(String::new, |source| format!("[{source}]"));
        let description = if managed {
            "Duplo clique para abrir · F2 para renomear"
        } else {
            "Duplo clique para abrir"
        };
        let row = components::database_query_row(
            ui,
            egui::Id::unique(("database.query", &path)),
            components::TreeObjectRow {
                name: &path.file_name().unwrap_or_default().to_string_lossy(),
                detail: &detail,
                description,
                depth,
                expanded: None,
                selected,
                icon: if source.is_some() {
                    Icon::Code
                } else {
                    Icon::File
                },
            },
            query_engine(&self.service.remote_db, &path),
            &self.tokens,
        )
        .on_hover_text(self.query_file_label(&path));
        row.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::TreeItem, ui.is_enabled(), &label)
        });
        self.database_ui
            .search
            .observe_focus(&row, SearchTarget::Files);
        if row.clicked() {
            row.request_focus();
        }
        if row.double_clicked()
            || (row.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)))
        {
            self.send(Command::OpenFile(path.clone()));
            self.focus_editor = true;
        }
        if managed && row.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2)) {
            self.rename_query_dialog(path.clone());
        }
        row.context_menu(|ui| {
            if ui
                .button(if source.is_some() {
                    "Abrir query"
                } else {
                    "Abrir arquivo"
                })
                .clicked()
            {
                self.send(Command::OpenFile(path.clone()));
                self.focus_editor = true;
                ui.close();
            }
            if template {
                let clean = !self
                    .service
                    .documents
                    .iter()
                    .any(|doc| doc.path == path && doc.is_dirty());
                if ui
                    .add_enabled(
                        clean && !self.service.remote_db.is_busy(),
                        egui::Button::new("Usar template em novo scratch"),
                    )
                    .on_disabled_hover_text("Salve o template antes de usar")
                    .clicked()
                {
                    self.query_library.scratches_and_consoles = true;
                    self.query_library.scratches = true;
                    self.remote_send(RemoteCommand::CreateScratchFromTemplate(path.clone()));
                    ui.close();
                }
            }
            if managed
                && ui
                    .button(if source.is_some() {
                        "Renomear query…"
                    } else {
                        "Renomear arquivo…"
                    })
                    .clicked()
            {
                self.rename_query_dialog(path.clone());
                ui.close();
            }
            if managed
                && ui
                    .button(if source.is_some() {
                        "Excluir query…"
                    } else {
                        "Excluir arquivo…"
                    })
                    .clicked()
            {
                self.delete_query_dialog(path.clone());
                ui.close();
            }
        });
    }
    pub(super) fn query_library_windows(&mut self, ctx: &egui::Context) {
        if let Some(state) = &self.query_library.rename
            && let Some(target) = &state.submitted
            && !self.service.remote_db.is_busy()
        {
            if self.service.remote_db.has_database_file(target)
                && (self.service.remote_db.error.is_none()
                    || !self.service.remote_db.has_database_file(&state.path))
            {
                let old = state.path.clone();
                let new = target.clone();
                if self.database_ui.result_source.as_ref() == Some(&old) {
                    self.database_ui.result_source = Some(new.clone());
                }
                if self.database_ui.sqlite_result_source.as_ref() == Some(&old) {
                    self.database_ui.sqlite_result_source = Some(new);
                }
                self.query_library.rename = None;
                self.focus_editor = true;
            } else if let Some(state) = &mut self.query_library.rename {
                state.submitted = None;
                state.error = self.service.remote_db.error.clone();
            }
        }
        if self.query_library.rename.is_some() {
            let query_caption =
                self.query_file_label(&self.query_library.rename.as_ref().unwrap().path);
            let mut close = false;
            let mut apply = false;
            egui::Modal::new(egui::Id::unique("database.rename.query"))
                .frame(egui::Frame::popup(&ctx.global_style()).inner_margin(16))
                .show(ctx, |ui| {
                    ui.set_width(400.);
                    self.tokens.form_style(ui);
                    let state = self.query_library.rename.as_mut().unwrap();
                    ui.heading(if state.sql_file {
                        "Renomear arquivo SQL"
                    } else {
                        "Renomear query"
                    });
                    ui.label(&query_caption);
                    let busy = state.submitted.is_some();
                    let label = ui.label(if state.sql_file {
                        "Nome do arquivo:"
                    } else {
                        "Nome da query:"
                    });
                    let input = ui
                        .add_enabled(
                            !busy,
                            egui::TextEdit::singleline(&mut state.name)
                                .desired_width(f32::INFINITY)
                                .char_limit(200),
                        )
                        .labelled_by(label.id);
                    if state.focus {
                        input.request_focus();
                        state.focus = false;
                    }
                    if let Some(error) = &state.error {
                        ui.label(RichText::new(error).color(color(self.tokens.error)));
                    }
                    ui.horizontal(|ui| {
                        apply = ui
                            .add_enabled(!busy, self.tokens.dialog_button("Renomear", true))
                            .clicked();
                        close = ui
                            .add_enabled(!busy, self.tokens.dialog_button("Cancelar", false))
                            .clicked();
                    });
                    apply |= !busy && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                    close |= !busy && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                });
            if apply {
                let state = self.query_library.rename.as_mut().unwrap();
                let target = self
                    .service
                    .remote_db
                    .console_rename_target(&state.path, &state.name);
                match target.and_then(|target| {
                    self.service
                        .dispatch(Command::RemoteDatabase(RemoteCommand::RenameConsole {
                            path: state.path.clone(),
                            name: state.name.clone(),
                        }))
                        .map(|_| target)
                }) {
                    Ok(target) => {
                        state.submitted = Some(target);
                        state.error = None;
                    }
                    Err(error) => state.error = Some(error),
                }
            }
            if close {
                self.query_library.rename = None;
                self.focus_editor = true;
            }
        }
        if self
            .query_library
            .delete_query
            .as_ref()
            .is_some_and(|state| state.submitted)
            && !self.service.remote_db.is_busy()
        {
            let state = self.query_library.delete_query.as_mut().unwrap();
            if !self.service.remote_db.has_database_file(&state.path) {
                if self.database_ui.result_source.as_ref() == Some(&state.path) {
                    self.database_ui.result_source = None;
                }
                if self.database_ui.sqlite_result_source.as_ref() == Some(&state.path) {
                    self.database_ui.sqlite_result_source = None;
                }
                self.query_library.delete_query = None;
            } else {
                state.submitted = false;
                state.error = self.service.remote_db.error.clone();
            }
        }
        if self.query_library.delete_query.is_some() {
            let query_caption =
                self.query_file_label(&self.query_library.delete_query.as_ref().unwrap().path);
            let mut close = false;
            let mut apply = false;
            egui::Modal::new(egui::Id::unique("database.delete.query"))
                .frame(egui::Frame::popup(&ctx.global_style()).inner_margin(16))
                .show(ctx, |ui| {
                    ui.set_width(400.);
                    self.tokens.form_style(ui);
                    let state = self.query_library.delete_query.as_ref().unwrap();
                    ui.heading(if state.sql_file { "Excluir arquivo SQL" } else { "Excluir query" });
                    ui.label(&query_caption);
                    ui.label("O arquivo será excluído permanentemente. Os dados do banco serão preservados.");
                    if let Some(error) = &state.error { ui.label(RichText::new(error).color(color(self.tokens.error))); }
                    ui.horizontal(|ui| {
                        apply = ui.add_enabled(!state.submitted, self.tokens.dialog_button("Excluir", true)).clicked();
                        close = ui.add_enabled(!state.submitted, self.tokens.dialog_button("Cancelar", false)).clicked();
                    });
                    close |= !state.submitted && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                });
            if apply {
                let state = self.query_library.delete_query.as_mut().unwrap();
                match self
                    .service
                    .dispatch(Command::RemoteDatabase(RemoteCommand::DeleteConsole(
                        state.path.clone(),
                    ))) {
                    Ok(()) => {
                        state.submitted = true;
                        state.error = None;
                    }
                    Err(error) => state.error = Some(error),
                }
            }
            if close {
                self.query_library.delete_query = None;
            }
        }
        if let Some(config) = self.query_library.delete.clone() {
            let mut close = false;
            let mut apply = false;
            egui::Modal::new(egui::Id::unique("database.delete.source"))
                .frame(egui::Frame::popup(&ctx.global_style()).inner_margin(16))
                .show(ctx, |ui| {
                    ui.set_width(400.);
                    self.tokens.form_style(ui);
                    ui.heading("Excluir conexão");
                    ui.label(&config.name);
                    ui.label("As queries salvas e os dados do banco serão preservados.");
                    ui.horizontal(|ui| {
                        apply = ui.add(self.tokens.dialog_button("Excluir", true)).clicked();
                        close = ui
                            .add(self.tokens.dialog_button("Cancelar", false))
                            .clicked();
                    });
                    close |= ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                });
            if apply {
                self.remote_send(RemoteCommand::DeleteRemembered(config.id));
                close = true;
            }
            if close {
                self.query_library.delete = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    fn settle(h: &mut Harness<'_, CodisseuApp>) {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            h.step();
            if !h.state().service.is_busy() {
                break;
            }
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        h.run();
    }
    fn harness() -> (tempfile::TempDir, Harness<'static, CodisseuApp>) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = AppService::new(dir.path().join("session.json"));
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while s.is_busy() {
            s.poll();
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        s.dispatch(Command::RemoteDatabase(RemoteCommand::Save(
            ConnectionConfig {
                id: "fixture".into(),
                name: "Fixture SQL".into(),
                save_credentials: false,
                ..Default::default()
            },
        )))
        .unwrap();
        while s.is_busy() {
            s.poll();
            std::thread::sleep(Duration::from_millis(1));
        }
        let h = Harness::builder()
            .with_size([1280., 800.])
            .with_step_dt(1. / 120.)
            .with_max_steps(60)
            .build_ui_state(
                |ui, app: &mut CodisseuApp| app.show(ui),
                CodisseuApp::new(s),
            );
        (dir, h)
    }
    #[test]
    fn database_files_open_project_paths_and_use_saved_templates_without_connecting() {
        use egui::accesskit::Role;
        let (folder, mut h) = harness();
        let project = folder.path().join("own-files");
        let scripts = project.join("scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        let project_sql = scripts.join("own-query.sql");
        std::fs::write(&project_sql, "SELECT 7;\n").unwrap();
        h.state_mut()
            .service
            .dispatch(Command::OpenWorkspace(project))
            .unwrap();
        settle(&mut h);
        h.get_by_role_and_label(Role::TreeItem, "own-files").click();
        settle(&mut h);
        h.get_by_role_and_label(Role::TreeItem, "scripts").click();
        settle(&mut h);
        h.get_by_role_and_label(Role::TreeItem, "own-query.sql")
            .click();
        h.run();
        h.key_press(Key::Enter);
        settle(&mut h);
        assert_eq!(
            h.state().service.active_document().unwrap().path,
            project_sql
        );

        h.get_by_label("Novo arquivo SQL").click();
        h.run();
        h.get_by_label("Novo template SQL").click();
        settle(&mut h);
        let template = h.state().service.active_document().unwrap().path.clone();
        assert_eq!(
            h.state().service.remote_db.database_files.get(&template),
            Some(&DatabaseFileKind::Template)
        );
        assert!(
            h.state()
                .service
                .remote_db
                .console_target(&template)
                .unwrap()
                .is_none()
        );
        h.get_by_role(Role::MultilineTextInput).click();
        h.run();
        h.event(egui::Event::Text("SELECT 42;".into()));
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::S);
        settle(&mut h);
        assert_eq!(std::fs::read_to_string(&template).unwrap(), "SELECT 42;");

        h.get_by_role_and_label(Role::TreeItem, "template-1.sql")
            .scroll_to_me();
        h.run();
        h.get_by_role_and_label(Role::TreeItem, "template-1.sql")
            .click_secondary();
        h.run();
        h.get_by_label("Usar template em novo scratch").click();
        settle(&mut h);
        let scratch = h.state().service.active_document().unwrap().path.clone();
        assert_eq!(
            h.state().service.remote_db.database_files.get(&scratch),
            Some(&DatabaseFileKind::Scratch)
        );
        assert_eq!(std::fs::read_to_string(&scratch).unwrap(), "SELECT 42;");
        assert!(h.state().service.remote_db.console_bindings.is_empty());
        assert!(h.state().service.remote_db.active.is_none());
        if let Some(output) = std::env::var_os("CODISSEU_DATABASE_FILES_RENDER") {
            h.render().unwrap().save(output).unwrap();
        }

        h.get_by_role_and_label(Role::TreeItem, "scratch-1.sql")
            .scroll_to_me();
        h.run();
        h.get_by_role_and_label(Role::TreeItem, "scratch-1.sql")
            .click_secondary();
        h.run();
        h.get_by_label("Renomear arquivo…").click();
        h.run();
        h.get_by_label("Nome do arquivo:").click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text("Pedidos".into()));
        h.run();
        h.get_by_label("Renomear").click();
        settle(&mut h);
        let renamed = h.state().service.active_document().unwrap().path.clone();
        assert_eq!(renamed.file_name().unwrap(), "Pedidos.sql");
        assert!(!scratch.exists());

        h.get_by_role_and_label(Role::TreeItem, "Pedidos.sql")
            .click_secondary();
        h.run();
        h.get_by_label("Excluir arquivo…").click();
        h.run();
        h.get_by_label("Excluir").click();
        settle(&mut h);
        assert!(!renamed.exists());
        assert_eq!(std::fs::read_to_string(&template).unwrap(), "SELECT 42;");
    }

    #[test]
    fn saved_query_catalog_rename_from_tab_and_delete_source_preserve_query() {
        let (_dir, mut h) = harness();
        settle(&mut h);
        h.get_by_role_and_label(egui::accesskit::Role::TreeItem, "Fixture SQL")
            .click_secondary();
        h.run();
        assert!(h.query_by_label("Excluir…").is_some());
        h.get_by_label("Nova query").click();
        settle(&mut h);
        assert!(h.state().service.remote_db.active.is_none());
        assert_eq!(
            h.state()
                .service
                .active_document()
                .unwrap()
                .path
                .file_name()
                .unwrap(),
            "query-1.sql"
        );
        h.get_by_role_and_label(egui::accesskit::Role::Button, "query-1 [Fixture SQL]")
            .click_secondary();
        h.run();
        h.get_by_label("Renomear query…").click();
        h.run();
        h.get_by_label("Nome da query:").click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Text("Pedidos".into()));
        h.run();
        if let Ok(out) = std::env::var("CODISSEU_QUERY_LIBRARY_RENDER") {
            std::fs::create_dir_all(&out).unwrap();
            h.render()
                .unwrap()
                .save(PathBuf::from(out).join("rename-query.png"))
                .unwrap();
        }
        h.get_by_label("Renomear").click();
        settle(&mut h);
        assert_eq!(
            h.state()
                .service
                .active_document()
                .unwrap()
                .path
                .file_name()
                .unwrap(),
            "Pedidos.sql"
        );
        if let Ok(out) = std::env::var("CODISSEU_QUERY_LIBRARY_RENDER") {
            std::fs::create_dir_all(&out).unwrap();
            h.render()
                .unwrap()
                .save(PathBuf::from(out).join("queries-library.png"))
                .unwrap();
        }
        h.get_by_label("Fechar Pedidos [Fixture SQL]").click();
        settle(&mut h);
        assert!(h.state().service.documents.is_empty());
        assert_eq!(h.get_all_by_label("Pedidos.sql [Fixture SQL]").count(), 1);
        h.get_by_label("Pedidos.sql [Fixture SQL]")
            .click_secondary();
        h.run();
        assert!(h.query_by_label("Renomear query…").is_some());
        h.get_by_label("Excluir query…").click();
        h.run();
        h.get_by_label("Cancelar").click();
        settle(&mut h);
        assert!(
            h.state()
                .service
                .remote_db
                .console_bindings
                .keys()
                .any(|p| p.file_name().unwrap() == "Pedidos.sql" && p.exists())
        );
        h.get_by_label("Pedidos.sql [Fixture SQL]")
            .click_secondary();
        h.run();
        h.get_by_label("Abrir query").click();
        settle(&mut h);
        assert_eq!(
            h.state().service.active_document().unwrap().text(),
            "SELECT 1;\n"
        );
        h.get_by_role_and_label(egui::accesskit::Role::TreeItem, "Fixture SQL")
            .click_secondary();
        h.run();
        h.get_by_label("Excluir…").click();
        h.run();
        if let Ok(out) = std::env::var("CODISSEU_QUERY_LIBRARY_RENDER") {
            h.render()
                .unwrap()
                .save(PathBuf::from(out).join("delete-source.png"))
                .unwrap();
        }
        h.get_by_label("Excluir").click();
        settle(&mut h);
        assert!(h.state().service.remote_db.profiles.is_empty());
        assert!(
            h.state()
                .service
                .remote_db
                .console_bindings
                .keys()
                .any(|p| p.file_name().unwrap() == "Pedidos.sql" && p.exists())
        );
        assert!(h.query_by_label("Database Consoles").is_some());
        assert!(
            h.state()
                .service
                .remote_db
                .console_bindings
                .values()
                .all(|id| id == "fixture")
        );
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            "Pedidos [Conexão removida · fixture]",
        )
        .click_secondary();
        h.run();
        assert!(h.query_by_label("Renomear query…").is_some());
        h.get_by_label("Excluir query…").click();
        h.run();
        if let Ok(out) = std::env::var("CODISSEU_QUERY_LIBRARY_RENDER") {
            h.render()
                .unwrap()
                .save(PathBuf::from(out).join("delete-query.png"))
                .unwrap();
        }
        let deleted_path = h.state().service.active_document().unwrap().path.clone();
        h.get_by_label("Excluir").click();
        settle(&mut h);
        assert!(!deleted_path.exists());
        assert!(h.state().service.documents.is_empty());
        assert!(h.state().service.remote_db.console_bindings.is_empty());
    }
    #[test]
    fn datasource_groups_tabs_and_menus_keep_identical_query_names_separate() {
        use codisseu_core::remote::Engine;
        let (_dir, mut h) = harness();
        settle(&mut h);
        let mut paths = std::collections::BTreeMap::new();
        for (id, name, engine) in [
            ("dev", "DEV", Engine::Mysql),
            ("qa", "QA", Engine::Mysql),
            ("prod", "PROD", Engine::Postgres),
            ("cache", "Cache", Engine::Redis),
        ] {
            h.state_mut()
                .service
                .dispatch(Command::RemoteDatabase(RemoteCommand::Save(
                    ConnectionConfig {
                        id: id.into(),
                        name: name.into(),
                        engine,
                        save_credentials: false,
                        ..Default::default()
                    },
                )))
                .unwrap();
            settle(&mut h);
            h.state_mut()
                .service
                .dispatch(Command::RemoteDatabase(RemoteCommand::CreateConsoleFor(
                    id.into(),
                )))
                .unwrap();
            settle(&mut h);
            paths.insert(
                id,
                h.state().service.active_document().unwrap().path.clone(),
            );
        }
        let tree = egui::accesskit::Role::TreeItem;
        for name in ["DEV", "QA", "PROD", "Cache"] {
            assert!(
                h.query_by_role_and_label(tree, &format!("Consoles de {name}"))
                    .is_some()
            );
        }
        for name in ["DEV", "QA", "PROD"] {
            assert!(
                h.query_by_role_and_label(tree, &format!("query-1.sql [{name}]"))
                    .is_some()
            );
        }
        assert!(
            h.query_by_role_and_label(tree, "query-1.txt [Cache]")
                .is_some()
        );
        assert!(h.state().service.remote_db.active.is_none());
        assert_eq!(
            paths
                .values()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            4
        );
        h.get_by_role_and_label(tree, "Consoles de QA").click();
        h.run();
        assert!(
            h.query_by_role_and_label(tree, "query-1.sql [QA]")
                .is_none()
        );
        assert!(
            h.query_by_role_and_label(tree, "query-1.sql [DEV]")
                .is_some()
        );
        h.get_by_role_and_label(tree, "Consoles de QA").click();
        h.run();
        h.get_by_role_and_label(tree, "query-1.sql [DEV]")
            .click_secondary();
        h.run();
        h.get_by_label("Abrir query").click();
        settle(&mut h);
        assert_eq!(
            h.state().service.active_document().unwrap().path,
            paths["dev"]
        );
        assert!(h.state().service.remote_db.active.is_none());
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::Button, "query-1 [DEV]")
                .is_some()
        );
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::Button, "query-1 [QA]")
                .is_some()
        );
        if let Ok(out) = std::env::var("CODISSEU_QUERY_LIBRARY_RENDER") {
            std::fs::create_dir_all(&out).unwrap();
            h.render()
                .unwrap()
                .save(PathBuf::from(out).join("datasource-groups.png"))
                .unwrap();
        }
        h.get_by_role_and_label(tree, "query-1.sql [QA]")
            .click_secondary();
        h.run();
        h.get_by_label("Excluir query…").click();
        h.run();
        assert!(h.get_all_by_label("query-1.sql [QA]").count() >= 1);
        h.get_by_label("Excluir").click();
        settle(&mut h);
        assert!(!paths["qa"].exists());
        assert!(paths["dev"].exists());
        assert!(paths["prod"].exists());
        assert!(paths["cache"].exists());
        // A profile label edit keeps file identity and updates every visible caption.
        h.state_mut()
            .service
            .dispatch(Command::RemoteDatabase(RemoteCommand::Save(
                ConnectionConfig {
                    id: "dev".into(),
                    name: "DEV novo".into(),
                    save_credentials: false,
                    ..Default::default()
                },
            )))
            .unwrap();
        settle(&mut h);
        assert_eq!(
            h.state().service.active_document().unwrap().path,
            paths["dev"]
        );
        assert!(
            h.query_by_role_and_label(tree, "query-1.sql [DEV novo]")
                .is_some()
        );
        assert!(
            h.query_by_role_and_label(egui::accesskit::Role::Button, "query-1 [DEV novo]")
                .is_some()
        );
    }
    #[test]
    fn active_datasource_tab_is_revealed_when_long_source_names_overflow_the_strip() {
        let (_dir, mut h) = harness();
        settle(&mut h);
        let mut first = None;
        for name in [
            "ExampleGroup QA",
            "ExampleGroup PROD",
            "Cache Redis",
            "ExampleGroup DEV",
        ] {
            h.state_mut()
                .service
                .dispatch(Command::RemoteDatabase(RemoteCommand::Save(
                    ConnectionConfig {
                        id: name.into(),
                        name: name.into(),
                        save_credentials: false,
                        ..Default::default()
                    },
                )))
                .unwrap();
            settle(&mut h);
            h.state_mut()
                .service
                .dispatch(Command::RemoteDatabase(RemoteCommand::CreateConsoleFor(
                    name.into(),
                )))
                .unwrap();
            settle(&mut h);
            first.get_or_insert(h.state().service.active_document().unwrap().id);
        }
        let button = egui::accesskit::Role::Button;
        let end = h.get_by_label("Mais ações do grupo").rect().left();
        let active = h
            .get_by_role_and_label(button, "query-1 [ExampleGroup DEV]")
            .rect();
        assert!(
            active.left() > 200. && active.right() <= end + 1.,
            "active query hidden: {active:?} / {end}"
        );
        let view = h.state().service.active_view().unwrap();
        h.state_mut()
            .service
            .dispatch(Command::ActivateTab {
                view,
                id: first.unwrap(),
            })
            .unwrap();
        settle(&mut h);
        let active = h
            .get_by_role_and_label(button, "query-1 [ExampleGroup QA]")
            .rect();
        assert!(
            active.left() > 200. && active.right() <= end + 1.,
            "first query hidden: {active:?}"
        );
    }
    #[test]
    fn connecting_metadata_is_icon_only_and_services_output_is_explicit() {
        let (_dir, mut h) = harness();
        settle(&mut h);
        // Presentation state only, no claim of a SQL server connection.
        let app = h.state_mut();
        app.service.remote_db.active = Some(ConnectionConfig {
            id: "fixture".into(),
            name: "Fixture SQL".into(),
            ..Default::default()
        });
        app.service.remote_db.namespaces_loaded = true;
        app.database_ui.remote_results = true;
        app.show_activity = true;
        app.tool_tab = ToolTab::Results;
        h.run();
        assert!(
            h.query_by_label("Carregue os schemas para navegar.")
                .is_none()
        );
        assert!(h.query_by_label("Operação em andamento…").is_none());
        assert!(!h.state().database_ui.output);
        assert!(h.query_by_label("All databases").is_none());
        h.state_mut().service.remote_db.error = Some("Erro remoto de teste".into());
        h.run();
        assert!(h.get_all_by_label("Erro remoto de teste").count() >= 1);
        h.state_mut().database_ui.remote_results = false;
        h.state_mut().service.db.last_error = Some("Erro SQLite de teste".into());
        h.run();
        assert!(h.query_by_label("Erro SQLite de teste").is_some());
    }
}
