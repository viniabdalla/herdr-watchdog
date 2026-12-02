//! Task list: render the TODO snapshot and the user's current selection.
use ratatui::text::Line;
use std::collections::BTreeSet;
use watchdog_todo::snapshot::Snapshot;

pub fn rows(snapshot: &Snapshot, selected: &BTreeSet<String>, expanded: &BTreeSet<String>, cursor: usize, height: usize) -> Vec<Line<'static>> {
    let mut lines = vec![];
    // Keep headings/data presentation local; completion and selection validation belong to TODO.
    let start = cursor.saturating_sub(height.saturating_sub(1));
    let mut section = "";
    for (index, task) in snapshot.tasks.iter().enumerate().skip(start).take(height) {
        if task.section != section {
            section = task.section;
            lines.push(Line::from(section.to_uppercase()));
        }
        lines.push(Line::from(format!(
            "{} [{}] {} · {}",
            if cursor == index { "▸" } else { " " },
            if selected.contains(&task.id) {
                "+"
            } else if task.done {
                "x"
            } else {
                " "
            },
            task.section,
            crate::picker::printable(&task.title)
        )));
        if expanded.contains(&task.id) {
            lines.push(Line::from("    Resumo:"));
            for line in snapshot.human_summary(task).lines() {
                lines.push(Line::from(format!("      {}", crate::picker::printable(line))));
            }
        }
    }
    lines.push(Line::from(format!("{} task(s) selected", selected.len())));
    lines.push(Line::from(
        "Space: selecionar · Enter: resumo · Verify Leader v · Despachar p · Implementar aqui h · Quit Ctrl-Q",
    ));
    lines
}
