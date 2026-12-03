//! Query actions share the active view's caret/selection and datasource binding.
use super::*;
use codisseu_core::Document;
use std::{collections::BTreeMap, ops::Range};

pub(super) struct SelectedQuery {
    pub(super) range: Range<usize>,
    pub(super) sql: String,
    pub(super) origin: QueryOrigin,
}

pub(super) struct QueryOrigin {
    document: DocumentId,
    version: u64,
    line: usize,
}

impl QueryOrigin {
    pub(super) fn new(document: &Document, start: usize) -> Self {
        Self {
            document: document.id,
            version: document.version,
            line: document.char_to_line(start).unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum QueryBackend {
    Remote,
    Sqlite(u64),
}

enum QueryTiming {
    Running {
        backend: QueryBackend,
        since: Instant,
    },
    Finished(u128),
}

#[derive(Default)]
pub(super) struct QueryTimings {
    documents: BTreeMap<DocumentId, (QueryOrigin, QueryTiming)>,
}

impl QueryTimings {
    pub(super) fn start(&mut self, origin: QueryOrigin, backend: QueryBackend) {
        self.documents.insert(
            origin.document,
            (
                origin,
                QueryTiming::Running {
                    backend,
                    since: Instant::now(),
                },
            ),
        );
    }

    pub(super) fn sync(&mut self, service: &AppService, remote_elapsed: Option<u128>) {
        self.documents.retain(|id, (origin, timing)| {
            if !service
                .documents
                .iter()
                .any(|doc| doc.id == *id && doc.version == origin.version)
            {
                return false;
            }
            let QueryTiming::Running { backend, .. } = timing else {
                return true;
            };
            let (elapsed, pending) = match *backend {
                QueryBackend::Remote => (remote_elapsed, service.remote_db.is_busy()),
                QueryBackend::Sqlite(query) if service.db.latest_query_id() == query => (
                    service.db.result.as_ref().map(|result| result.elapsed_ms),
                    service.db.is_busy(),
                ),
                QueryBackend::Sqlite(_) => (None, false),
            };
            if let Some(elapsed) = elapsed {
                *timing = QueryTiming::Finished(elapsed);
                return true;
            }
            pending
        });
    }
}

impl CodisseuApp {
    pub(super) fn query_timing_marker(
        &self,
        id: DocumentId,
        version: u64,
        ctx: &egui::Context,
    ) -> Option<(usize, String, bool)> {
        let (origin, timing) = self.database_ui.query_timings.documents.get(&id)?;
        if origin.version != version {
            return None;
        }
        let label = match timing {
            QueryTiming::Running { since, .. } => {
                ctx.request_repaint_after(Duration::from_millis(100));
                format!("{:.1} s…", since.elapsed().as_secs_f64())
            }
            QueryTiming::Finished(0) => "<1 ms".into(),
            QueryTiming::Finished(ms) if *ms < 1000 => format!("{ms} ms"),
            QueryTiming::Finished(ms) => format!("{:.2} s", *ms as f64 / 1000.),
        };
        Some((
            origin.line,
            label,
            matches!(timing, QueryTiming::Finished(_)),
        ))
    }

    pub(super) fn query_execution_error(&self, ui: &mut egui::Ui, error: &str) {
        crate::status_messages::status_message(ui, error);
        egui::ScrollArea::vertical()
            .id_salt("database.query.error")
            .max_height(72.)
            .codisseu()
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(error).color(color(self.tokens.error)))
                        .wrap()
                        .selectable(true),
                );
            });
    }
    pub(super) fn is_query_document(&self) -> bool {
        self.service.active_document().is_some_and(|d| {
            self.service.remote_db.is_console_path(&d.path)
                || d.path.extension().is_some_and(|e| e == "sql")
                || (d.path.extension().is_some_and(|e| e == "json")
                    && self
                        .service
                        .remote_db
                        .active
                        .as_ref()
                        .is_some_and(|c| c.engine == codisseu_core::remote::Engine::Mongo))
        })
    }
    pub(super) fn can_execute_query(&self) -> bool {
        let bound = self.service.active_document().is_some_and(|d| {
            self.service
                .remote_db
                .console_bindings
                .contains_key(&d.path)
        });
        self.is_query_document()
            && (bound || self.service.remote_db.active.is_some() || self.service.db.connected)
            && !self.service.remote_db.is_busy()
            && !self.service.db.is_busy()
            && self.database_ui.staged.is_empty()
            && self.database_ui.edit.is_none()
    }
    pub(super) fn query_execution_toolbar(&mut self, ui: &mut egui::Ui) {
        if !self.is_query_document() {
            return;
        }
        let enabled = self.can_execute_query();
        let mut execute = false;
        ui.horizontal(|ui| {
            ui.set_min_height(self.tokens.database_toolbar_height);
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_enabled_ui(enabled, |ui| {
                execute = icon_button(
                    ui,
                    Icon::Play,
                    "Executar consulta sob o cursor",
                    false,
                    self.tokens.database_toolbar_height,
                )
                .on_hover_text("Ctrl+Enter · executa a seleção ou o bloco da consulta sob o cursor")
                .clicked();
            });
            ui.label(
                RichText::new("Ctrl+Enter")
                    .small()
                    .color(color(self.tokens.muted)),
            );
        });
        if execute {
            self.execute_sql();
            self.focus_editor = true;
        }
    }
}
