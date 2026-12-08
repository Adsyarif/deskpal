//! Task export formats (CSV per RFC 4180, Markdown checklist).

use crate::models::{Task, TaskStatus};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Csv,
    Markdown,
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn to_csv(tasks: &[Task]) -> String {
    let mut out = String::from("title,status,deadline,tags,body\r\n");
    for t in tasks {
        let status = match t.status {
            TaskStatus::Open => "open",
            TaskStatus::Done => "done",
        };
        let row = [
            csv_field(&t.title),
            status.to_string(),
            csv_field(t.deadline.as_deref().unwrap_or("")),
            csv_field(&t.tags.join(";")),
            csv_field(&t.body),
        ];
        out.push_str(&row.join(","));
        out.push_str("\r\n");
    }
    out
}

fn md_line(t: &Task) -> String {
    let mut line = format!(
        "- [{}] {}",
        if t.status == TaskStatus::Done {
            "x"
        } else {
            " "
        },
        t.title
    );
    if let Some(d) = &t.deadline {
        // Stored as `YYYY-MM-DDTHH:MM:SS.mmmZ`; keep minutes, stay in UTC.
        let d = d.get(..16).unwrap_or(d).replace('T', " ");
        line.push_str(&format!(" \u{2014} due {d} UTC"));
    }
    for tag in &t.tags {
        line.push_str(&format!(" #{tag}"));
    }
    line
}

pub fn to_markdown(tasks: &[Task]) -> String {
    let mut out = String::from("# DeskPal tasks\n");
    for (head, status) in [("Open", TaskStatus::Open), ("Done", TaskStatus::Done)] {
        out.push_str(&format!("\n## {head}\n\n"));
        for t in tasks.iter().filter(|t| t.status == status) {
            out.push_str(&md_line(t));
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(title: &str, status: TaskStatus, deadline: Option<&str>, tags: &[&str]) -> Task {
        Task {
            id: "id".into(),
            title: title.into(),
            body: String::new(),
            color: "#FFE680".into(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            start_at: None,
            deadline: deadline.map(Into::into),
            status,
            board_x: None,
            board_y: None,
            completed_at: None,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
        }
    }

    #[test]
    fn csv_escapes_special_chars() {
        let tasks = [
            task("a,\"b\"\nc", TaskStatus::Open, None, &["x", "y"]),
            task(
                "plain",
                TaskStatus::Done,
                Some("2026-03-02T10:00:00.000Z"),
                &[],
            ),
        ];
        let csv = to_csv(&tasks);
        assert!(csv.starts_with("title,status,deadline,tags,body\r\n"));
        assert!(csv.contains("\"a,\"\"b\"\"\nc\",open,,x;y,\r\n"));
        assert!(csv.contains("plain,done,2026-03-02T10:00:00.000Z,,\r\n"));
        assert_eq!(csv.matches("\r\n").count(), 3);
    }

    #[test]
    fn markdown_groups_by_status() {
        let tasks = [
            task("Done thing", TaskStatus::Done, None, &[]),
            task(
                "Pay rent",
                TaskStatus::Open,
                Some("2026-03-02T10:00:00.000Z"),
                &["home", "money"],
            ),
        ];
        assert_eq!(
            to_markdown(&tasks),
            "# DeskPal tasks\n\n## Open\n\n- [ ] Pay rent \u{2014} due 2026-03-02 10:00 UTC #home #money\n\n## Done\n\n- [x] Done thing\n"
        );
    }
}
