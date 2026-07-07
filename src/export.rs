use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Csv,
    Json,
    Markdown,
    Xlsx,
}

pub struct Row {
    pub software: String,
    pub hotkey: String,
    pub action: String,
    pub description: String,
    pub category: String,
    pub tags: String,
    pub source: String,
    pub use_count: i64,
    pub note: String,
}

const HEADERS: [&str; 9] = [
    "ソフト",
    "ホットキー",
    "機能",
    "説明",
    "カテゴリ",
    "タグ",
    "取得元",
    "使用回数",
    "備考",
];

impl Row {
    fn cells(&self) -> [String; 9] {
        [
            self.software.clone(),
            self.hotkey.clone(),
            self.action.clone(),
            self.description.clone(),
            self.category.clone(),
            self.tags.clone(),
            self.source.clone(),
            self.use_count.to_string(),
            self.note.clone(),
        ]
    }
}

pub fn write(kind: Kind, path: &Path, rows: &[Row]) -> Result<(), String> {
    match kind {
        Kind::Csv => write_csv(path, rows),
        Kind::Json => write_json(path, rows),
        Kind::Markdown => write_md(path, rows),
        Kind::Xlsx => write_xlsx(path, rows),
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Excel でそのまま開けるよう UTF-8 BOM 付き
fn write_csv(path: &Path, rows: &[Row]) -> Result<(), String> {
    let mut out = String::from("\u{feff}");
    out.push_str(&HEADERS.join(","));
    out.push_str("\r\n");
    for r in rows {
        let line: Vec<String> = r.cells().iter().map(|c| csv_escape(c)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}

fn write_json(path: &Path, rows: &[Row]) -> Result<(), String> {
    let values: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "software": r.software,
                "hotkey": r.hotkey,
                "action": r.action,
                "description": r.description,
                "category": r.category,
                "tags": r.tags,
                "source": r.source,
                "use_count": r.use_count,
                "note": r.note,
            })
        })
        .collect();
    let text = serde_json::to_string_pretty(&values).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

fn md_escape(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

/// ソフトごとに見出しを分けた Markdown 表
fn write_md(path: &Path, rows: &[Row]) -> Result<(), String> {
    let mut out = String::from("# ショートカット一覧\n");
    let mut cur = "";
    for r in rows {
        if r.software != cur {
            cur = &r.software;
            out.push_str(&format!(
                "\n## {}\n\n| ホットキー | 機能 | 説明 | カテゴリ | タグ | 取得元 | 使用回数 | 備考 |\n|---|---|---|---|---|---|---|---|\n",
                cur
            ));
        }
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
            md_escape(&r.hotkey),
            md_escape(&r.action),
            md_escape(&r.description),
            md_escape(&r.category),
            md_escape(&r.tags),
            md_escape(&r.source),
            r.use_count,
            md_escape(&r.note),
        ));
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}

fn write_xlsx(path: &Path, rows: &[Row]) -> Result<(), String> {
    use rust_xlsxwriter::{Format, Workbook};
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let bold = Format::new().set_bold();
    for (c, h) in HEADERS.iter().enumerate() {
        ws.write_with_format(0, c as u16, *h, &bold)
            .map_err(|e| e.to_string())?;
    }
    for (i, r) in rows.iter().enumerate() {
        let row = (i + 1) as u32;
        let cells = r.cells();
        for (c, v) in cells.iter().enumerate() {
            if c == 7 {
                ws.write_number(row, c as u16, r.use_count as f64)
                    .map_err(|e| e.to_string())?;
            } else {
                ws.write_string(row, c as u16, v).map_err(|e| e.to_string())?;
            }
        }
    }
    ws.autofit();
    wb.save(path).map_err(|e| e.to_string())
}
