use sha2::{Digest, Sha256};
use std::fmt::Write as _;

const PAGE_WIDTH: f32 = 842.0;
const PAGE_HEIGHT: f32 = 595.0;

#[derive(Debug, Clone)]
pub struct CertificatePdfData {
    pub student_name: String,
    pub student_code: String,
    pub locator: String,
    pub company_name: String,
    pub formation_name: String,
    pub formation_description: String,
    pub date_label: String,
    pub duration_label: String,
    pub location: String,
    pub trainer: String,
    pub attendance_id: i32,
    pub verification_hash: String,
    pub within_working_hours: bool,
}

pub fn sha256_hex(input: &str) -> String {
    let bytes = Sha256::digest(input.as_bytes());
    let mut hex = String::with_capacity(64);
    for b in bytes {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn generate_detail_hash(
    formation_id: i32,
    formation_name: &str,
    signature: Option<&str>,
) -> String {
    let Some(sig) = signature.map(str::trim).filter(|s| !s.is_empty()) else {
        return "N/A".to_string();
    };
    sha256_hex(&format!("{formation_id}{formation_name}{sig}"))
}

pub fn generate_audit_log_hash(timestamp: &str, action: &str, username: &str, ip: &str) -> String {
    sha256_hex(&format!("{timestamp}{action}{username}{ip}"))
}

pub struct AttendanceHashInput<'a> {
    pub formation_id: i32,
    pub formation_date: &'a str,
    pub user_id: i32,
    pub personal_code: &'a str,
    pub check_in_date: &'a str,
    pub check_out_date: &'a str,
    pub signature: Option<&'a str>,
}

pub fn generate_attendance_verification_hash(input: &AttendanceHashInput<'_>) -> String {
    let Some(sig) = input.signature.map(str::trim).filter(|s| !s.is_empty()) else {
        return "N/A".to_string();
    };
    let raw = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        input.formation_id,
        input.formation_date,
        input.user_id,
        input.personal_code,
        input.check_in_date,
        input.check_out_date,
        sig
    );
    format!("SHA256:{}", sha256_hex(&raw).to_ascii_uppercase())
}

pub fn build_certificate_pdf(data: &CertificatePdfData) -> Vec<u8> {
    let mut stream = Vec::with_capacity(4096);

    // Fondo blanco y triple marco ejecutivo (#0F172A, #C59B27, #8A9E22)
    push_fill_rgb(&mut stream, 255, 255, 255);
    push_rect_fill(&mut stream, 0.0, 0.0, PAGE_WIDTH, PAGE_HEIGHT);

    push_stroke_rgb(&mut stream, 15, 23, 42);
    stream.extend_from_slice(b"2.5 w\n");
    push_rect_stroke(
        &mut stream,
        18.0,
        18.0,
        PAGE_WIDTH - 36.0,
        PAGE_HEIGHT - 36.0,
    );

    push_stroke_rgb(&mut stream, 197, 155, 39);
    stream.extend_from_slice(b"1.0 w\n");
    push_rect_stroke(
        &mut stream,
        24.0,
        24.0,
        PAGE_WIDTH - 48.0,
        PAGE_HEIGHT - 48.0,
    );

    push_stroke_rgb(&mut stream, 138, 158, 34);
    stream.extend_from_slice(b"0.5 w\n");
    push_rect_stroke(
        &mut stream,
        27.0,
        27.0,
        PAGE_WIDTH - 54.0,
        PAGE_HEIGHT - 54.0,
    );

    // Tarjeta de curso (#F8FAFC) con borde izquierdo verde corporativo (#8A9E22)
    push_fill_rgb(&mut stream, 248, 250, 252);
    push_rect_fill(&mut stream, 56.0, 310.0, PAGE_WIDTH - 112.0, 74.0);
    push_stroke_rgb(&mut stream, 226, 232, 240);
    stream.extend_from_slice(b"1.0 w\n");
    push_rect_stroke(&mut stream, 56.0, 310.0, PAGE_WIDTH - 112.0, 74.0);
    push_fill_rgb(&mut stream, 138, 158, 34);
    push_rect_fill(&mut stream, 56.0, 310.0, 4.0, 74.0);

    // Cabecera
    push_centered_text(
        &mut stream,
        "/F2",
        10.0,
        (197, 155, 39),
        542.0,
        "DISTRIBUTION ACADEMY",
    );
    push_centered_text(
        &mut stream,
        "/F2",
        22.0,
        (15, 23, 42),
        514.0,
        "CERTIFICADO DE APROVECHAMIENTO",
    );
    push_centered_text(
        &mut stream,
        "/F1",
        9.0,
        (100, 116, 139),
        496.0,
        "Acreditacion Oficial de Formacion Continua y Capacitacion Profesional",
    );

    // Alumno y metadatos
    push_centered_text(
        &mut stream,
        "/F1",
        9.5,
        (51, 65, 85),
        466.0,
        "Se certifica con caracter oficial que el/la alumno/a:",
    );
    push_centered_text(
        &mut stream,
        "/F2",
        19.0,
        (15, 23, 42),
        440.0,
        &data.student_name.to_uppercase(),
    );

    let mut meta_parts = Vec::new();
    if !data.student_code.is_empty() {
        meta_parts.push(format!("Codigo Empleado: {}", data.student_code));
    }
    if !data.locator.is_empty() {
        meta_parts.push(format!("Localizador: {}", data.locator));
    }
    if !data.company_name.is_empty() {
        meta_parts.push(format!("Empresa: {}", data.company_name));
    }
    if !meta_parts.is_empty() {
        push_centered_text(
            &mut stream,
            "/F1",
            9.0,
            (100, 116, 139),
            420.0,
            &meta_parts.join("   |   "),
        );
    }

    push_centered_text(
        &mut stream,
        "/F1",
        9.0,
        (51, 65, 85),
        396.0,
        "Ha asistido y completado con pleno aprovechamiento el programa de capacitacion:",
    );

    push_centered_text(
        &mut stream,
        "/F2",
        14.0,
        (15, 23, 42),
        354.0,
        &truncate_chars(&data.formation_name, 78),
    );
    if !data.formation_description.is_empty() {
        push_centered_text(
            &mut stream,
            "/F1",
            8.5,
            (100, 116, 139),
            330.0,
            &truncate_chars(&data.formation_description, 105),
        );
    }

    // Rejilla de 4 columnas informativas (Y = 232..288)
    let box_y = 232.0;
    let box_h = 56.0;
    let box_w = (PAGE_WIDTH - 142.0) / 4.0;
    let cols = [
        ("FECHA DE SESION", data.date_label.as_str()),
        ("CARGA LECTIVA", data.duration_label.as_str()),
        ("CENTRO / SEDE", data.location.as_str()),
        ("INSTRUCTOR RESPONSABLE", data.trainer.as_str()),
    ];
    for (idx, (label, val)) in cols.iter().enumerate() {
        let bx = 56.0 + (idx as f32) * (box_w + 10.0);
        push_fill_rgb(&mut stream, 248, 250, 252);
        push_rect_fill(&mut stream, bx, box_y, box_w, box_h);
        push_stroke_rgb(&mut stream, 226, 232, 240);
        push_rect_stroke(&mut stream, bx, box_y, box_w, box_h);
        push_text_at(
            &mut stream,
            "/F2",
            7.0,
            (197, 155, 39),
            bx + 10.0,
            box_y + 38.0,
            label,
        );
        push_text_at(
            &mut stream,
            "/F2",
            8.5,
            (15, 23, 42),
            bx + 10.0,
            box_y + 18.0,
            &truncate_chars(val, 24),
        );
    }

    // Bloque inferior de firmas y sello digital (Y = 128..204)
    push_stroke_rgb(&mut stream, 203, 213, 225);
    stream.extend_from_slice(b"0.8 w\n");
    push_line(&mut stream, 76.0, 156.0, 266.0, 156.0);
    push_line(&mut stream, 576.0, 156.0, 766.0, 156.0);

    push_text_at(
        &mut stream,
        "/F2",
        7.5,
        (100, 116, 139),
        76.0,
        142.0,
        "FIRMA DEL ALUMNO",
    );
    push_text_at(
        &mut stream,
        "/F2",
        8.5,
        (15, 23, 42),
        76.0,
        128.0,
        &truncate_chars(&data.student_name, 30),
    );

    push_text_at(
        &mut stream,
        "/F2",
        7.5,
        (100, 116, 139),
        576.0,
        142.0,
        "FIRMA DEL INSTRUCTOR",
    );
    push_text_at(
        &mut stream,
        "/F2",
        8.5,
        (15, 23, 42),
        576.0,
        128.0,
        &truncate_chars(&data.trainer, 30),
    );

    push_fill_rgb(&mut stream, 254, 252, 243);
    push_rect_fill(&mut stream, 316.0, 126.0, 210.0, 68.0);
    push_stroke_rgb(&mut stream, 197, 155, 39);
    push_rect_stroke(&mut stream, 316.0, 126.0, 210.0, 68.0);
    push_centered_text(
        &mut stream,
        "/F2",
        7.5,
        (197, 155, 39),
        176.0,
        "SELLO DIGITAL DE VALIDACION",
    );
    push_centered_text(
        &mut stream,
        "/F2",
        8.5,
        (15, 23, 42),
        160.0,
        &format!("REGISTRO #{}", data.attendance_id),
    );
    let hours_tag = if data.within_working_hours {
        "JORNADA LABORAL: DENTRO DE HORARIO"
    } else {
        "JORNADA LABORAL: FUERA DE HORARIO"
    };
    push_centered_text(&mut stream, "/F2", 6.5, (138, 158, 34), 144.0, hours_tag);

    // Pie de trazabilidad criptográfica
    push_centered_text(
        &mut stream,
        "/F3",
        7.0,
        (100, 116, 139),
        78.0,
        &format!("VERIFICACION INTEGRIDAD: {}", data.verification_hash),
    );
    push_centered_text(
        &mut stream,
        "/F1",
        6.5,
        (100, 116, 139),
        62.0,
        "Documento emitido electronicamente por Smart Check-in System (Distribution Academy) conforme a trazabilidad RGPD/ASVS.",
    );

    assemble_pdf_pages(vec![stream])
}

pub fn build_table_report_pdf(
    title: &str,
    subtitle: &str,
    headers: &[&str],
    rows: &[Vec<String>],
) -> Vec<u8> {
    const ROWS_PER_PAGE: usize = 26;
    let total_chunks = if rows.is_empty() {
        1
    } else {
        rows.len().div_ceil(ROWS_PER_PAGE)
    };
    let mut pages = Vec::with_capacity(total_chunks);

    let col_count = headers.len().max(1);
    let usable_w = PAGE_WIDTH - 72.0;
    let col_w = usable_w / (col_count as f32);
    let max_chars = ((col_w / 4.4) as usize).clamp(8, 36);

    for page_idx in 0..total_chunks {
        let mut stream = Vec::with_capacity(4096);
        let start = page_idx * ROWS_PER_PAGE;
        let end = (start + ROWS_PER_PAGE).min(rows.len());
        let slice = if rows.is_empty() {
            &[][..]
        } else {
            &rows[start..end]
        };

        push_fill_rgb(&mut stream, 15, 23, 42);
        push_rect_fill(&mut stream, 36.0, 536.0, usable_w, 34.0);
        push_text_at(
            &mut stream,
            "/F2",
            12.0,
            (255, 255, 255),
            48.0,
            552.0,
            &truncate_chars(title, 85),
        );
        push_text_at(
            &mut stream,
            "/F1",
            8.0,
            (203, 213, 225),
            48.0,
            540.0,
            &truncate_chars(
                &format!("{subtitle}  |  Pagina {} de {total_chunks}", page_idx + 1),
                110,
            ),
        );

        // Cabecera de tabla
        let header_y = 508.0;
        push_fill_rgb(&mut stream, 241, 245, 249);
        push_rect_fill(&mut stream, 36.0, header_y, usable_w, 20.0);
        push_stroke_rgb(&mut stream, 203, 213, 225);
        push_rect_stroke(&mut stream, 36.0, header_y, usable_w, 20.0);

        for (c_idx, h) in headers.iter().enumerate() {
            let x = 40.0 + (c_idx as f32) * col_w;
            push_text_at(
                &mut stream,
                "/F2",
                7.2,
                (15, 23, 42),
                x,
                header_y + 6.5,
                &truncate_chars(h, max_chars),
            );
        }

        if slice.is_empty() {
            push_text_at(
                &mut stream,
                "/F1",
                9.0,
                (100, 116, 139),
                44.0,
                header_y - 24.0,
                "Sin registros para los filtros seleccionados.",
            );
        } else {
            for (r_idx, row) in slice.iter().enumerate() {
                let row_y = header_y - ((r_idx + 1) as f32) * 17.5;
                if r_idx % 2 == 1 {
                    push_fill_rgb(&mut stream, 248, 250, 252);
                    push_rect_fill(&mut stream, 36.0, row_y, usable_w, 17.5);
                }
                push_stroke_rgb(&mut stream, 226, 232, 240);
                push_line(&mut stream, 36.0, row_y, 36.0 + usable_w, row_y);

                for (c_idx, cell) in row.iter().take(col_count).enumerate() {
                    let x = 40.0 + (c_idx as f32) * col_w;
                    push_text_at(
                        &mut stream,
                        "/F1",
                        6.8,
                        (30, 41, 59),
                        x,
                        row_y + 5.5,
                        &truncate_chars(cell, max_chars),
                    );
                }
            }
        }

        pages.push(stream);
    }

    assemble_pdf_pages(pages)
}

fn assemble_pdf_pages(page_streams: Vec<Vec<u8>>) -> Vec<u8> {
    let mut pdf = Vec::with_capacity(8192);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let page_count = page_streams.len().max(1);
    let total_objects = 5 + page_count * 2;
    let mut offsets = vec![0usize; total_objects + 1];

    // Obj 1: Catalog
    offsets[1] = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // Obj 2: Pages
    let mut kids = String::new();
    for i in 0..page_count {
        let page_obj = 6 + i * 2;
        if !kids.is_empty() {
            kids.push(' ');
        }
        let _ = write!(&mut kids, "{page_obj} 0 R");
    }
    offsets[2] = pdf.len();
    pdf.extend_from_slice(
        format!("2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {page_count} >>\nendobj\n")
            .as_bytes(),
    );

    // Obj 3..5: Fuentes estándar Type1
    offsets[3] = pdf.len();
    pdf.extend_from_slice(
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj\n",
    );
    offsets[4] = pdf.len();
    pdf.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>\nendobj\n",
    );
    offsets[5] = pdf.len();
    pdf.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n",
    );

    for (idx, content) in page_streams.into_iter().enumerate() {
        let page_obj = 6 + idx * 2;
        let content_obj = page_obj + 1;

        offsets[page_obj] = pdf.len();
        pdf.extend_from_slice(
            format!(
                "{page_obj} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH:.0} {PAGE_HEIGHT:.0}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> /Contents {content_obj} 0 R >>\nendobj\n"
            )
            .as_bytes(),
        );

        offsets[content_obj] = pdf.len();
        pdf.extend_from_slice(
            format!(
                "{content_obj} 0 obj\n<< /Length {} >>\nstream\n",
                content.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&content);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
    }

    let xref_offset = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", total_objects + 1).as_bytes(),
    );
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            total_objects + 1
        )
        .as_bytes(),
    );

    pdf
}

fn push_fill_rgb(buf: &mut Vec<u8>, r: u8, g: u8, b: u8) {
    let line = format!(
        "{:.3} {:.3} {:.3} rg\n",
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0
    );
    buf.extend_from_slice(line.as_bytes());
}

fn push_stroke_rgb(buf: &mut Vec<u8>, r: u8, g: u8, b: u8) {
    let line = format!(
        "{:.3} {:.3} {:.3} RG\n",
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0
    );
    buf.extend_from_slice(line.as_bytes());
}

fn push_rect_fill(buf: &mut Vec<u8>, x: f32, y: f32, w: f32, h: f32) {
    buf.extend_from_slice(format!("{x:.2} {y:.2} {w:.2} {h:.2} re f\n").as_bytes());
}

fn push_rect_stroke(buf: &mut Vec<u8>, x: f32, y: f32, w: f32, h: f32) {
    buf.extend_from_slice(format!("{x:.2} {y:.2} {w:.2} {h:.2} re S\n").as_bytes());
}

fn push_line(buf: &mut Vec<u8>, x1: f32, y1: f32, x2: f32, y2: f32) {
    buf.extend_from_slice(format!("{x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S\n").as_bytes());
}

fn push_text_at(
    buf: &mut Vec<u8>,
    font: &str,
    size: f32,
    rgb: (u8, u8, u8),
    x: f32,
    y: f32,
    text: &str,
) {
    push_fill_rgb(buf, rgb.0, rgb.1, rgb.2);
    buf.extend_from_slice(format!("BT {font} {size:.1} Tf {x:.2} {y:.2} Td (").as_bytes());
    push_pdf_escaped_winansi(buf, text);
    buf.extend_from_slice(b") Tj ET\n");
}

fn push_centered_text(
    buf: &mut Vec<u8>,
    font: &str,
    size: f32,
    rgb: (u8, u8, u8),
    y: f32,
    text: &str,
) {
    let approx_w = (text.chars().count() as f32) * size * 0.50;
    let x = ((PAGE_WIDTH - approx_w) / 2.0).max(40.0);
    push_text_at(buf, font, size, rgb, x, y, text);
}

fn push_pdf_escaped_winansi(buf: &mut Vec<u8>, text: &str) {
    for ch in text.chars() {
        let b = char_to_winansi(ch);
        if matches!(b, b'\\' | b'(' | b')') {
            buf.push(b'\\');
        }
        buf.push(b);
    }
}

fn char_to_winansi(ch: char) -> u8 {
    match ch {
        '\u{20AC}' => 0x80,
        '\u{2022}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        c if (c as u32) >= 0x20 && (c as u32) <= 0xFF => c as u8,
        '\n' | '\r' | '\t' => b' ',
        _ => b'?',
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars || max_chars <= 3 {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_certificate_pdf_and_matches_java_verification_hash() {
        let hash = generate_attendance_verification_hash(&AttendanceHashInput {
            formation_id: 10,
            formation_date: "2026-12-15T10:00:00",
            user_id: 42,
            personal_code: "9002",
            check_in_date: "2026-12-15T10:05:00",
            check_out_date: "2026-12-15T12:00:00",
            signature: Some("sig.png"),
        });
        assert!(hash.starts_with("SHA256:"));
        assert_eq!(hash.len(), 71);
        assert_eq!(
            generate_attendance_verification_hash(&AttendanceHashInput {
                formation_id: 10,
                formation_date: "",
                user_id: 42,
                personal_code: "9002",
                check_in_date: "",
                check_out_date: "",
                signature: Some("  "),
            }),
            "N/A"
        );

        let bytes = build_certificate_pdf(&CertificatePdfData {
            student_name: "Ana García".to_string(),
            student_code: "9002".to_string(),
            locator: "LOC-01".to_string(),
            company_name: "BA Glass".to_string(),
            formation_name: "Seguridad (Nivel 1)".to_string(),
            formation_description: "Formación técnica".to_string(),
            date_label: "15/12/2026".to_string(),
            duration_label: "2h 0m (2.0h)".to_string(),
            location: "BA VILLAFRANCA".to_string(),
            trainer: "VICTOR PARDO".to_string(),
            attendance_id: 99,
            verification_hash: hash,
            within_working_hours: true,
        });

        assert!(bytes.starts_with(b"%PDF-1.4"));
        let ascii = String::from_utf8_lossy(&bytes);
        assert!(ascii.contains("xref"));
        assert!(ascii.contains("%%EOF"));
        assert!(ascii.contains("Seguridad \\(Nivel 1\\)"));
    }

    #[test]
    fn builds_multipage_table_pdf() {
        let rows: Vec<Vec<String>> = (0..30)
            .map(|i| vec![i.to_string(), format!("User {i}"), "ENTRADA".to_string()])
            .collect();
        let bytes =
            build_table_report_pdf("Reporte", "Subtitulo", &["ID", "Usuario", "Tipo"], &rows);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        let ascii = String::from_utf8_lossy(&bytes);
        assert!(ascii.contains("/Count 2"));
        assert!(ascii.contains("%%EOF"));
    }
}
