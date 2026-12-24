//! Day 105：轻量纯 Rust PDF 生成器（无外部依赖）——报表表格导出。
//! 使用 PDF 预定义中文 CID 字体 STSong-Light（UniGB-UCS2-H，UTF-16BE 十六进制字符串），
//! 支持 A4 纵向分页、表头重复、自动列宽与文本截断、页脚页码。

use serde_json::Value;

const PAGE_W: f32 = 595.0;
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 36.0;
const CONTENT_W: f32 = PAGE_W - MARGIN * 2.0;
const TOP_Y: f32 = PAGE_H - MARGIN;
const BOTTOM_Y: f32 = MARGIN + 22.0;
const ROW_H: f32 = 18.0;
const HEADER_H: f32 = 22.0;
const FONT_SIZE: f32 = 8.0;

pub struct PdfSection {
    pub heading: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn cell_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

/// 文本转 PDF 十六进制字符串（UTF-16BE；超出 BMP 的字符降级为 `?`）。
fn hex_utf16(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 4);
    for ch in text.chars() {
        let code = if (ch as u32) <= 0xFFFF { ch as u32 } else { '?' as u32 };
        out.push_str(&format!("{:04X}", code));
    }
    out
}

fn escape_pdf(text: &str) -> String {
    text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")
}

fn text_op(x: f32, y: f32, size: f32, text: &str) -> String {
    format!("BT /F1 {:.1} Tf {:.1} {:.1} Td <{}> Tj ET\n", size, x, y, hex_utf16(text))
}

fn display_units(text: &str) -> usize {
    text.chars().map(|ch| if ch.is_ascii() { 1 } else { 2 }).sum()
}

/// 按可用宽度（pt）截断文本，末尾加省略号。
fn fit_text(text: &str, max_pt: f32, font_size: f32) -> String {
    let max_units = ((max_pt / (font_size * 0.5)).floor() as isize).max(1) as usize;
    if display_units(text) <= max_units {
        return text.to_string();
    }
    if max_units <= 2 {
        return "…".to_string();
    }
    let budget = max_units - 2;
    let mut used = 0usize;
    let mut out = String::new();
    for ch in text.chars() {
        let unit = if ch.is_ascii() { 1 } else { 2 };
        if used + unit > budget {
            break;
        }
        used += unit;
        out.push(ch);
    }
    out.push('…');
    out
}

fn column_widths(columns: &[String], rows: &[Vec<String>]) -> Vec<f32> {
    if columns.is_empty() {
        return Vec::new();
    }
    let mut weights: Vec<f32> = Vec::with_capacity(columns.len());
    for (idx, column) in columns.iter().enumerate() {
        let mut best = display_units(column).max(4);
        for row in rows.iter().take(300) {
            if let Some(cell) = row.get(idx) {
                best = best.max(display_units(cell).min(48));
            }
        }
        weights.push((best as f32).clamp(6.0, 48.0));
    }
    let total: f32 = weights.iter().sum::<f32>().max(1.0);
    let mut widths: Vec<f32> = weights.iter().map(|w| CONTENT_W * w / total).collect();
    // 保证最小列宽 36pt（列数过多时按比例压缩）
    let min_w = 36.0_f32.min(CONTENT_W / columns.len() as f32);
    for w in widths.iter_mut() {
        if *w < min_w {
            *w = min_w;
        }
    }
    let sum: f32 = widths.iter().sum();
    if (sum - CONTENT_W).abs() > 0.01 {
        let scale = CONTENT_W / sum;
        for w in widths.iter_mut() {
            *w *= scale;
        }
    }
    widths
}

struct Layout<'a> {
    title: &'a str,
    pages: Vec<String>,
    current: String,
    y: f32,
}

impl<'a> Layout<'a> {
    fn new(title: &'a str) -> Self {
        let mut layout = Layout { title, pages: Vec::new(), current: String::new(), y: 0.0 };
        layout.new_page();
        layout
    }

    fn new_page(&mut self) {
        if !self.current.is_empty() {
            let finished = std::mem::take(&mut self.current);
            self.pages.push(finished);
        }
        let title = fit_text(self.title, CONTENT_W - 120.0, 15.0);
        let mut stream = String::new();
        stream.push_str(&text_op(MARGIN, TOP_Y - 14.0, 15.0, &title));
        stream.push_str(&format!(
            "BT /F1 8.0 Tf {:.1} {:.1} Td <{}> Tj ET\n",
            PAGE_W - MARGIN - 110.0,
            TOP_Y - 14.0,
            hex_utf16("hede_ERP Report")
        ));
        stream.push_str(&format!("0.75 0.78 0.82 RG 0.8 w {:.1} {:.1} m {:.1} {:.1} l S\n", MARGIN, TOP_Y - 22.0, PAGE_W - MARGIN, TOP_Y - 22.0));
        stream.push_str("0 0 0 RG 0 w\n");
        self.current = stream;
        self.y = TOP_Y - 36.0;
    }

    fn ensure_space(&mut self, needed: f32) {
        if self.y - needed < BOTTOM_Y {
            self.new_page();
        }
    }

    fn draw_table_header(&mut self, columns: &[String], widths: &[f32]) {
        let x0 = MARGIN;
        let top = self.y;
        let bottom = top - HEADER_H;
        self.current.push_str(&format!("0.92 0.94 0.97 rg {:.1} {:.1} {:.1} {:.1} re f 0 0 0 rg\n", x0, bottom, CONTENT_W, HEADER_H));
        self.current.push_str(&format!("0.65 0.68 0.72 RG 0.5 w {:.1} {:.1} m {:.1} {:.1} l S\n", x0, top, x0 + CONTENT_W, top));
        self.current.push_str(&format!("{:.1} {:.1} m {:.1} {:.1} l S\n", x0, bottom, x0 + CONTENT_W, bottom));
        let mut x = x0;
        for (idx, column) in columns.iter().enumerate() {
            let w = widths.get(idx).copied().unwrap_or(0.0);
            let label = fit_text(column, w - 6.0, FONT_SIZE);
            self.current.push_str(&text_op(x + 3.0, bottom + 7.0, FONT_SIZE, &label));
            self.current.push_str(&format!("{:.1} {:.1} m {:.1} {:.1} l S\n", x, top, x, bottom));
            x += w;
        }
        self.current.push_str(&format!("{:.1} {:.1} m {:.1} {:.1} l S\n", x0 + CONTENT_W, top, x0 + CONTENT_W, bottom));
        self.y = bottom;
    }
}

fn build_pdf(title: &str, sections: &[PdfSection]) -> Vec<u8> {
    let mut layout = Layout::new(if title.trim().is_empty() { "Report" } else { title });

    if sections.is_empty() {
        layout.current.push_str(&text_op(MARGIN, layout.y - 12.0, 10.0, "（无可导出的报表数据）"));
    }

    for section in sections {
        let widths = column_widths(&section.columns, &section.rows);
        let heading = if section.heading.trim().is_empty() { "Report" } else { section.heading.trim() };
        layout.ensure_space(40.0 + HEADER_H + ROW_H);
        layout.current.push_str(&text_op(MARGIN, layout.y - 12.0, 11.0, &fit_text(heading, CONTENT_W, 11.0)));
        layout.y -= 20.0;
        if layout.y - HEADER_H - ROW_H < BOTTOM_Y {
            layout.new_page();
        }
        layout.draw_table_header(&section.columns, &widths);
        if section.rows.is_empty() {
            layout.ensure_space(ROW_H);
            let bottom = layout.y - ROW_H;
            layout.current.push_str(&text_op(MARGIN + 4.0, bottom + 5.0, FONT_SIZE, "（无数据）"));
            layout.current.push_str(&format!("0.65 0.68 0.72 RG 0.5 w {:.1} {:.1} m {:.1} {:.1} l S\n", MARGIN, bottom, MARGIN + CONTENT_W, bottom));
            layout.y = bottom;
        }
        for row in &section.rows {
            if layout.y - ROW_H < BOTTOM_Y {
                layout.new_page();
                layout.draw_table_header(&section.columns, &widths);
            }
            let top = layout.y;
            let bottom = top - ROW_H;
            let mut x = MARGIN;
            for (idx, w) in widths.iter().enumerate() {
                let raw = row.get(idx).cloned().unwrap_or_default();
                let cell = fit_text(&raw, w - 6.0, FONT_SIZE);
                layout.current.push_str(&text_op(x + 3.0, bottom + 5.0, FONT_SIZE, &cell));
                layout.current.push_str(&format!("{:.1} {:.1} m {:.1} {:.1} l S\n", x, top, x, bottom));
                x += *w;
            }
            layout.current.push_str(&format!("{:.1} {:.1} m {:.1} {:.1} l S\n", x, top, x, bottom));
            layout.current.push_str(&format!("0.75 0.78 0.82 RG 0.5 w {:.1} {:.1} m {:.1} {:.1} l S\n0 0 0 RG\n", MARGIN, bottom, MARGIN + CONTENT_W, bottom));
            layout.y = bottom;
        }
        layout.y -= 10.0;
    }
    if !layout.current.is_empty() {
        let finished = std::mem::take(&mut layout.current);
        layout.pages.push(finished);
    }
    if layout.pages.is_empty() {
        layout.pages.push(String::new());
    }

    let total_pages = layout.pages.len();
    let mut bodies: Vec<String> = Vec::new();
    for (idx, page) in layout.pages.iter().enumerate() {
        let mut content = page.clone();
        let footer = format!("第 {} / {} 页", idx + 1, total_pages);
        content.push_str(&text_op(PAGE_W / 2.0 - 34.0, MARGIN, 8.0, &footer));
        content.push_str(&format!("0.75 0.78 0.82 RG 0.5 w {:.1} {:.1} m {:.1} {:.1} l S\n", MARGIN, MARGIN + 12.0, PAGE_W - MARGIN, MARGIN + 12.0));
        bodies.push(content);
    }

    // PDF 对象编号：1 Catalog / 2 Pages / 3 Type0 Font / 4 CIDFont / 5 FontDescriptor / 6 Info
    // 每页 2 个对象：Page、Contents 从 7 开始
    let page_start: usize = 7;
    let mut kids: Vec<String> = Vec::new();
    for i in 0..total_pages {
        kids.push(format!("{} 0 R", page_start + i * 2));
    }
    let mut objects: Vec<String> = Vec::new();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), total_pages));
    objects.push("<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [4 0 R] >>".to_string());
    objects.push("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 2 >> /FontDescriptor 5 0 R /DW 1000 >>".to_string());
    objects.push("<< /Type /FontDescriptor /FontName /STSong-Light /Flags 6 /FontBBox [-25 -254 1000 880] /ItalicAngle 0 /Ascent 880 /Descent -254 /CapHeight 880 /StemV 80 >>".to_string());
    objects.push(format!("<< /Title <{}> /Producer ({}) >>", hex_utf16(title), escape_pdf("hede_ERP PDF exporter")));
    for (idx, content) in bodies.iter().enumerate() {
        let _ = idx;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.1} {:.1}] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            PAGE_W, PAGE_H, page_start + 1 + (objects.len() - 6) * 0 + 0
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{}\nendstream", content.as_bytes().len(), content));
    }
    // 修正 Page 对象的 Contents 引用（上方循环内无法直接预知页码，这里按偶数下标重写）
    for i in 0..total_pages {
        let page_idx = 6 + i * 2;
        let contents_obj = page_start + i * 2 + 1;
        objects[page_idx] = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.1} {:.1}] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            PAGE_W, PAGE_H, contents_obj
        );
    }

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = Vec::new();
    for (idx, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", idx + 1, body).as_bytes());
    }
    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in &offsets {
        out.extend_from_slice(format!("{:010} 00000 n \n", offset).as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{}\n%%EOF\n", objects.len() + 1, xref_offset).as_bytes());
    out
}

/// 单报表 PDF：`columns` 为列名，`rows` 为 JSON 行对象（键与列名一致）。
pub fn build_table_pdf(report_code: &str, columns: &[String], rows: &[Value]) -> Vec<u8> {
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| columns.iter().map(|column| cell_text(row.get(column))).collect())
        .collect();
    build_pdf(
        report_code,
        &[PdfSection { heading: report_code.to_string(), columns: columns.to_vec(), rows: cells }],
    )
}

/// 多报表合并 PDF（批次导出）：每个 section 前自动分页/分节，返回 (bytes, 页数)。
pub fn build_sections_pdf(batch_title: &str, sections: &[(String, Vec<String>, Vec<Value>)]) -> (Vec<u8>, usize) {
    let converted: Vec<PdfSection> = sections
        .iter()
        .map(|(heading, columns, rows)| PdfSection {
            heading: heading.clone(),
            columns: columns.clone(),
            rows: rows
                .iter()
                .map(|row| columns.iter().map(|column| cell_text(row.get(column))).collect())
                .collect(),
        })
        .collect();
    let bytes = build_pdf(batch_title, &converted);
    let content = String::from_utf8_lossy(&bytes);
    let pages = content.matches("/Type /Page ").count().max(1);
    (bytes, pages)
}
