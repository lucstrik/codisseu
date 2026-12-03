//! On-demand schema and server metadata in the Database Explorer.
use super::*;
use components::TreeObjectRow;
use remote::{CatalogPlacement, CatalogRequest};

fn filter_id(source: &str, key: &CatalogKey) -> egui::Id {
    egui::Id::unique(("codisseu.catalog_filter", source, key))
}

fn expansion(ui: &mut egui::Ui, row: &egui::Response, open: bool) -> bool {
    if row.clicked() {
        row.request_focus();
    }
    if row.has_focus() {
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowRight)) {
            return true;
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
            return false;
        }
    }
    open ^ row.clicked()
}

impl CodisseuApp {
    pub(crate) fn catalog_filter_focused(&self, ctx: &egui::Context) -> bool {
        let Some(source) = &self.service.remote_db.active else {
            return false;
        };
        ctx.memory(|memory| {
            self.database_ui
                .catalog_filters
                .keys()
                .any(|key| memory.has_focus(filter_id(&source.id, key)))
        })
    }

    pub(super) fn sql_catalog_tree(&mut self, ui: &mut egui::Ui, source: &ConnectionConfig) {
        let groups = CatalogGroup::for_engine(source.engine);
        for namespace in self.service.remote_db.namespaces.clone() {
            let open = self.database_ui.expanded_namespaces.contains(&namespace);
            let row = self.explorer_row(
                ui,
                egui::Id::unique(("db.namespace", &source.id, &namespace)),
                TreeObjectRow {
                    name: &namespace,
                    detail: "",
                    description: "Schema ou database da sessão ativa",
                    depth: 1,
                    expanded: Some(open),
                    selected: false,
                    icon: Icon::Schema,
                },
            );
            if expansion(ui, &row, open) {
                self.database_ui
                    .expanded_namespaces
                    .insert(namespace.clone());
                for &group in groups
                    .iter()
                    .filter(|g| g.placement() == CatalogPlacement::Namespace)
                {
                    self.explorer_group(ui, &source.id, &namespace, group);
                }
            } else {
                self.database_ui.expanded_namespaces.remove(&namespace);
            }
        }
        for (placement, label, icon) in [
            (
                CatalogPlacement::ServerObjects,
                "Objetos do servidor",
                Icon::Database,
            ),
            (CatalogPlacement::VirtualViews, "Views virtuais", Icon::View),
        ] {
            if !groups.iter().any(|group| group.placement() == placement) {
                continue;
            }
            let open = if placement == CatalogPlacement::ServerObjects {
                self.database_ui.server_objects_open
            } else {
                self.database_ui.virtual_views_open
            };
            let row = self.explorer_row(
                ui,
                egui::Id::unique(("db.catalog-section", &source.id, label)),
                TreeObjectRow {
                    name: label,
                    detail: "",
                    description: "Metadados consultados somente ao abrir um grupo",
                    depth: 1,
                    expanded: Some(open),
                    selected: false,
                    icon,
                },
            );
            let open = expansion(ui, &row, open);
            if placement == CatalogPlacement::ServerObjects {
                self.database_ui.server_objects_open = open;
            } else {
                self.database_ui.virtual_views_open = open;
            }
            if open {
                for &group in groups.iter().filter(|group| group.placement() == placement) {
                    self.explorer_group(ui, &source.id, "", group);
                }
            }
        }
    }

    pub(super) fn mongo_catalog_tree(&mut self, ui: &mut egui::Ui, source: &ConnectionConfig) {
        let namespace = source.database.as_str();
        let id = egui::Id::unique(("db.mongo", &source.id, namespace));
        let open = self.database_ui.expanded_namespaces.contains(namespace);
        let row = self.explorer_row(
            ui,
            id,
            TreeObjectRow {
                name: namespace,
                detail: "",
                description: "Database MongoDB configurado nesta conexão",
                depth: 1,
                expanded: Some(open),
                selected: false,
                icon: Icon::Schema,
            },
        );
        if !expansion(ui, &row, open) {
            if open {
                self.database_ui.expanded_namespaces.remove(namespace);
            }
            return;
        }
        self.database_ui
            .expanded_namespaces
            .insert(namespace.to_owned());
        let objects = self.service.remote_db.objects.clone();
        if objects.is_empty() {
            ui.indent(id.with("load"), |ui| {
                if ui
                    .add_enabled(
                        !self.service.remote_db.is_busy(),
                        egui::Button::new("Listar coleções e views"),
                    )
                    .clicked()
                {
                    self.refresh_remote_catalog();
                }
            });
            return;
        }
        for (label, view, group) in [
            ("Collections", false, CatalogGroup::Tables),
            ("Views", true, CatalogGroup::Views),
        ] {
            let matches = |object: &&remote::DbObject| (object.kind == "view") == view;
            let count = objects.iter().filter(matches).count();
            if count == 0 {
                continue;
            }
            let key = (namespace.to_owned(), group);
            let open = self.database_ui.expanded_groups.contains(&key);
            let group_id = id.with(label);
            let row = self.explorer_row(
                ui,
                group_id,
                TreeObjectRow {
                    name: label,
                    detail: &count.to_string(),
                    description: "Objetos introspectados no database selecionado",
                    depth: 2,
                    expanded: Some(open),
                    selected: false,
                    icon: Icon::Folder,
                },
            );
            if !expansion(ui, &row, open) {
                if open {
                    self.database_ui.expanded_groups.remove(&key);
                }
                continue;
            }
            self.database_ui.expanded_groups.insert(key);
            for object in objects.iter().filter(matches) {
                let item = group_id.with(&object.name);
                let row = self.explorer_row(
                    ui,
                    item,
                    TreeObjectRow {
                        name: &object.name,
                        detail: if object.kind == "timeseries" {
                            "time series"
                        } else {
                            ""
                        },
                        description: "Duplo clique abre documentos somente leitura",
                        depth: 3,
                        expanded: None,
                        selected: self.database_ui.selected_catalog_row == Some(item),
                        icon: if view { Icon::View } else { Icon::Table },
                    },
                );
                if row.clicked() {
                    row.request_focus();
                    self.database_ui.selected_catalog_row = Some(item);
                }
                if row.double_clicked() && !self.service.remote_db.is_busy() {
                    let query = serde_json::json!({
                        "database": namespace,
                        "collection": object.name,
                    })
                    .to_string();
                    match self.dispatch_remote(RemoteCommand::Execute(query)) {
                        Ok(()) => {
                            self.database_ui.remote_results = true;
                            self.database_ui.table = None;
                            self.database_ui.pending_result_source = Some(None);
                            self.database_ui.pending_sql = None;
                            self.show_activity = true;
                            self.tool_tab = ToolTab::Results;
                        }
                        Err(error) => self.service.remote_db.error = Some(error),
                    }
                }
            }
        }
    }

    fn explorer_row(
        &self,
        ui: &mut egui::Ui,
        id: egui::Id,
        row: TreeObjectRow<'_>,
    ) -> egui::Response {
        components::database_object_row(
            ui,
            id,
            row,
            color(self.tokens.database_grid_foreground),
            color(self.tokens.database_completion_key),
        )
    }

    fn explorer_group(
        &mut self,
        ui: &mut egui::Ui,
        source: &str,
        namespace: &str,
        group: CatalogGroup,
    ) {
        let key = (namespace.to_owned(), group);
        let open = self.database_ui.expanded_groups.contains(&key);
        let label = group.label();
        let detail = self
            .service
            .remote_db
            .explorer_catalog
            .get(&key)
            .map(|page| {
                let suffix = if page.next.is_some() { "+" } else { "" };
                format!("{}{}", page.objects.len(), suffix)
            })
            .unwrap_or_default();
        let id = egui::Id::unique(("db.catalog-group", source, &key));
        let description = if namespace.is_empty() {
            format!("{label} da sessão ativa")
        } else {
            format!("{label} de {namespace}")
        };
        let row = self.explorer_row(
            ui,
            id,
            TreeObjectRow {
                name: label,
                detail: &detail,
                description: &description,
                depth: 2,
                expanded: Some(open),
                selected: false,
                icon: Icon::Folder,
            },
        );
        if !expansion(ui, &row, open) {
            if open {
                self.database_ui.expanded_groups.remove(&key);
                self.database_ui.requested_groups.remove(&key);
            }
            return;
        }
        self.database_ui.expanded_groups.insert(key.clone());
        let page = self.service.remote_db.explorer_catalog.get(&key).cloned();
        let mut filter = self
            .database_ui
            .catalog_filters
            .get(&key)
            .cloned()
            .or_else(|| page.as_ref().map(|page| page.request.prefix.clone()))
            .unwrap_or_default();
        let busy = self.service.remote_db.is_busy();
        let mut request = None;
        ui.push_id(id, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(44.);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut filter)
                        .id(filter_id(source, &key))
                        .char_limit(256)
                        .hint_text("Filtrar por nome…")
                        .margin(egui::vec2(6., 4.))
                        .desired_width((ui.available_width() - 38.).max(40.)),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::TextInput,
                        true,
                        format!("Filtrar {description}"),
                    )
                });
                let enter = (response.has_focus() || response.lost_focus())
                    && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
                if db_icon(
                    ui,
                    Icon::Search,
                    &format!("Aplicar filtro · {description}"),
                    !busy,
                )
                .clicked()
                    || (enter && !busy)
                {
                    request = Some(CatalogRequest {
                        namespace: namespace.to_owned(),
                        prefix: filter.clone(),
                        ..Default::default()
                    });
                }
            });
        });
        self.database_ui
            .catalog_filters
            .insert(key.clone(), filter.clone());
        if let Some(page) = page {
            if page.previous.is_some()
                || page.next.is_some()
                || page.request.after.is_some()
                || page.request.before.is_some()
            {
                ui.push_id(id.with("pages"), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(44.);
                        for (icon, action, cursor, before) in [
                            (Icon::Previous, "Página anterior", &page.previous, true),
                            (Icon::Next, "Próxima página", &page.next, false),
                        ] {
                            if db_icon(
                                ui,
                                icon,
                                &format!("{action} · {description}"),
                                !busy && cursor.is_some(),
                            )
                            .clicked()
                            {
                                request = Some(CatalogRequest {
                                    namespace: namespace.to_owned(),
                                    prefix: page.request.prefix.clone(),
                                    before: if before { cursor.clone() } else { None },
                                    after: if before { None } else { cursor.clone() },
                                });
                            }
                        }
                        if db_icon(
                            ui,
                            Icon::FirstPage,
                            &format!("Primeira página · {description}"),
                            !busy
                                && (page.request.after.is_some() || page.request.before.is_some()),
                        )
                        .clicked()
                        {
                            request = Some(CatalogRequest {
                                namespace: namespace.to_owned(),
                                prefix: page.request.prefix.clone(),
                                ..Default::default()
                            });
                        }
                    })
                });
            }
            if page.objects.is_empty() {
                ui.indent(id.with("empty"), |ui| {
                    ui.weak("Nenhum objeto encontrado");
                });
            }
            for object in page.objects {
                if group.opens_relation() {
                    self.explorer_relation(ui, id, object, group);
                } else {
                    let item_id = id.with(&object.name);
                    let response = self
                        .explorer_row(
                            ui,
                            item_id,
                            TreeObjectRow {
                                name: &object.name,
                                detail: &object.kind,
                                description: &object.kind,
                                depth: 3,
                                expanded: None,
                                selected: self.database_ui.selected_catalog_row == Some(item_id),
                                icon: Icon::Code,
                            },
                        )
                        .on_hover_text(object.kind);
                    if response.clicked() {
                        self.database_ui.selected_catalog_row = Some(item_id);
                        response.request_focus();
                    }
                }
            }
        } else if !busy && !self.database_ui.requested_groups.contains(&key) {
            request.get_or_insert_with(|| CatalogRequest {
                namespace: namespace.to_owned(),
                prefix: filter.clone(),
                ..Default::default()
            });
        } else {
            ui.indent(id.with("status"), |ui| {
                if busy {
                    ui.weak("Catálogo em carregamento…");
                } else if ui.button("Tentar carregar novamente").clicked() {
                    request = Some(CatalogRequest {
                        namespace: namespace.to_owned(),
                        prefix: filter,
                        ..Default::default()
                    });
                }
            });
        }
        if let Some(request) = request
            && !self.service.remote_db.is_busy()
        {
            self.database_ui.requested_groups.insert(key);
            self.remote_send(RemoteCommand::ExplorerCatalog { group, request });
        }
    }

    fn explorer_relation(
        &mut self,
        ui: &mut egui::Ui,
        parent: egui::Id,
        object: remote::DbObject,
        group: CatalogGroup,
    ) {
        let key = (object.namespace.clone(), object.name.clone());
        let table = TableRef {
            namespace: object.namespace,
            name: object.name,
        };
        let open = self.database_ui.expanded_tables.contains(&key);
        let id = parent.with(("relation", &table.name));
        let response = self.explorer_row(
            ui,
            id,
            TreeObjectRow {
                name: &table.name,
                detail: "",
                description: "Seta direita abre colunas. Duplo clique abre dados.",
                depth: 3,
                expanded: Some(open),
                selected: self.database_ui.selected_catalog_row == Some(id)
                    || self.database_ui.table.as_ref() == Some(&table),
                icon: if group == CatalogGroup::Views {
                    Icon::View
                } else {
                    Icon::Table
                },
            },
        );
        if response.clicked() {
            response.request_focus();
            self.database_ui.selected_catalog_row = Some(id);
        }
        let busy = self.service.remote_db.is_busy();
        let mut load = response.double_clicked();
        response.context_menu(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new("Abrir dados"))
                .clicked()
            {
                load = true;
                ui.close();
            }
        });
        if load && !busy {
            self.database_ui.remote_results = true;
            self.show_activity = true;
            self.tool_tab = ToolTab::Results;
            self.remote_send(RemoteCommand::LoadTable(table.clone()));
        } else {
            let open_key = response.has_focus()
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowRight));
            let close_key = response.has_focus()
                && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowLeft));
            let arrow_clicked = response.clicked()
                && response
                    .interact_pointer_pos()
                    .is_some_and(|position| position.x < response.rect.left() + 76.);
            if open_key || (arrow_clicked && !open) {
                self.database_ui.expanded_tables.insert(key.clone());
            } else if close_key || arrow_clicked {
                self.database_ui.expanded_tables.remove(&key);
                self.database_ui.requested_tables.remove(&key);
            }
        }
        if !self.database_ui.expanded_tables.contains(&key) {
            return;
        }
        if let Some(columns) = self.service.remote_db.table_columns.get(&key) {
            for column in columns {
                self.explorer_row(
                    ui,
                    id.with(("column", &column.name)),
                    TreeObjectRow {
                        name: &column.name,
                        detail: &column.data_type,
                        description: if column.primary_key {
                            "Coluna · chave primária"
                        } else {
                            "Coluna"
                        },
                        depth: 4,
                        expanded: None,
                        selected: false,
                        icon: if column.primary_key {
                            Icon::PrimaryKey
                        } else {
                            Icon::Column
                        },
                    },
                );
            }
        } else if !self.service.remote_db.is_busy() {
            if self.database_ui.requested_tables.insert(key.clone()) {
                self.remote_send(RemoteCommand::InspectColumns(table));
            } else {
                ui.indent(id.with("retry"), |ui| {
                    if ui.button("Recarregar colunas").clicked() {
                        self.database_ui.requested_tables.remove(&key);
                    }
                });
            }
        }
    }
}
