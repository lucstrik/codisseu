//! Measured execution time is drawn after the source text without changing layout.
use super::{Tokens, color};

const TEXT_GAP: f32 = 10.;

pub(super) fn paint(
    painter: &egui::Painter,
    source_end: egui::Pos2,
    row_height: f32,
    text: &str,
    tokens: &Tokens,
) -> Option<egui::Rect> {
    let x = source_end.x + TEXT_GAP;
    if x >= painter.clip_rect().right() {
        return None;
    }
    let tint = color(tokens.muted);
    let galley = painter.layout_no_wrap(
        text.into(),
        egui::FontId::proportional(tokens.editor_line_number_font_size),
        tint,
    );
    let row = egui::Rect::from_min_size(
        egui::pos2(x, source_end.y),
        egui::vec2(galley.size().x, row_height),
    );
    let target = row.intersect(painter.clip_rect());
    if !target.is_positive() {
        return None;
    }
    painter.galley(
        egui::pos2(x, row.center().y - galley.size().y / 2.),
        galley,
        tint,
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

pub(super) fn paint_check(
    painter: &egui::Painter,
    available: egui::Rect,
    tokens: &Tokens,
) -> Option<egui::Rect> {
    let side = available.width().min(8.);
    if side < 5. {
        return None;
    }
    let rect = egui::Rect::from_min_size(
        egui::pos2(available.left(), available.center().y - side / 2.),
        egui::vec2(side, side),
    );
    let target = rect.intersect(painter.clip_rect());
    if !target.is_positive() {
        return None;
    }
    let at = |x, y| rect.min + egui::vec2(x * side, y * side);
    painter.add(egui::Shape::line(
        vec![at(0.15, 0.52), at(0.40, 0.77), at(0.90, 0.24)],
        egui::Stroke::new(1.5, color(tokens.editor_git_added)),
    ));
    Some(target)
}

pub(super) fn accessible_check(ui: &mut egui::Ui, id: egui::Id, rect: egui::Rect, line: usize) {
    let label = format!("Consulta concluída na linha {}", line + 1);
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
    fn measured_label_keeps_its_source_anchor_and_tracks_row_clipping() {
        for scale in [1., 1.25] {
            let mut harness = Harness::builder()
                .with_size([360., 190.])
                .with_pixels_per_point(scale)
                .build_ui_state(
                    |ui, (text, row_top)| {
                        let clip =
                            egui::Rect::from_min_max(egui::pos2(30., 20.), egui::pos2(120., 90.));
                        if let Some(rect) = paint(
                            &ui.painter().with_clip_rect(clip),
                            egui::pos2(36., *row_top),
                            22.,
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
            assert_eq!(rect.left(), 36. + TEXT_GAP);
            *harness.state_mut() = ("120.25 s", 44.);
            harness.run();
            let finished = harness
                .get_by_label("Tempo da consulta na linha 4: 120.25 s")
                .rect();
            assert_eq!(finished.left_top(), rect.left_top());
            assert!(finished.width() > rect.width());
            assert!(finished.right() < 120.);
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
    fn sqlite_marker_follows_the_last_fragment_without_moving_source_text() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("own.sql");
        let source = format!(
            "-- {}\nSELECT '{}' AS answer;\n",
            "word ".repeat(80),
            "word ".repeat(47)
        );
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
        while harness.state().service.is_busy() || harness.state().editor_metrics().wrap_pending {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            harness.step();
        }
        let before = harness
            .state()
            .editor_metrics()
            .wrap_row_rects
            .iter()
            .filter(|row| row.source_line == 1)
            .map(|row| (row.start_char, row.end_char, row.rect[0]))
            .collect::<Vec<_>>();
        assert!(before.len() > 1);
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
        let fragments: Vec<_> = metrics
            .wrap_row_rects
            .iter()
            .filter(|row| row.source_line == 1)
            .collect();
        assert_eq!(
            fragments
                .iter()
                .map(|row| (row.start_char, row.end_char, row.rect[0]))
                .collect::<Vec<_>>(),
            before
        );
        let statement = fragments.last().unwrap();
        let badge = harness
            .get_by_label_contains("Tempo da consulta na linha 2:")
            .rect();
        assert!((badge.top() - statement.rect[1]).abs() < 1.);
        assert!((badge.bottom() - statement.rect[3]).abs() < 1.);
        assert!(badge.left() > statement.rect[0] + TEXT_GAP);
        assert!(badge.width() > 0. && badge.width() < 70.);
        let check = harness.get_by_label("Consulta concluída na linha 2").rect();
        let first = fragments.first().unwrap();
        assert!((check.center().y - (first.rect[1] + first.rect[3]) / 2.).abs() < 1.);
        assert!(check.right() < first.rect[0] && check.width() <= 8.);
        if let Some(path) = std::env::var_os("CODISSEU_QUERY_TIMING_RENDER") {
            harness.render().unwrap().save(path).unwrap();
        }
    }
}
