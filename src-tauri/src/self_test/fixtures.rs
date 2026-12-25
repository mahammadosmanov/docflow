//! Invented files for the release test. No operator document is ever used.

use std::{fs::File, io::Write, path::Path};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::ocr::{image_pdf_from_png, render_first_page_png};

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const OFFICE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const SHEET_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";

pub(super) const DISCIPLINES: [&str; 4] = ["CIV", "MEC", "ELE", "PRC"];

pub(super) fn code(discipline: &str, number: u32) -> String {
    format!("AZE-SUN-INT-QMS-RFI-{discipline}-{number:04}")
}

/// An image-only cover page, as a scanner makes it.
pub(super) fn write_scanned_cover(
    folder: &Path,
    name: &str,
    work: &Path,
    code: &str,
) -> Result<(), String> {
    let text = work.join(format!("{name}.text.pdf"));
    let image = work.join(format!("{name}.png"));
    crate::smoke::write_lines_pdf(
        &text,
        &[
            "SUNRISE PROJECT",
            "INTEC ENERGY SOLUTIONS",
            "REQUEST FOR INSPECTION (RFI)",
            &format!("RFI No: {code}"),
            "FOR THE ATTENTION OF: INSPECTOR",
            "DISCIPLINE: TEST",
        ],
    )?;
    render_first_page_png(&text, &image, 300)?;
    image_pdf_from_png(&image, &folder.join(name))
}

fn write_package(path: &Path, parts: &[(String, String)]) -> Result<(), String> {
    let failed = |error: &dyn std::fmt::Display| format!("fixture package: {error}");
    let mut writer = ZipWriter::new(File::create(path).map_err(|error| failed(&error))?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in parts {
        writer
            .start_file(name.as_str(), options)
            .map_err(|error| failed(&error))?;
        writer
            .write_all(content.as_bytes())
            .map_err(|error| failed(&error))?;
    }
    writer.finish().map(|_| ()).map_err(|error| failed(&error))
}

pub(super) fn write_docx(path: &Path, text: &str) -> Result<(), String> {
    write_package(
        path,
        &[
            (
                "[Content_Types].xml".to_string(),
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string(),
            ),
            (
                "_rels/.rels".to_string(),
                format!(r#"<Relationships xmlns="{PACKAGE_REL}"><Relationship Id="rId1" Type="{OFFICE_REL}/officeDocument" Target="word/document.xml"/></Relationships>"#),
            ),
            (
                "word/document.xml".to_string(),
                format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>"#),
            ),
        ],
    )
}

/// A workbook that desktop Excel opens without a repair prompt.
fn write_workbook(path: &Path, sheets: &[(&str, String)]) -> Result<(), String> {
    let mut parts = Vec::new();
    let mut overrides = String::new();
    let mut entries = String::new();
    let mut relationships = String::new();
    for (index, (name, worksheet)) in sheets.iter().enumerate() {
        let number = index + 1;
        overrides.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{number}.xml" ContentType="{SHEET_TYPE}.worksheet+xml"/>"#
        ));
        entries.push_str(&format!(
            r#"<sheet name="{name}" sheetId="{number}" r:id="rId{number}"/>"#
        ));
        relationships.push_str(&format!(
            r#"<Relationship Id="rId{number}" Type="{OFFICE_REL}/worksheet" Target="worksheets/sheet{number}.xml"/>"#
        ));
        parts.push((
            format!("xl/worksheets/sheet{number}.xml"),
            worksheet.clone(),
        ));
    }
    let styles_id = sheets.len() + 1;
    relationships.push_str(&format!(
        r#"<Relationship Id="rId{styles_id}" Type="{OFFICE_REL}/styles" Target="styles.xml"/>"#
    ));
    // Style 2 is a date and style 3 a time; the others are text cells.
    let formats = (0..11)
        .map(|style| {
            let number_format = match style {
                2 => 14,
                3 => 20,
                _ => 0,
            };
            format!(
                r#"<xf numFmtId="{number_format}" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>"#
            )
        })
        .collect::<String>();
    parts.extend([
        (
            "[Content_Types].xml".to_string(),
            format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{SHEET_TYPE}.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="{SHEET_TYPE}.styles+xml"/>{overrides}</Types>"#),
        ),
        (
            "_rels/.rels".to_string(),
            format!(r#"<Relationships xmlns="{PACKAGE_REL}"><Relationship Id="rId1" Type="{OFFICE_REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#),
        ),
        (
            "xl/workbook.xml".to_string(),
            format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{MAIN}" xmlns:r="{OFFICE_REL}"><sheets>{entries}</sheets></workbook>"#),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            format!(r#"<Relationships xmlns="{PACKAGE_REL}">{relationships}</Relationships>"#),
        ),
        (
            "xl/styles.xml".to_string(),
            format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="{MAIN}"><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="11">{formats}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#),
        ),
    ]);
    write_package(path, &parts)
}

fn text(reference: &str, value: &str, style: u32) -> String {
    format!(r#"<c r="{reference}" s="{style}" t="inlineStr"><is><t>{value}</t></is></c>"#)
}

fn number(reference: &str, value: &str, style: u32) -> String {
    format!(r#"<c r="{reference}" s="{style}"><v>{value}</v></c>"#)
}

fn row(number: u32, cells: &[String]) -> String {
    format!(r#"<row r="{number}">{}</row>"#, cells.concat())
}

fn worksheet(rows: &[String]) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{MAIN}"><sheetData>{}</sheetData></worksheet>"#,
        rows.concat()
    )
}

const ITP: &str = "AZE˗SUN˗INT˗QMS˗ITP˗CIV˗0005";

/// An RFI Log with one CIV record (0007) and the lookup sheet that its formulas use.
pub(super) fn write_rfi_log(path: &Path) -> Result<(), String> {
    let header = [
        "RFI No.",
        "ITP No:",
        "Item No.",
        "INSPECTION DESCRIPTION",
        "FORMS",
        "TAG NO",
        "AREA",
        "DATE OF ISSUE",
        "INSPECTION DATE",
        "EXPIRY DATE",
        "INSPECTION START TIME",
        "INSP. TYPE AZFEN",
        "INSP. TYPE INTEC",
        "Inspection Location",
        "SUBCONTRACTOR",
        "Inspection Status",
        "RFI VALIDITY",
    ]
    .iter()
    .zip('A'..='Q')
    .map(|(value, column)| text(&format!("{column}9"), value, 1))
    .collect::<Vec<_>>();
    let record = [
        text("A10", &code("CIV", 7), 4),
        text("B10", ITP, 5),
        text("C10", "CIV-5.2.1", 6),
        text("D10", "Civil description", 9),
        text("E10", "CON-CIV-001", 10),
        text("F10", "N12", 7),
        text("G10", "North Site", 7),
        number("H10", "46258", 2),
        number("I10", "46260", 2),
        number("K10", "0.729166666666667", 3),
        text("L10", "H", 8),
        text("M10", "W", 8),
        text("N10", "N3", 7),
        text("O10", "AZFEN", 7),
    ];
    let prepared = [
        r#"<c r="D11" s="9" t="str"><f>IFERROR(VLOOKUP(C11,Sheet1!K:L,2,0),"")</f><v></v></c>"#
            .to_string(),
        r#"<c r="E11" s="10"/>"#.to_string(),
    ];
    let lookup = [
        row(
            1,
            &[
                text("B1", ITP, 1),
                text("K1", "Item", 1),
                text("L1", "Description", 1),
                text("M1", "Forms", 1),
                text("N1", "Item", 1),
                text("O1", "AZFEN", 1),
                text("P1", "Item", 1),
                text("Q1", "INTEC", 1),
            ],
        ),
        row(
            2,
            &[
                text("K2", "CIV-5.2.1", 1),
                text("L2", "Civil description", 1),
                text("M2", "CON-CIV-001", 1),
                text("N2", "CIV-5.2.1", 1),
                text("O2", "H", 1),
                text("P2", "CIV-5.2.1", 1),
                text("Q2", "W", 1),
            ],
        ),
    ];
    write_workbook(
        path,
        &[
            (
                "CIV",
                worksheet(&[
                    row(9, &header),
                    row(10, &record),
                    row(11, &prepared),
                    // Marks the end of the rows prepared for new records.
                    row(30, &[r#"<c r="Q30" s="1"/>"#.to_string()]),
                ]),
            ),
            ("Sheet1", worksheet(&lookup)),
        ],
    )
}

/// An RFI Log with one completed CIV record that belongs to two Follow Up rows.
pub(super) fn write_follow_up_source(path: &Path) -> Result<(), String> {
    let header = row(
        9,
        &[
            text("A9", "RFI No.", 1),
            text("D9", "ITP No:", 1),
            text("E9", "Item No.", 1),
            text("F9", "Tag No", 1),
            text("G9", "Area", 1),
            text("N9", "Inspection Location", 1),
            text("T9", "Inspection Status", 1),
            text("V9", "Remarks", 1),
        ],
    );
    let record = row(
        10,
        &[
            text("A10", &code("CIV", 41), 4),
            text("D10", "AZE-SUN-INT-QMS-ITP-CIV-0002", 4),
            text("E10", "CIV-2.1.5", 4),
            text("F10", "S14,S15", 4),
            text("G10", "Zone 1", 4),
            text("N10", "N1", 4),
            text("T10", "Completed", 4),
            text("V10", "", 4),
        ],
    );
    write_workbook(
        path,
        &[
            ("CIV", worksheet(&[header.clone(), record])),
            ("MEC", worksheet(std::slice::from_ref(&header))),
            ("ELE", worksheet(&[header])),
            ("PRC", worksheet(&[])),
        ],
    )
}

pub(super) fn write_follow_up_target(path: &Path) -> Result<(), String> {
    let mut rows = vec![row(
        1,
        &[
            text("B1", "Area", 1),
            text("C1", "RFI No.", 1),
            text("D1", "STATUS", 1),
        ],
    )];
    for (number, area) in [(2, "S14"), (3, "S15")] {
        rows.push(row(
            number,
            &[
                text(&format!("B{number}"), area, 4),
                text(&format!("C{number}"), "", 4),
                text(&format!("D{number}"), "", 4),
            ],
        ));
    }
    write_workbook(path, &[("CIV", worksheet(&rows))])
}
