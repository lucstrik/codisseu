//! On-demand schema and server metadata in the Database Explorer.
use super::*;
use components::TreeObjectRow;
use remote::{CatalogPlacement, CatalogRequest};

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
    pub(super) fn explorer_has_match(&self, source: &ConnectionConfig, needle: &str) -> bool {
        let remote = &self.service.remote_db;
        remote
            .namespaces
            .iter()
            .any(|name| name_matches(name, needle))
            || remote.explorer_catalog.iter().any(|((_, group), page)| {
                name_matches(group.label(), needle)
                    || page
                        .objects
                        .iter()
                        .any(|object| name_matches(&object.name, needle))
            })
            || (source.engine == Engine::Mongo
                && (name_matches(&source.database, needle)
                    || (!remote.objects.is_empty()
                        && (name_matches("Collections", needle) || name_matches("Views", needle)))
                    || remote
                        .objects
                        .iter()
                        .any(|object| name_matches(&object.name, needle))))
    }

    pub(super) fn sql_catalog_tree(&mut self, ui: &mut egui::Ui, source: &ConnectionConfig) {
        let needle = self
            .database_ui
            .search
            .query(&SearchTarget::Explorer)
            .map(str::to_owned);
        let needle = needle.as_deref();
        let source_matches = needle.is_some_and(|needle| name_matches(&source.name, needle));
        let groups = CatalogGroup::for_engine(source.engine);
        for namespace in self.service.remote_db.namespaces.clone() {
            let namespace_matches =
                source_matches || needle.is_some_and(|needle| name_matches(&namespace, needle));
            if let Some(needle) = needle
                && !namespace_matches
                && !self.catalog_placement_matches(&namespace, CatalogPlacement::Namespace, needle)
            {
                continue;
            }
            let forced = needle.is_some()
                || self
                    .database_ui
                    .search
                    .active_group()
                    .is_some_and(|key| key.0 == namespace);
            let open = forced || self.database_ui.expanded_namespaces.contains(&namespace);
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
            self.database_ui
                .search
                .observe_focus(&row, SearchTarget::Explorer);
            let visible = forced || expansion(ui, &row, open);
            if visible {
                if !forced {
                    self.database_ui
                        .expanded_namespaces
                        .insert(namespace.clone());
                }
                for &group in groups
                    .iter()
                    .filter(|g| g.placement() == CatalogPlacement::Namespace)
                {
                    self.explorer_group(
                        ui,
                        &source.id,
                        &namespace,
                        group,
                        needle,
                        namespace_matches,
                    );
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
            let section_matches =
                source_matches || needle.is_some_and(|needle| name_matches(label, needle));
            if let Some(needle) = needle
                && !section_matches
                && !self.catalog_placement_matches("", placement, needle)
            {
                continue;
            }
            let forced = needle.is_some()
                || self
                    .database_ui
                    .search
                    .active_group()
                    .is_some_and(|key| key.1.placement() == placement);
            let open = if forced {
                true
            } else if placement == CatalogPlacement::ServerObjects {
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
            self.database_ui
                .search
                .observe_focus(&row, SearchTarget::Explorer);
            let open = forced || expansion(ui, &row, open);
            if !forced {
                if placement == CatalogPlacement::ServerObjects {
                    self.database_ui.server_objects_open = open;
                } else {
                    self.database_ui.virtual_views_open = open;
                }
            }
            if open {
                for &group in groups.iter().filter(|group| group.placement() == placement) {
                    self.explorer_group(ui, &source.id, "", group, needle, section_matches);
                }
            }
        }
    }

    fn catalog_placement_matches(
        &self,
        namespace: &str,
        placement: CatalogPlacement,
        needle: &str,
    ) -> bool {
        self.service
            .remote_db
            .explorer_catalog
            .iter()
            .any(|((owner, group), page)| {
                owner == namespace
                    && group.placement() == placement
                    && (name_matches(group.label(), needle)
                        || page
                            .objects
                            .iter()
                            .any(|object| name_matches(&object.name, needle)))
            })
    }

    pub(super) fn mongo_catalog_tree(&mut self, ui: &mut egui::Ui, source: &ConnectionConfig) {
        let namespace = source.database.as_str();
        let needle = self
            .database_ui
            .search
            .query(&SearchTarget::Explorer)
            .map(str::to_owned);
        let needle = needle.as_deref();
        let namespace_matches = needle.is_some_and(|needle| {
            name_matches(&source.name, needle) || name_matches(namespace, needle)
        });
        let id = egui::Id::unique(("db.mongo", &source.id, namespace));
        let open = needle.is_some() || self.database_ui.expanded_namespaces.contains(namespace);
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
        self.database_ui
            .search
            .observe_focus(&row, SearchTarget::Explorer);
        if needle.is_none() && !expansion(ui, &row, open) {
            if open {
                self.database_ui.expanded_namespaces.remove(namespace);
            }
            return;
        }
        if needle.is_none() {
            self.database_ui
                .expanded_namespaces
                .insert(namespace.to_owned());
        }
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
            let group_matches =
                namespace_matches || needle.is_some_and(|needle| name_matches(label, needle));
            let matches = |object: &&remote::DbObject| {
                (object.kind == "view") == view
                    && (group_matches
                        || needle.is_none_or(|needle| name_matches(&object.name, needle)))
            };
            let count = objects.iter().filter(matches).count();
            if count == 0 {
                continue;
            }
            let key = (namespace.to_owned(), group);
            let open = needle.is_some() || self.database_ui.expanded_groups.contains(&key);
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
            self.database_ui
                .search
                .observe_focus(&row, SearchTarget::Explorer);
            if needle.is_none() && !expansion(ui, &row, open) {
                if open {
                    self.database_ui.expanded_groups.remove(&key);
                }
                continue;
            }
            if needle.is_none() {
                self.database_ui.expanded_groups.insert(key);
            }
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
                self.database_ui
                    .search
                    .observe_focus(&row, SearchTarget::Explorer);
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
        needle: Option<&str>,
        parent_matches: bool,
    ) {
        let key = (namespace.to_owned(), group);
        let target = SearchTarget::Group(key.clone());
        let label = group.label();
        let page = self
            .database_ui
            .search
            .preserving_page(&key)
            .cloned()
            .unwrap_or_else(|| self.service.remote_db.explorer_catalog.get(&key).cloned());
        let matches = parent_matches || needle.is_some_and(|needle| name_matches(label, needle));
        if let Some(needle) = needle
            && !matches
            && !page.as_ref().is_some_and(|page| {
                page.objects
                    .iter()
                    .any(|object| name_matches(&object.name, needle))
            })
        {
            return;
        }
        let forced_open = needle.is_some() || self.database_ui.search.showing(&target);
        let open = forced_open || self.database_ui.expanded_groups.contains(&key);
        let detail = page
            .as_ref()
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
        self.database_ui.search.observe_focus(&row, target.clone());
        if !forced_open && !expansion(ui, &row, open) {
            self.database_ui
                .search
                .observe_group(row.rect.intersect(ui.clip_rect()), key.clone());
            if open {
                self.database_ui.expanded_groups.remove(&key);
                self.database_ui.requested_groups.remove(&key);
            }
            return;
        }
        if !forced_open {
            self.database_ui.expanded_groups.insert(key.clone());
        }
        let busy = self.service.remote_db.is_busy();
        let applied = self.database_ui.search.field(
            ui,
            &target,
            &format!("Filtrar {description}"),
            44.,
            true,
            busy,
        );
        let previous = applied.is_some().then(|| page.clone());
        let mut request = applied.map(|prefix| CatalogRequest {
            namespace: namespace.to_owned(),
            prefix,
            ..Default::default()
        });
        if let Some(page) = page {
            if needle.is_none()
                && (page.previous.is_some()
                    || page.next.is_some()
                    || page.request.after.is_some()
                    || page.request.before.is_some())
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
            if page.objects.is_empty() && needle.is_none() {
                ui.indent(id.with("empty"), |ui| {
                    ui.weak("Nenhum objeto encontrado");
                });
            }
            for object in page.objects.into_iter().filter(|object| {
                matches || needle.is_none_or(|needle| name_matches(&object.name, needle))
            }) {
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
                    self.database_ui
                        .search
                        .observe_focus(&response, target.clone());
                    if response.clicked() {
                        self.database_ui.selected_catalog_row = Some(item_id);
                        response.request_focus();
                    }
                }
            }
        } else if needle.is_some() {
            // Local search uses snapshots already obtained from the backend.
        } else if !busy && !self.database_ui.requested_groups.contains(&key) {
            request.get_or_insert_with(|| CatalogRequest {
                namespace: namespace.to_owned(),
                ..Default::default()
            });
        } else {
            ui.indent(id.with("status"), |ui| {
                if busy {
                    ui.weak("Catálogo em carregamento…");
                } else if ui.button("Tentar carregar novamente").clicked() {
                    request = Some(CatalogRequest {
                        namespace: namespace.to_owned(),
                        ..Default::default()
                    });
                }
            });
        }
        let group_rect = egui::Rect::from_min_max(
            row.rect.min,
            egui::pos2(row.rect.right(), ui.next_widget_position().y),
        );
        self.database_ui
            .search
            .observe_group(group_rect.intersect(ui.clip_rect()), key.clone());
        if let Some(request) = request
            && !self.service.remote_db.is_busy()
        {
            match self.dispatch_remote(RemoteCommand::ExplorerCatalog { group, request }) {
                Ok(()) => {
                    if let Some(page) = previous {
                        self.database_ui.search.remember_group_page(&key, page);
                    }
                    self.database_ui.requested_groups.insert(key);
                }
                Err(error) => self.service.remote_db.error = Some(error),
            }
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
        self.database_ui.search.observe_focus(
            &response,
            SearchTarget::Group((table.namespace.clone(), group)),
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
