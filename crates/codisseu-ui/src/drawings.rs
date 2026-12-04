//! Native drawing presentation over the common JSON document service.
use super::*;
use codisseu_core::{DocumentId, ViewId, drawings::is_drawing};
use codisseu_draw::Scene;
use egui::AtomExt;

#[derive(Default)]
pub(super) struct DrawingsUi {
    pub open: bool,
    new_drawing: Option<NewDrawing>,
    exit_requested: bool,
    exit_dispatching: bool,
    project: Option<PathBuf>,
    commands: std::collections::BTreeMap<(ViewId, DocumentId), Vec<&'static str>>,
    entries: std::collections::BTreeMap<(ViewId, DocumentId), DrawingView>,
}
struct NewDrawing {
    path: String,
    root: PathBuf,
    focus: bool,
    pending: bool,
    error: Option<String>,
}

impl DrawingsUi {
    pub(super) fn is_naming(&self) -> bool {
        self.new_drawing.is_some()
    }
}

struct DrawingView {
    version: u64,
    scene: Result<Scene, String>,
    source: bool,
    canvas: crate::drawing_canvas::DrawingCanvasUi,
}

impl CodisseuApp {
    pub(super) fn drawings_queue(
        &mut self,
        view: ViewId,
        id: DocumentId,
        commands: Vec<&'static str>,
    ) {
        if self
            .service
            .documents
            .iter()
            .any(|doc| doc.id == id && is_drawing(&doc.path))
        {
            self.drawings_ui
                .commands
                .entry((view, id))
                .or_default()
                .extend(commands);
        }
    }
    pub(super) fn drawings_defer_exit(&mut self) -> bool {
        if self.drawings_ui.exit_dispatching {
            return false;
        }
        let Some(view) = self.service.active_view() else {
            return false;
        };
        if self.api_ui.active_in_view(view)
            || self.browser_ui.active_in_view(view)
            || self.jira_active_in_view(view)
        {
            return false;
        }
        if self
            .service
            .view_document(view)
            .is_some_and(|doc| is_drawing(&doc.path))
        {
            self.drawings_ui.exit_requested = true;
            true
        } else {
            false
        }
    }
    /// Finish accepted intents even if a tab switch keeps their canvas out of this frame.
    pub(super) fn drawings_flush_commands(&mut self, ctx: &egui::Context) {
        for ((view, id), commands) in std::mem::take(&mut self.drawings_ui.commands) {
            if !self.service.documents.iter().any(|doc| doc.id == id) {
                continue;
            }
            for command in commands {
                match command {
                    "save" => self.send(Command::Save { id }),
                    "undo" => self.send(Command::Undo { id }),
                    "redo" => self.send(Command::Redo { id }),
                    "close" => {
                        if self
                            .service
                            .view(view)
                            .is_some_and(|v| v.tabs().contains(&id))
                        {
                            self.request_close_tab(view, id);
                        }
                        break;
                    }
                    _ => {}
                }
            }
            ctx.request_repaint();
        }
        if std::mem::take(&mut self.drawings_ui.exit_requested) {
            self.drawings_ui.exit_dispatching = true;
            self.request_exit();
            self.drawings_ui.exit_dispatching = false;
            ctx.request_repaint();
        }
    }
    pub(super) fn drawings_tick(&mut self, ctx: &egui::Context) {
        if self.drawings_ui.project != self.service.workspace_path().map(PathBuf::from) {
            self.drawings_ui.project = self.service.workspace_path().map(PathBuf::from);
            self.drawings_ui.new_drawing = None;
            self.drawings_ui.entries.clear();
            self.drawings_ui.commands.clear();
        }
        if self.service.drawings.is_scanning() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
    pub(super) fn drawings_panel(&mut self, ui: &mut egui::Ui) {
        let has_project = self.service.workspace_path().is_some();
        let busy = self.service.drawings.is_busy();
        let can_create = !busy && !self.service.drawings.roots().is_empty();
        let mut create = false;
        components::header(ui, self.tokens.tool_header_height, |ui| {
            ui.add_space(12.);
            ui.strong("Desenhos");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.add_space(8.);
                let more = ui
                    .add_enabled_ui(has_project, |ui| {
                        components::icon_button(
                            ui,
                            Icon::MoreDots,
                            "Mais ações de desenhos",
                            false,
                            26.,
                        )
                    })
                    .inner;
                create = ui
                    .add_enabled_ui(can_create, |ui| {
                        components::icon_button(ui, Icon::Add, "Novo desenho", false, 26.)
                    })
                    .inner
                    .clicked();
                egui::Popup::menu(&more).show(|ui| {
                    self.tokens.menu_style(ui.style_mut(), false);
                    if ui
                        .add_enabled(can_create, egui::Button::new("Novo desenho com nome…"))
                        .clicked()
                        && let Some(root) = self.service.drawings.roots().first()
                    {
                        self.drawings_ui.new_drawing = Some(NewDrawing {
                            path: String::new(),
                            root: root.clone(),
                            focus: true,
                            pending: false,
                            error: None,
                        });
                        ui.close();
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("Atualizar desenhos"))
                        .clicked()
                    {
                        if let Err(error) = self.service.drawings.refresh() {
                            self.service.drawings.error = Some(error);
                        }
                        ui.close();
                    }
                });
            });
        });

        let catalog = &self.service.drawings;
        let paths = catalog.available_paths();
        let active_view = self.service.active_view().unwrap_or(0);
        let active = self.service.active_document().filter(|_| {
            !self.api_ui.active_in_view(active_view)
                && !self.browser_ui.active_in_view(active_view)
                && !self.jira_active_in_view(active_view)
        });
        let mut open = None;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 8))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                if let Some(error) = &catalog.error {
                    ui.add_space(4.);
                    ui.colored_label(color(self.tokens.error), error);
                    ui.add_space(4.);
                }
                if catalog.scan_incomplete() {
                    ui.weak("A busca por desenhos foi parcial.");
                }
                if paths.is_empty() {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            if !has_project {
                                ui.weak("Abra uma pasta ou workspace para criar desenhos.");
                            } else if catalog.is_scanning() || busy {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.weak("Carregando desenhos…");
                                });
                            } else if catalog.roots().is_empty() {
                                ui.weak("Este workspace não tem pastas disponíveis.");
                            } else {
                                ui.weak("Nenhum desenho neste projeto");
                                ui.add_space(6.);
                                let response = ui.add_enabled(
                                    can_create,
                                    self.tokens.dialog_button("Novo desenho", true),
                                );
                                response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::accesskit::Role::Button,
                                        response.enabled(),
                                        "Criar primeiro desenho",
                                    )
                                });
                                create |= response.clicked();
                            }
                        });
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt("drawings.catalog")
                    .auto_shrink([false, false])
                    .codisseu()
                    .show_rows(ui, self.tokens.control_height, paths.len(), |ui, rows| {
                        for path in &paths[rows] {
                            let label = self.drawing_path_label(path);
                            let filename = path.file_name().unwrap_or_default();
                            let name = if path.extension().is_some_and(|extension| {
                                extension.eq_ignore_ascii_case("excalidraw")
                            }) {
                                path.file_stem().unwrap_or(filename)
                            } else {
                                filename
                            }
                            .to_string_lossy();
                            let folder = std::path::Path::new(&label)
                                .parent()
                                .filter(|parent| *parent != std::path::Path::new("drawings"))
                                .map_or_else(
                                    std::borrow::Cow::default,
                                    std::path::Path::to_string_lossy,
                                );
                            let selected = active.is_some_and(|doc| doc.path == *path);
                            let clicked = ui
                                .push_id(path, |ui| {
                                    let width = ui.available_width();
                                    let icon =
                                        egui::Atom::paint(egui::Vec2::splat(16.), |ui, args| {
                                            components::paint_icon(
                                                ui,
                                                args.rect,
                                                Icon::Drawing,
                                                ui.visuals().text_color(),
                                            );
                                        });
                                    let response = ui.add_sized(
                                        [width, self.tokens.control_height],
                                        egui::Button::selectable(
                                            selected,
                                            (
                                                icon,
                                                name.as_ref(),
                                                RichText::new(folder.as_ref())
                                                    .weak()
                                                    .small()
                                                    .atom_max_width(width / 4.),
                                                egui::Atom::grow(),
                                            ),
                                        )
                                        .gap(8.)
                                        .truncate(),
                                    );
                                    response.widget_info(|| {
                                        egui::WidgetInfo::selected(
                                            egui::accesskit::Role::Button,
                                            response.enabled(),
                                            selected,
                                            format!("Abrir desenho {label}"),
                                        )
                                    });
                                    response.on_hover_text(path.display().to_string()).clicked()
                                })
                                .inner;
                            if clicked {
                                open = Some(path.clone());
                            }
                        }
                    });
            });
        if create && let Err(error) = self.service.drawings.create_default(None) {
            self.service.drawings.error = Some(error);
        }
        if let Some(path) = open {
            self.jira_deactivate_view(active_view);
            self.browser_ui.deactivate(active_view);
            self.api_ui.active = None;
            self.send(Command::OpenFile(path));
            self.focus_editor = true;
        }
    }

    fn drawing_path_label(&self, path: &std::path::Path) -> String {
        let roots = self.service.drawings.roots();
        let Some((root, relative)) = roots
            .iter()
            .filter_map(|root| {
                path.strip_prefix(root)
                    .ok()
                    .map(|relative| (root, relative))
            })
            .max_by_key(|(root, _)| root.as_os_str().len())
        else {
            return path.display().to_string();
        };
        if roots.len() == 1 {
            return relative.display().to_string();
        }
        let folder = self
            .service
            .workspace_folder_name(root)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                root.file_name()
                    .unwrap_or(root.as_os_str())
                    .to_string_lossy()
                    .into()
            });
        format!("{folder}/{}", relative.display())
    }

    pub(super) fn drawings_name_dialog(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.drawings_ui.new_drawing else {
            return;
        };
        let roots = self.service.drawings.roots();
        let busy = self.service.drawings.is_busy();
        if form.pending && !busy {
            form.pending = false;
            if let Some(error) = &self.service.drawings.error {
                form.error = Some(error.clone());
                form.focus = true;
            } else {
                self.drawings_ui.new_drawing = None;
                return;
            }
        }
        let mut submit = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("drawings.new"))
            .frame(self.tokens.dialog_frame(ctx))
            .show(ctx, |ui| {
                self.tokens.dialog_header(ui, ctx, 360., "Novo desenho");
                if form.pending {
                    ui.disable();
                }
                if roots.len() > 1 {
                    let label = ui.label("Pasta do workspace");
                    egui::ComboBox::from_id_salt("drawings.destination")
                        .width(ui.available_width())
                        .selected_text(form.root.display().to_string())
                        .show_ui(ui, |ui| {
                            for root in roots {
                                ui.selectable_value(
                                    &mut form.root,
                                    root.clone(),
                                    root.display().to_string(),
                                );
                            }
                        })
                        .response
                        .labelled_by(label.id);
                }
                ui.label("Nome ou caminho relativo");
                let field = ui.add(
                    egui::TextEdit::singleline(&mut form.path)
                        .hint_text("arquitetura ou docs/fluxo.excalidraw")
                        .desired_width(f32::INFINITY)
                        .min_size(egui::vec2(0., self.tokens.control_height)),
                );
                field.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::TextInput,
                        true,
                        "Caminho do novo desenho",
                    )
                });
                if std::mem::take(&mut form.focus) {
                    field.request_focus();
                }
                if let Some(error) = &form.error {
                    ui.colored_label(color(self.tokens.error), error);
                }
                let can_submit = !busy && !form.path.trim().is_empty();
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(8.);
                self.tokens.dialog_footer(ui, |ui| {
                    submit = ui
                        .add_enabled(can_submit, self.tokens.dialog_button("Criar desenho", true))
                        .clicked()
                        || (enter && can_submit);
                    cancel = ui
                        .add(self.tokens.dialog_button("Cancelar", false))
                        .clicked();
                });
            });
        if submit {
            match self
                .service
                .drawings
                .create_in(Some(form.root.clone()), form.path.trim().into())
            {
                Ok(()) => {
                    form.pending = true;
                    form.error = None;
                }
                Err(error) => form.error = Some(error),
            }
        } else if !form.pending && (cancel || modal.should_close()) {
            self.drawings_ui.new_drawing = None;
        }
    }

    pub(super) fn drawing_editor(&mut self, ui: &mut egui::Ui, view: ViewId) {
        self.drawings_ui.entries.retain(|(owner, id), _| {
            self.service
                .view(*owner)
                .is_some_and(|v| v.tabs().contains(id))
        });
        let Some(doc) = self.service.view_document(view) else {
            return;
        };
        let id = doc.id;
        let version = doc.version;
        let read_only = doc.is_read_only();
        let key = (view, id);
        let mut entry = self
            .drawings_ui
            .entries
            .remove(&key)
            .unwrap_or_else(|| DrawingView {
                version,
                scene: parse_scene(doc.text()),
                source: false,
                canvas: Default::default(),
            });
        if entry.version != version {
            entry.canvas.cancel_interaction();
            entry.scene = parse_scene(doc.text());
            entry.version = version;
        }
        let mut commands = self.drawings_ui.commands.remove(&key).unwrap_or_default();
        if commands.contains(&"save") {
            entry.canvas.request_save();
        }
        let old_source = entry.source;
        let mut save = false;
        let mut copy_svg = false;
        if entry.source || entry.scene.is_err() {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Excalidraw");
                        ui.selectable_value(&mut entry.source, false, "Desenho");
                        ui.selectable_value(&mut entry.source, true, "Código JSON");
                        save = ui
                            .add_enabled(!read_only, egui::Button::new("Salvar desenho"))
                            .clicked();
                        copy_svg = ui.button("Copiar SVG").clicked();
                    });
                });
        }
        if old_source != entry.source {
            entry.canvas.cancel_interaction();
            if let Some(doc) = self.service.view_document(view) {
                entry.scene = parse_scene(doc.text());
                entry.version = doc.version;
            }
        }
        if entry.source {
            self.editor(ui, view);
        } else {
            self.editor_bridge.regions.remove(&view);
            self.focus_editor = false;
            match &mut entry.scene {
                Ok(scene) => {
                    let result = ui
                        .push_id(("codisseu.drawing", view, id), |ui| {
                            ui.add_enabled_ui(!read_only, |ui| entry.canvas.show(ui, scene))
                                .inner
                        })
                        .inner;
                    if result.changed {
                        match scene.to_json() {
                            Ok(text) => {
                                self.send(Command::EndEditGroup { id });
                                let commit = self.service.dispatch(Command::Edit {
                                    id,
                                    expected_version: version,
                                    text,
                                });
                                self.send(Command::EndEditGroup { id });
                                if let Err(error) = commit {
                                    self.service.last_error = Some(error);
                                    entry.version = u64::MAX;
                                } else if let Some(doc) = self.service.view_document(view) {
                                    entry.version = doc.version;
                                }
                            }
                            Err(error) => {
                                self.service.last_error = Some(error);
                                entry.version = u64::MAX;
                            }
                        }
                    }
                    if result.undo {
                        commands.push("undo");
                    }
                    if result.redo {
                        commands.push("redo");
                    }
                    save |= result.save;
                    copy_svg |= result.copy_svg;
                    if result.source {
                        entry.canvas.cancel_interaction();
                        entry.source = true;
                        self.focus_editor = true;
                    }
                }
                Err(error) => {
                    egui::Frame::new().inner_margin(16.).show(ui, |ui| {
                        ui.colored_label(color(self.tokens.error), format!("Não foi possível abrir o desenho: {error}"));
                        ui.label("Use Código JSON para corrigir o arquivo. O conteúdo original foi preservado.");
                    });
                }
            }
        }
        if copy_svg {
            match entry
                .scene
                .as_ref()
                .map_err(Clone::clone)
                .and_then(Scene::export_svg)
            {
                Ok(svg) => {
                    ui.ctx().copy_text(svg);
                    self.service.status = "SVG copiado".into();
                }
                Err(error) => self.service.last_error = Some(error),
            }
        }
        if save && !commands.contains(&"save") {
            commands.push("save");
        }
        self.drawings_ui.entries.insert(key, entry);
        for command in commands {
            match command {
                "undo" => self.send(Command::Undo { id }),
                "redo" => self.send(Command::Redo { id }),
                "save" => self.send(Command::Save { id }),
                "close" => {
                    self.request_close_tab(view, id);
                    break;
                }
                _ => {}
            }
        }
    }

    pub(super) fn drawings_shortcuts(&mut self, ctx: &egui::Context) -> bool {
        let Some(view) = self.service.active_view() else {
            return false;
        };
        if self.api_ui.active_in_view(view)
            || self.browser_ui.active_in_view(view)
            || self.jira_active_in_view(view)
        {
            return false;
        }
        let Some(doc) = self
            .service
            .view_document(view)
            .filter(|d| is_drawing(&d.path))
        else {
            return false;
        };
        let id = doc.id;
        if self
            .drawings_ui
            .entries
            .get(&(view, id))
            .is_some_and(|entry| entry.source)
        {
            return false;
        }
        let text = text_field_focused(ctx);
        let commands = ctx.input_mut(|input| {
            let mut commands = Vec::new();
            input.events.retain(|event| {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let action = if *key == Key::S && modifiers.matches_exact(Modifiers::COMMAND) {
                    Some("save")
                } else if *key == Key::W && modifiers.matches_exact(Modifiers::COMMAND) {
                    Some("close")
                } else if !text
                    && ((*key == Key::Z
                        && modifiers.matches_exact(Modifiers::COMMAND.plus(Modifiers::SHIFT)))
                        || (*key == Key::Y && modifiers.matches_exact(Modifiers::COMMAND)))
                {
                    Some("redo")
                } else if !text && *key == Key::Z && modifiers.matches_exact(Modifiers::COMMAND) {
                    Some("undo")
                } else {
                    None
                };
                if let Some(action) = action {
                    commands.push(action);
                    false
                } else {
                    true
                }
            });
            commands
        });
        if commands.is_empty() {
            false
        } else {
            self.drawings_queue(view, id, commands);
            true
        }
    }
}
fn parse_scene(text: &str) -> Result<Scene, String> {
    if text.trim().is_empty() {
        Ok(Scene::default())
    } else {
        Scene::from_json(text)
    }
}
