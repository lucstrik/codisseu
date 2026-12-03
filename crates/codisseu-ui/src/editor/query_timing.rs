//! Execution time occupies its own editor gutter lane, aligned to a source row.
use super::{Tokens, color};

const LANE_WIDTH: f32 = 74.;
const MIN_LANE_WIDTH: f32 = 44.;
const MIN_CODE_WIDTH: f32 = 64.;
const HORIZONTAL_PADDING: f32 = 4.;

pub(super) fn lane_width(editor_width: f32, base_gutter_width: f32) -> f32 {
    let width = (editor_width - base_gutter_width - MIN_CODE_WIDTH).min(LANE_WIDTH);
    if width >= MIN_LANE_WIDTH { width } else { 0. }
}

pub(super) fn paint(
    painter: &egui::Painter,
    row: egui::Rect,
    text: &str,
    tokens: &Tokens,
) -> Option<egui::Rect> {
    let target = row.intersect(painter.clip_rect());
    if !target.is_positive() {
        return None;
    }
    let text_rect = row.shrink2(egui::vec2(HORIZONTAL_PADDING, 0.));
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = text_rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.append(
        text,
        0.,
        egui::TextFormat::simple(
            egui::FontId::monospace(tokens.editor_line_number_font_size),
            color(tokens.muted),
        ),
    );
    let galley = painter.ctx().fonts_mut(|fonts| fonts.layout_job(job));
    painter.with_clip_rect(text_rect.intersect(target)).galley(
        egui::pos2(
            text_rect.right() - galley.size().x,
            row.center().y - galley.size().y / 2.,
        ),
        galley,
        color(tokens.muted),
    );
    Some(target)
}

pub(super) fn accessible_label(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: egui::Rect,
    line: usize,
    text: &str,
) {
    let label = format!("Tempo da consulta na linha {}: {text}", line + 1);
    ui.interact(rect, id, egui::Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), &label));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CodisseuApp;
    use codisseu_core::{AppService, Command, DbCommand, Selection};
    use egui_kittest::{Harness, kittest::Queryable};
    use std::{
        fs,
        time::{Duration, Instant},
    };

    #[test]
    fn late_duration_does_not_move_the_gutter_or_claim_the_full_editor_width() {
        assert_eq!(lane_width(650., 70.), 74.);
        assert_eq!(lane_width(188., 70.), 54.);
        assert_eq!(lane_width(160., 70.), 0.);
    }

    #[test]
    fn query_timing_label_tracks_row_clipping_and_keeps_bounds_as_text_changes() {
        for scale in [1., 1.25] {
            let mut harness = Harness::builder()
                .with_size([360., 190.])
                .with_pixels_per_point(scale)
                .build_ui_state(
                    |ui, (text, row_top)| {
                        let clip =
                            egui::Rect::from_min_max(egui::pos2(30., 20.), egui::pos2(120., 90.));
                        let row = egui::Rect::from_min_size(
                            egui::pos2(36., *row_top),
                            egui::vec2(lane_width(360., 70.), 22.),
                        );
                        if let Some(rect) = paint(
                            &ui.painter().with_clip_rect(clip),
                            row,
                            text,
                            &Tokens::load(),
                        ) {
                            accessible_label(ui, egui::Id::unique("timing"), rect, 3, text);
                        }
                    },
                    ("0,1 s", 44.),
                );
            harness.run();
            let label = harness.get_by_label("Tempo da consulta na linha 4: 0,1 s");
            let rect = label.rect();
            *harness.state_mut() = ("120 ms", 44.);
            harness.run();
            assert_eq!(
                harness
                    .get_by_label("Tempo da consulta na linha 4: 120 ms")
                    .rect(),
                rect,
            );
            *harness.state_mut() = ("120 ms", 8.);
            harness.run();
            let clipped = harness
                .get_by_label("Tempo da consulta na linha 4: 120 ms")
                .rect();
            assert_eq!(clipped.top(), 20.);
            *harness.state_mut() = ("120 ms", -9.);
            harness.run();
            assert!(
                harness
                    .query_by_label("Tempo da consulta na linha 4: 120 ms")
                    .is_none()
            );
        }
    }

    #[test]
    fn sqlite_marker_matches_the_source_row_after_a_wrapped_comment() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("own.sql");
        let source = format!("-- {}\nSELECT 42 AS answer;\n", "word ".repeat(80));
        fs::write(&path, &source).unwrap();
        let database = folder.path().join("own.sqlite");
        rusqlite::Connection::open(&database).unwrap();
        let mut service = AppService::new(folder.path().join("session.json"));
        service.dispatch(Command::SetEditorSoftWrap(true)).unwrap();
        service.dispatch(Command::OpenFile(path)).unwrap();
        service
            .dispatch(Command::Database(DbCommand::Connect(database)))
            .unwrap();
        let mut app = CodisseuApp::new(service);
        app.show_project = false;
        app.show_database = false;
        let mut harness = Harness::builder()
            .with_size([920., 780.])
            .with_max_steps(100)
            .build_ui_state(|ui, app: &mut CodisseuApp| app.show(ui), app);
        let deadline = Instant::now() + Duration::from_secs(10);
        while harness.state().service.is_busy() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            harness.step();
        }
        let app = harness.state_mut();
        let document = app.service.active_document().unwrap();
        app.service
            .dispatch(Command::SetSelection {
                id: document.id,
                expected_version: document.version,
                selection: Selection::caret(source.find("SELECT").unwrap() + 1),
            })
            .unwrap();
        app.execute_sql();

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            harness.step();
            let metrics = harness.state().editor_metrics();
            if !harness.state().service.is_busy()
                && !metrics.wrap_pending
                && harness
                    .query_by_label_contains("Tempo da consulta na linha 2:")
                    .is_some()
            {
                break;
            }
            assert!(Instant::now() < deadline, "query timing did not settle");
            std::thread::sleep(Duration::from_millis(2));
        }
        let metrics = harness.state().editor_metrics();
        assert!(
            metrics
                .wrap_row_rects
                .iter()
                .filter(|row| row.source_line == 0)
                .count()
                > 1
        );
        let statement = metrics
            .wrap_row_rects
            .iter()
            .find(|row| row.source_line == 1)
            .unwrap();
        let badge = harness
            .get_by_label_contains("Tempo da consulta na linha 2:")
            .rect();
        assert!((badge.top() - statement.rect[1]).abs() < 1.);
        assert!((badge.bottom() - statement.rect[3]).abs() < 1.);
        assert!(badge.width() >= MIN_LANE_WIDTH && badge.right() < statement.rect[0]);
    }
}
