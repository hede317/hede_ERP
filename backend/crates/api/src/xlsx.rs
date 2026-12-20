//! Day 13：零依赖原生 XLSX（Office Open XML）生成器。
//! 采用 ZIP stored（无压缩）+ CRC32 标准包结构，生成最小可用工作簿：
//! `[Content_Types].xml` / `_rels/.rels` / `xl/workbook.xml` / `xl/_rels/workbook.xml.rels` / `xl/worksheets/sheet1.xml`。
//! 单元格支持内联字符串（inlineStr）与数值，供报表中心直接下载 `.xlsx`。

/// XLSX 单元格内容。
#[derive(Debug, Clone)]
pub enum Cell {
    /// 文本（内联字符串）
    Text(String),
    /// 数值（调用方保证是合法数字文本，如 `48.03`）
    Number(String),
    /// 空单元格
    Empty,
}

impl Cell {
    pub fn from_text(text: impl Into<String>) -> Self {
        Cell::Text(text.into())
    }
}

/// 标准 CRC32（IEEE 802.3，多项式 0xEDB88320）。
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 不允许的控制字符直接丢弃，保留制表符/换行/回车
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// 0 → A，25 → Z，26 → AA。
fn column_letter(mut index: usize) -> String {
    let mut name = String::new();
    index += 1;
    while index > 0 {
        let rem = (index - 1) % 26;
        name.insert(0, (b'A' + rem as u8) as char);
        index = (index - 1) / 26;
    }
    name
}

fn sanitize_sheet_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|ch| !matches!(ch, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Report".to_string()
    } else {
        trimmed.chars().take(31).collect()
    }
}

fn build_sheet_xml(sheet_name: &str, columns: &[String], rows: &[Vec<Cell>]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    let header_row = 1usize;
    xml.push_str(&format!("<row r=\"{header_row}\">"));
    for (idx, column) in columns.iter().enumerate() {
        xml.push_str(&format!(
            "<c r=\"{}{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            column_letter(idx),
            header_row,
            xml_escape(column)
        ));
    }
    xml.push_str("</row>");
    for (row_idx, row) in rows.iter().enumerate() {
        let excel_row = row_idx + 2;
        xml.push_str(&format!("<row r=\"{excel_row}\">"));
        for (col_idx, cell) in row.iter().enumerate() {
            let reference = format!("{}{}", column_letter(col_idx), excel_row);
            match cell {
                Cell::Text(text) => {
                    xml.push_str(&format!(
                        "<c r=\"{reference}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                        xml_escape(text)
                    ));
                }
                Cell::Number(number) => {
                    xml.push_str(&format!("<c r=\"{reference}\"><v>{}</v></c>", xml_escape(number)));
                }
                Cell::Empty => {}
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    // 保留工作表名称参数（用于 workbook.xml，避免未使用告警）
    let _ = sheet_name;
    xml
}

fn build_workbook_xml(sheet_name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        xml_escape(sheet_name)
    )
}

const CONTENT_TYPES_XML: &str =
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
     <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
     <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
     <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
     <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
     <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
     </Types>";

const ROOT_RELS_XML: &str =
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
     <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
     </Relationships>";

const WORKBOOK_RELS_XML: &str =
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
     <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
     </Relationships>";

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

struct ZipEntry {
    name: String,
    data: Vec<u8>,
    crc: u32,
    offset: u32,
}

fn write_zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut written: Vec<ZipEntry> = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let name_bytes = name.as_bytes();
        // local file header
        push_u32(&mut out, 0x0403_4b50);
        push_u16(&mut out, 20); // version needed
        push_u16(&mut out, 0x0800); // UTF-8 文件名
        push_u16(&mut out, 0); // stored
        push_u16(&mut out, 0); // mod time
        push_u16(&mut out, 0x0021); // mod date 1980-01-01
        push_u32(&mut out, crc);
        push_u32(&mut out, data.len() as u32);
        push_u32(&mut out, data.len() as u32);
        push_u16(&mut out, name_bytes.len() as u16);
        push_u16(&mut out, 0); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        written.push(ZipEntry {
            name: name.clone(),
            data: data.clone(),
            crc,
            offset,
        });
    }
    let cd_offset = out.len() as u32;
    for entry in &written {
        let name_bytes = entry.name.as_bytes();
        // central directory header
        push_u32(&mut out, 0x0201_4b50);
        push_u16(&mut out, 20); // version made by
        push_u16(&mut out, 20); // version needed
        push_u16(&mut out, 0x0800);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0x0021);
        push_u32(&mut out, entry.crc);
        push_u32(&mut out, entry.data.len() as u32);
        push_u32(&mut out, entry.data.len() as u32);
        push_u16(&mut out, name_bytes.len() as u16);
        push_u16(&mut out, 0); // extra
        push_u16(&mut out, 0); // comment
        push_u16(&mut out, 0); // disk start
        push_u16(&mut out, 0); // internal attrs
        push_u32(&mut out, 0); // external attrs
        push_u32(&mut out, entry.offset);
        out.extend_from_slice(name_bytes);
    }
    let cd_size = out.len() as u32 - cd_offset;
    // end of central directory
    push_u32(&mut out, 0x0605_4b50);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, written.len() as u16);
    push_u16(&mut out, written.len() as u16);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);
    out
}

/// 构建单工作表 XLSX 字节流。
pub fn build_workbook(sheet_name: &str, columns: &[String], rows: &[Vec<Cell>]) -> Vec<u8> {
    let safe_name = sanitize_sheet_name(sheet_name);
    let sheet_xml = build_sheet_xml(&safe_name, columns, rows);
    let workbook_xml = build_workbook_xml(&safe_name);
    let entries: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".to_string(), CONTENT_TYPES_XML.as_bytes().to_vec()),
        ("_rels/.rels".to_string(), ROOT_RELS_XML.as_bytes().to_vec()),
        ("xl/workbook.xml".to_string(), workbook_xml.into_bytes()),
        ("xl/_rels/workbook.xml.rels".to_string(), WORKBOOK_RELS_XML.as_bytes().to_vec()),
        ("xl/worksheets/sheet1.xml".to_string(), sheet_xml.into_bytes()),
    ];
    write_zip(&entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_standard_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn workbook_contains_required_parts_and_cells() {
        let columns = vec!["名称".to_string(), "数量".to_string(), "金额".to_string()];
        let rows = vec![
            vec![Cell::Text("轴承<A&B>".to_string()), Cell::Number("2".to_string()), Cell::Number("42.5".to_string())],
            vec![Cell::Empty, Cell::Text("x".to_string()), Cell::Empty],
        ];
        let bytes = build_workbook("报表/测试", &columns, &rows);
        assert!(bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("[Content_Types].xml"));
        assert!(text.contains("xl/workbook.xml"));
        assert!(text.contains("xl/worksheets/sheet1.xml"));
        assert!(text.contains("<t xml:space=\"preserve\">名称</t>"));
        assert!(text.contains("轴承&lt;A&amp;B&gt;"));
        assert!(text.contains("<v>42.5</v>"));
        assert!(text.contains("r=\"A1\""));
        assert!(text.contains("r=\"C2\""));
        // 应清理工作表名中的非法字符
        assert!(text.contains("name=\"报表测试\""));
        // 5 个中央目录条目
        let cd_count = bytes.windows(4).filter(|w| *w == [0x50, 0x4b, 0x01, 0x02]).count();
        assert_eq!(cd_count, 5);
    }

    #[test]
    fn column_letters_and_sheet_name() {
        assert_eq!(column_letter(0), "A");
        assert_eq!(column_letter(25), "Z");
        assert_eq!(column_letter(26), "AA");
        assert_eq!(sanitize_sheet_name(""), "Report");
        assert_eq!(sanitize_sheet_name("a:b*c?d/e[f]"), "abcdef");
    }
}
