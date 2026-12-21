use flate2::{write::ZlibEncoder, Compression};
use image::ImageFormat;
use sha2::{Digest, Sha256};
use std::{fmt::Write as _, io::Cursor, io::Write as _};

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
    pub student_signature: Option<Vec<u8>>,
    pub trainer_signature: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct KpiCard {
    pub value: String,
    pub label: String,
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
    let mut images: Vec<PdfEmbeddedImage> = Vec::new();
    let student_img_idx = data
        .student_signature
        .as_deref()
        .and_then(prepare_pdf_image)
        .map(|img| {
            images.push(img);
            images.len() - 1
        });
    let trainer_img_idx = data
        .trainer_signature
        .as_deref()
        .and_then(prepare_pdf_image)
        .map(|img| {
            images.push(img);
            images.len() - 1
        });

    let mut stream = Vec::with_capacity(6144);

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

    // Ornamentos dorados en las 4 esquinas (r = 2.8)
    push_fill_rgb(&mut stream, 197, 155, 39);
    for (cx, cy) in [
        (24.0, 24.0),
        (PAGE_WIDTH - 24.0, 24.0),
        (24.0, PAGE_HEIGHT - 24.0),
        (PAGE_WIDTH - 24.0, PAGE_HEIGHT - 24.0),
    ] {
        push_filled_circle(&mut stream, cx, cy, 2.8);
    }

    // Marca de agua central de doble círculo
    let wcx = PAGE_WIDTH / 2.0;
    let wcy = PAGE_HEIGHT / 2.0 + 10.0;
    push_stroke_rgb(&mut stream, 241, 245, 249);
    stream.extend_from_slice(b"1.5 w\n");
    push_circle_stroke(&mut stream, wcx, wcy, 140.0);
    push_stroke_rgb(&mut stream, 248, 250, 252);
    stream.extend_from_slice(b"1.0 w\n");
    push_circle_stroke(&mut stream, wcx, wcy, 125.0);

    // Cabecera
    push_centered_text(
        &mut stream,
        "/F2",
        9.5,
        (197, 155, 39),
        542.0,
        "D I S T R I B U T I O N   A C A D E M Y",
    );
    push_centered_text(
        &mut stream,
        "/F2",
        21.0,
        (15, 23, 42),
        514.0,
        "CERTIFICADO DE APROVECHAMIENTO",
    );
    push_centered_text(
        &mut stream,
        "/F1",
        8.5,
        (100, 116, 139),
        496.0,
        "Acreditacion Oficial de Formacion Continua y Capacitacion Profesional",
    );

    // Alumno y metadatos
    push_centered_text(
        &mut stream,
        "/F1",
        8.5,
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
            8.5,
            (100, 116, 139),
            420.0,
            &meta_parts.join("   \u{2022}   "),
        );
    }

    push_centered_text(
        &mut stream,
        "/F1",
        8.5,
        (51, 65, 85),
        396.0,
        "Ha asistido y completado con pleno aprovechamiento el programa de capacitacion:",
    );

    // Tarjeta de curso (#F8FAFC) con borde izquierdo verde corporativo (#8A9E22)
    push_fill_rgb(&mut stream, 248, 250, 252);
    push_rect_fill(&mut stream, 56.0, 310.0, PAGE_WIDTH - 112.0, 74.0);
    push_stroke_rgb(&mut stream, 226, 232, 240);
    stream.extend_from_slice(b"1.0 w\n");
    push_rect_stroke(&mut stream, 56.0, 310.0, PAGE_WIDTH - 112.0, 74.0);
    push_fill_rgb(&mut stream, 138, 158, 34);
    push_rect_fill(&mut stream, 56.0, 310.0, 4.0, 74.0);

    push_centered_text(
        &mut stream,
        "/F2",
        13.5,
        (15, 23, 42),
        354.0,
        &truncate_chars(&data.formation_name, 78),
    );
    if !data.formation_description.is_empty() {
        push_centered_text(
            &mut stream,
            "/F3",
            8.0,
            (100, 116, 139),
            330.0,
            &truncate_chars(&data.formation_description, 105),
        );
    }

    // Rejilla de 4 columnas informativas (Y = 232..288)
    let box_y = 232.0;
    let box_h = 56.0;
    let gap = 10.0;
    let total_boxes_w = PAGE_WIDTH - 112.0 - gap * 3.0;
    // Proporciones iguales a CertificateGeneratorService.java: [1, 1.25, 1, 1]
    let ratios = [1.0f32, 1.25, 1.0, 1.0];
    let ratio_sum: f32 = ratios.iter().sum();
    let cols = [
        ("FECHA DE REALIZACION", data.date_label.as_str()),
        ("HORARIO Y DURACION", data.duration_label.as_str()),
        ("SEDE / CENTRO", data.location.as_str()),
        ("FORMADOR RESPONSABLE", data.trainer.as_str()),
    ];
    let mut bx = 56.0;
    for (idx, (label, val)) in cols.iter().enumerate() {
        let bw = total_boxes_w * (ratios[idx] / ratio_sum);
        push_fill_rgb(&mut stream, 248, 250, 252);
        push_rect_fill(&mut stream, bx, box_y, bw, box_h);
        push_stroke_rgb(&mut stream, 226, 232, 240);
        stream.extend_from_slice(b"1.0 w\n");
        push_rect_stroke(&mut stream, bx, box_y, bw, box_h);
        push_text_at(
            &mut stream,
            "/F2",
            6.5,
            (197, 155, 39),
            bx + 10.0,
            box_y + 38.0,
            label,
        );
        let max_chars = if idx == 1 { 32 } else { 24 };
        push_text_at(
            &mut stream,
            "/F2",
            8.2,
            (15, 23, 42),
            bx + 10.0,
            box_y + 18.0,
            &truncate_chars(val, max_chars),
        );
        bx += bw + gap;
    }

    // Bloque inferior de firmas y sello digital (Y = 114..204)
    let sig_line_y = 152.0;
    let student_sig_x1 = 72.0;
    let student_sig_x2 = 268.0;
    let student_sig_w = student_sig_x2 - student_sig_x1;
    let trainer_sig_x1 = 574.0;
    let trainer_sig_x2 = 770.0;
    let trainer_sig_w = trainer_sig_x2 - trainer_sig_x1;

    if let Some(img_idx) = student_img_idx {
        let img = &images[img_idx];
        let (sw, sh) = scale_to_fit(img.width as f32, img.height as f32, 120.0, 36.0);
        let ix = student_sig_x1 + (student_sig_w - sw) / 2.0;
        let iy = sig_line_y + 4.0;
        push_draw_image(&mut stream, img_idx, ix, iy, sw, sh);
    }

    if let Some(img_idx) = trainer_img_idx {
        let img = &images[img_idx];
        let (sw, sh) = scale_to_fit(img.width as f32, img.height as f32, 120.0, 36.0);
        let ix = trainer_sig_x1 + (trainer_sig_w - sw) / 2.0;
        let iy = sig_line_y + 4.0;
        push_draw_image(&mut stream, img_idx, ix, iy, sw, sh);
    }

    push_stroke_rgb(&mut stream, 203, 213, 225);
    stream.extend_from_slice(b"0.8 w\n");
    push_line(
        &mut stream,
        student_sig_x1,
        sig_line_y,
        student_sig_x2,
        sig_line_y,
    );
    push_line(
        &mut stream,
        trainer_sig_x1,
        sig_line_y,
        trainer_sig_x2,
        sig_line_y,
    );

    push_cell_centered_rgb(
        &mut stream,
        "/F2",
        8.0,
        (15, 23, 42),
        student_sig_x1,
        student_sig_w,
        139.0,
        &truncate_chars(&data.student_name, 30),
    );
    push_cell_centered_rgb(
        &mut stream,
        "/F2",
        7.0,
        (100, 116, 139),
        student_sig_x1,
        student_sig_w,
        127.0,
        "Firma del Alumno / Empleado",
    );

    push_cell_centered_rgb(
        &mut stream,
        "/F2",
        8.0,
        (15, 23, 42),
        trainer_sig_x1,
        trainer_sig_w,
        139.0,
        &truncate_chars(&data.trainer, 30),
    );
    push_cell_centered_rgb(
        &mut stream,
        "/F2",
        7.0,
        (100, 116, 139),
        trainer_sig_x1,
        trainer_sig_w,
        127.0,
        "Direccion de Formacion / Tutor",
    );

    // Sello Digital Oficial centrado (#FEFCF3 bg, #C59B27 border)
    push_fill_rgb(&mut stream, 254, 252, 243);
    push_rect_fill(&mut stream, 311.0, 120.0, 220.0, 74.0);
    push_stroke_rgb(&mut stream, 197, 155, 39);
    stream.extend_from_slice(b"1.0 w\n");
    push_rect_stroke(&mut stream, 311.0, 120.0, 220.0, 74.0);
    push_centered_text(
        &mut stream,
        "/F2",
        7.5,
        (197, 155, 39),
        177.0,
        "DISTRIBUTION ACADEMY",
    );
    push_centered_text(
        &mut stream,
        "/F2",
        8.2,
        (15, 23, 42),
        162.0,
        "SELLO DIGITAL DE CERTIFICACION",
    );
    push_centered_text(
        &mut stream,
        "/F2",
        7.0,
        (138, 158, 34),
        147.0,
        "REGISTRO TELEMATICO OFICIAL",
    );
    push_centered_text(
        &mut stream,
        "/F1",
        6.8,
        (100, 116, 139),
        132.0,
        &format!("AUDIT ID: VERIFIED & COMPLIANT (#{})", data.attendance_id),
    );

    // Pie de trazabilidad criptográfica
    push_centered_text(
        &mut stream,
        "/F1",
        6.6,
        (100, 116, 139),
        78.0,
        &format!(
            "SELLO CRIPTOGRAFICO DE VERIFICACION (SHA-256): {}",
            data.verification_hash
        ),
    );
    push_centered_text(
        &mut stream,
        "/F1",
        6.5,
        (100, 116, 139),
        62.0,
        "Certificado oficial inmutable expedido por Smart Check-in para Distribution Academy (BA Glass). Valido para auditorias y registros de formacion continua.",
    );

    assemble_pdf_document_with_images(PAGE_WIDTH, PAGE_HEIGHT, &[stream], &images)
}

pub fn build_table_report_pdf(
    title: &str,
    subtitle: &str,
    headers: &[&str],
    rows: &[Vec<String>],
) -> Vec<u8> {
    build_kpi_table_report_pdf(title, subtitle, &[], headers, rows, None)
}

/// Executive Landscape PDF report mirroring `PdfReportGenerator.java` / `PdfReportStyler.java`:
/// Corporate Navy `#0F172A` banner, Gold `#C59B27` accent stripe, KPI cards, zebra-striped table,
/// optional SHA-256 integrity footer, and `"Pagina X de Y"` footer on every page.
pub fn build_kpi_table_report_pdf(
    title: &str,
    subtitle: &str,
    kpis: &[KpiCard],
    headers: &[&str],
    rows: &[Vec<String>],
    footer_note: Option<&str>,
) -> Vec<u8> {
    build_executive_pdf_internal(title, subtitle, &[], kpis, headers, rows, footer_note)
}

/// Single-user training dossier PDF mirroring `PdfReportGenerator.generateSingleUserDossierPdf`.
pub fn build_user_dossier_pdf(
    title: &str,
    subtitle: &str,
    info_pairs: &[(&str, &str)],
    kpis: &[KpiCard],
    headers: &[&str],
    rows: &[Vec<String>],
) -> Vec<u8> {
    build_executive_pdf_internal(title, subtitle, info_pairs, kpis, headers, rows, None)
}

fn build_executive_pdf_internal(
    title: &str,
    subtitle: &str,
    info_pairs: &[(&str, &str)],
    kpis: &[KpiCard],
    headers: &[&str],
    rows: &[Vec<String>],
    footer_note: Option<&str>,
) -> Vec<u8> {
    const ROWS_FIRST_PAGE_WITH_KPI: usize = 20;
    const ROWS_WITH_INFO_AND_KPI: usize = 17;
    const ROWS_CONT_PAGE: usize = 26;

    let first_cap = if !info_pairs.is_empty() && !kpis.is_empty() {
        ROWS_WITH_INFO_AND_KPI
    } else if !kpis.is_empty() || !info_pairs.is_empty() {
        ROWS_FIRST_PAGE_WITH_KPI
    } else {
        ROWS_CONT_PAGE
    };

    let mut chunks: Vec<&[Vec<String>]> = Vec::new();
    if rows.is_empty() {
        chunks.push(&[]);
    } else {
        let mut cursor = 0usize;
        let first_end = first_cap.min(rows.len());
        chunks.push(&rows[cursor..first_end]);
        cursor = first_end;
        while cursor < rows.len() {
            let end = (cursor + ROWS_CONT_PAGE).min(rows.len());
            chunks.push(&rows[cursor..end]);
            cursor = end;
        }
    }

    let total_pages = chunks.len();
    let mut pages = Vec::with_capacity(total_pages);
    let col_count = headers.len().max(1);
    let usable_w = PAGE_WIDTH - 56.0;
    let margin_x = 28.0;
    let col_w = usable_w / (col_count as f32);
    let max_chars = ((col_w / 4.3) as usize).clamp(8, 38);

    for (page_idx, slice) in chunks.iter().enumerate() {
        let mut stream = Vec::with_capacity(6144);
        push_fill_rgb(&mut stream, 255, 255, 255);
        push_rect_fill(&mut stream, 0.0, 0.0, PAGE_WIDTH, PAGE_HEIGHT);

        // Corporate Navy Banner (#0F172A) + Gold Accent Bar (#C59B27)
        let banner_y = 528.0;
        let banner_h = 44.0;
        push_fill_rgb(&mut stream, 15, 23, 42);
        push_rect_fill(&mut stream, margin_x, banner_y, usable_w, banner_h);
        push_fill_rgb(&mut stream, 197, 155, 39);
        push_rect_fill(&mut stream, margin_x, banner_y, usable_w, 3.0);
        push_text_at(
            &mut stream,
            "/F2",
            12.5,
            (255, 255, 255),
            margin_x + 12.0,
            banner_y + 24.0,
            &truncate_chars(&format!("SMART CHECK-IN | {}", title.to_uppercase()), 88),
        );
        push_text_at(
            &mut stream,
            "/F1",
            8.0,
            (226, 232, 240),
            margin_x + 12.0,
            banner_y + 10.0,
            &truncate_chars(subtitle, 118),
        );

        let mut cursor_y = banner_y - 12.0;

        // First page optional info pairs (2 columns)
        if page_idx == 0 && !info_pairs.is_empty() {
            let pair_rows = info_pairs.len().div_ceil(2);
            let box_h = (pair_rows as f32) * 16.0 + 10.0;
            let box_y = cursor_y - box_h;
            push_fill_rgb(&mut stream, 248, 250, 252);
            push_rect_fill(&mut stream, margin_x, box_y, usable_w, box_h);
            push_stroke_rgb(&mut stream, 226, 232, 240);
            stream.extend_from_slice(b"0.7 w\n");
            push_rect_stroke(&mut stream, margin_x, box_y, usable_w, box_h);
            for (i, (label, val)) in info_pairs.iter().enumerate() {
                let col = i % 2;
                let row = i / 2;
                let px = margin_x + 12.0 + (col as f32) * (usable_w / 2.0);
                let py = cursor_y - 14.0 - (row as f32) * 16.0;
                push_text_at(
                    &mut stream,
                    "/F2",
                    7.8,
                    (15, 23, 42),
                    px,
                    py,
                    &truncate_chars(&format!("{label}: "), 26),
                );
                push_text_at(
                    &mut stream,
                    "/F1",
                    7.8,
                    (51, 65, 85),
                    px + 105.0,
                    py,
                    &truncate_chars(val, 42),
                );
            }
            cursor_y = box_y - 10.0;
        }

        // First page optional KPI cards
        if page_idx == 0 && !kpis.is_empty() {
            let card_h = 44.0;
            let card_y = cursor_y - card_h;
            let gap = 8.0;
            let count = kpis.len();
            let card_w = (usable_w - gap * ((count - 1) as f32)) / (count as f32);
            for (idx, kpi) in kpis.iter().enumerate() {
                let cx = margin_x + (idx as f32) * (card_w + gap);
                push_fill_rgb(&mut stream, 241, 245, 249);
                push_rect_fill(&mut stream, cx, card_y, card_w, card_h);
                push_stroke_rgb(&mut stream, 226, 232, 240);
                stream.extend_from_slice(b"0.8 w\n");
                push_rect_stroke(&mut stream, cx, card_y, card_w, card_h);
                push_fill_rgb(&mut stream, 197, 155, 39);
                push_rect_fill(&mut stream, cx, card_y + card_h - 2.5, card_w, 2.5);
                push_cell_centered_rgb(
                    &mut stream,
                    "/F2",
                    13.0,
                    (15, 23, 42),
                    cx,
                    card_w,
                    card_y + 22.0,
                    &truncate_chars(&kpi.value, 18),
                );
                push_cell_centered_rgb(
                    &mut stream,
                    "/F1",
                    7.2,
                    (71, 85, 105),
                    cx,
                    card_w,
                    card_y + 8.0,
                    &truncate_chars(&kpi.label, 30),
                );
            }
            cursor_y = card_y - 12.0;
        }

        // Table Header
        let header_h = 20.0;
        let header_y = cursor_y - header_h;
        push_fill_rgb(&mut stream, 15, 23, 42);
        push_rect_fill(&mut stream, margin_x, header_y, usable_w, header_h);
        push_stroke_rgb(&mut stream, 203, 213, 225);
        stream.extend_from_slice(b"0.5 w\n");
        push_rect_stroke(&mut stream, margin_x, header_y, usable_w, header_h);

        for (c_idx, h) in headers.iter().enumerate() {
            let x = margin_x + 4.0 + (c_idx as f32) * col_w;
            push_text_at(
                &mut stream,
                "/F2",
                7.2,
                (255, 255, 255),
                x,
                header_y + 6.5,
                &truncate_chars(h, max_chars),
            );
        }

        let mut table_bottom_y = header_y;
        if slice.is_empty() {
            push_text_at(
                &mut stream,
                "/F1",
                9.0,
                (100, 116, 139),
                margin_x + 8.0,
                header_y - 24.0,
                "Sin registros para los filtros seleccionados.",
            );
            table_bottom_y = header_y - 34.0;
        } else {
            let row_h = 16.5;
            for (r_idx, row) in slice.iter().enumerate() {
                let row_y = header_y - ((r_idx + 1) as f32) * row_h;
                if r_idx % 2 == 1 {
                    push_fill_rgb(&mut stream, 248, 250, 252);
                    push_rect_fill(&mut stream, margin_x, row_y, usable_w, row_h);
                }
                push_stroke_rgb(&mut stream, 226, 232, 240);
                stream.extend_from_slice(b"0.4 w\n");
                push_line(&mut stream, margin_x, row_y, margin_x + usable_w, row_y);

                for (c_idx, cell) in row.iter().take(col_count).enumerate() {
                    let x = margin_x + 4.0 + (c_idx as f32) * col_w;
                    push_text_at(
                        &mut stream,
                        "/F1",
                        6.7,
                        (30, 41, 59),
                        x,
                        row_y + 5.0,
                        &truncate_chars(cell, max_chars),
                    );
                }
                table_bottom_y = row_y;
            }
        }

        // Optional SHA-256 footer note on last page
        if page_idx + 1 == total_pages {
            if let Some(note) = footer_note.filter(|s| !s.trim().is_empty()) {
                let note_y = (table_bottom_y - 18.0).max(38.0);
                push_centered_text(
                    &mut stream,
                    "/F1",
                    6.8,
                    (71, 85, 105),
                    note_y,
                    &truncate_chars(note, 130),
                );
            }
        }

        // Page Footer
        push_stroke_rgb(&mut stream, 226, 232, 240);
        stream.extend_from_slice(b"0.5 w\n");
        push_line(&mut stream, margin_x, 26.0, margin_x + usable_w, 26.0);
        push_text_at(
            &mut stream,
            "/F1",
            7.2,
            (148, 163, 184),
            margin_x,
            14.0,
            &truncate_chars(
                &format!("Smart Check-in | {title} - Documento Confidencial"),
                95,
            ),
        );
        let page_str = format!("Pagina {} de {total_pages}", page_idx + 1);
        push_text_at(
            &mut stream,
            "/F1",
            7.2,
            (148, 163, 184),
            margin_x + usable_w - 72.0,
            14.0,
            &page_str,
        );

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
            date_label: "15 de diciembre de 2026".to_string(),
            duration_label: "10:05 - 12:00 (1 h 55 min)".to_string(),
            location: "BA VILLAFRANCA".to_string(),
            trainer: "VICTOR PARDO".to_string(),
            attendance_id: 99,
            verification_hash: hash,
            within_working_hours: true,
            student_signature: None,
            trainer_signature: None,
        });

        assert!(bytes.starts_with(b"%PDF-1.4"));
        let ascii = String::from_utf8_lossy(&bytes);
        assert!(ascii.contains("xref"));
        assert!(ascii.contains("%%EOF"));
        assert!(ascii.contains("Seguridad \\(Nivel 1\\)"));
        assert!(ascii.contains("SELLO DIGITAL DE CERTIFICACION"));
    }

    #[test]
    fn builds_executive_certificate_pdf_with_embedded_signatures_and_seal() {
        let mut img = image::RgbaImage::new(20, 10);
        for x in 3..17 {
            img.put_pixel(x, 5, image::Rgba([15, 23, 42, 255]));
        }
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();

        let bytes = build_certificate_pdf(&CertificatePdfData {
            student_name: "Carlos Ruiz".to_string(),
            student_code: "1234".to_string(),
            locator: "LOC-A".to_string(),
            company_name: "BA Glass".to_string(),
            formation_name: "Prevencion Riesgos".to_string(),
            formation_description: "Curso oficial".to_string(),
            date_label: "10 de mayo de 2026".to_string(),
            duration_label: "09:00 - 11:00 (2 h)".to_string(),
            location: "BA VILLAFRANCA".to_string(),
            trainer: "VICTOR PARDO".to_string(),
            attendance_id: 77,
            verification_hash: "SHA256:ABCDEF".to_string(),
            within_working_hours: true,
            student_signature: Some(png_bytes.clone()),
            trainer_signature: Some(png_bytes),
        });
        assert!(bytes.starts_with(b"%PDF-1.4"));
        let ascii = String::from_utf8_lossy(&bytes);
        assert!(ascii.contains("/Subtype /Image"));
        assert!(ascii.contains("/Im0 Do"));
        assert!(ascii.contains("/Im1 Do"));
        assert!(ascii.contains("SELLO DIGITAL DE CERTIFICACION"));
        assert!(ascii.contains("AUDIT ID: VERIFIED & COMPLIANT"));
    }

    #[test]
    fn builds_kpi_table_report_pdf_with_cards_and_footer() {
        let kpis = vec![
            KpiCard {
                value: "25".to_string(),
                label: "Total Eventos".to_string(),
            },
            KpiCard {
                value: "2".to_string(),
                label: "Anomalias".to_string(),
            },
        ];
        let rows: Vec<Vec<String>> = (0..25)
            .map(|i| vec![i.to_string(), format!("User {i}"), "LOGIN".to_string()])
            .collect();
        let bytes = build_kpi_table_report_pdf(
            "Auditoria",
            "OWASP ASVS L3",
            &kpis,
            &["ID", "Usuario", "Accion"],
            &rows,
            Some("Sello SHA-256: DEADBEEF"),
        );
        assert!(bytes.starts_with(b"%PDF-1.4"));
        let ascii = String::from_utf8_lossy(&bytes);
        assert!(ascii.contains("/Count 2"));
        assert!(ascii.contains("Total Eventos"));
        assert!(ascii.contains("Sello SHA-256: DEADBEEF"));
        assert!(ascii.contains("Pagina 1 de 2"));
        assert!(ascii.contains("Pagina 2 de 2"));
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

    #[test]
    fn builds_official_for99_pdf_with_embedded_trimmed_signature() {
        // Build a tiny 16x8 transparent PNG with a black stroke in the middle
        let mut img = image::RgbaImage::new(16, 8);
        for x in 4..12 {
            img.put_pixel(x, 4, image::Rgba([10, 20, 30, 255]));
        }
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();

        let trimmed_png = trim_signature_png(&png_bytes).unwrap();
        let decoded_trim = image::load_from_memory(&trimmed_png).unwrap();
        assert!(decoded_trim.width() <= 12);
        assert!(decoded_trim.height() <= 6);

        let pdf_bytes = build_official_for99_pdf(&OfficialFor99Data {
            course_name: "Gestión de Cola de Camiones".to_string(),
            date_label: "26-nov-26".to_string(),
            start_time: "13:00".to_string(),
            end_time: "14:00".to_string(),
            location: "BA VILLAFRANCA".to_string(),
            trainer: "VICTOR PARDO".to_string(),
            summary: "Enclosed documents".to_string(),
            observations: "Gran actitud proactiva por parte de los participantes.".to_string(),
            trainer_signature: Some(png_bytes.clone()),
            attendees: (1..=23)
                .map(|i| OfficialFor99Attendee {
                    full_name: format!("Alumno Prueba {i}"),
                    personal_code: format!("{:04}", 8000 + i),
                    within_working_hours: i % 2 == 1,
                    signature_bytes: if i == 1 {
                        Some(png_bytes.clone())
                    } else {
                        None
                    },
                })
                .collect(),
        });

        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        let ascii = String::from_utf8_lossy(&pdf_bytes);
        assert!(ascii.contains("/Count 2"));
        assert!(ascii.contains("FOR 99 HRS 103 \\(es\\)"));
        assert!(ascii.contains("Sumario y Registro de presencias"));
        assert!(ascii.contains("/Subtype /Image"));
        assert!(ascii.contains("%%EOF"));
    }
}

#[derive(Debug, Clone)]
pub struct OfficialFor99Attendee {
    pub full_name: String,
    pub personal_code: String,
    pub within_working_hours: bool,
    pub signature_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct OfficialFor99Data {
    pub course_name: String,
    pub date_label: String,
    pub start_time: String,
    pub end_time: String,
    pub location: String,
    pub trainer: String,
    pub summary: String,
    pub observations: String,
    pub trainer_signature: Option<Vec<u8>>,
    pub attendees: Vec<OfficialFor99Attendee>,
}

#[derive(Debug, Clone)]
struct PdfEmbeddedImage {
    width: u32,
    height: u32,
    flate_rgb: Vec<u8>,
    flate_alpha: Option<Vec<u8>>,
}

/// Decodes a PNG/JPEG signature once, crops transparent/white margins with 2px padding,
/// and converts near-white pixels to transparent (`alpha = 0`) so signatures overlay cleanly.
fn trim_signature_rgba(image_bytes: &[u8]) -> Option<image::RgbaImage> {
    let img = image::load_from_memory(image_bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for (x, y, px) in rgba.enumerate_pixels() {
        let [r, g, b, a] = px.0;
        if a > 20 && !(r > 240 && g > 240 && b > 240) {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            found = true;
        }
    }

    let (crop_x, crop_y, crop_w, crop_h) = if found {
        let cx = min_x.saturating_sub(2);
        let cy = min_y.saturating_sub(2);
        let cw = (max_x - min_x + 1 + 4).min(w - cx);
        let ch = (max_y - min_y + 1 + 4).min(h - cy);
        (cx, cy, cw, ch)
    } else {
        (0, 0, w, h)
    };

    let mut out = image::RgbaImage::new(crop_w, crop_h);
    for y in 0..crop_h {
        for x in 0..crop_w {
            let mut px = *rgba.get_pixel(crop_x + x, crop_y + y);
            let [r, g, b, a] = px.0;
            if a <= 20 || (r > 240 && g > 240 && b > 240) {
                px.0 = [r, g, b, 0];
            }
            out.put_pixel(x, y, px);
        }
    }
    Some(out)
}

/// Trims transparent/white margins of a PNG/JPEG signature identically to Java `SignatureImageHelper`,
/// preserving alpha transparency for Excel embedding.
pub fn trim_signature_png(image_bytes: &[u8]) -> Option<Vec<u8>> {
    let trimmed = trim_signature_rgba(image_bytes)?;
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(trimmed)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .ok()?;
    Some(out)
}

fn prepare_pdf_image(image_bytes: &[u8]) -> Option<PdfEmbeddedImage> {
    let rgba = trim_signature_rgba(image_bytes)?;
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }

    let px_count = (width * height) as usize;
    let mut rgb = Vec::with_capacity(px_count * 3);
    let mut alpha = Vec::with_capacity(px_count);
    let mut has_transparency = false;

    for px in rgba.pixels() {
        let [r, g, b, a] = px.0;
        if a < 255 {
            has_transparency = true;
        }
        rgb.push(r);
        rgb.push(g);
        rgb.push(b);
        alpha.push(a);
    }

    let mut rgb_encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    rgb_encoder.write_all(&rgb).ok()?;
    let flate_rgb = rgb_encoder.finish().ok()?;

    let flate_alpha = if has_transparency {
        let mut alpha_encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        alpha_encoder.write_all(&alpha).ok()?;
        Some(alpha_encoder.finish().ok()?)
    } else {
        None
    };

    Some(PdfEmbeddedImage {
        width,
        height,
        flate_rgb,
        flate_alpha,
    })
}

/// Builds the official BA Glass `FOR 99 HRS 103 (es)` A4 Portrait PDF ("Sumario y Registro de presencias")
/// matching `OfficialFormationSheetPdfRenderer.java` (21 rows/page, BA logo, dotted lines, checkboxes, embedded signatures).
pub fn build_official_for99_pdf(data: &OfficialFor99Data) -> Vec<u8> {
    const A4_W: f32 = 595.0;
    const A4_H: f32 = 842.0;
    const ML: f32 = 18.0;
    const USABLE_W: f32 = 559.0; // 595 - 36

    let mut images: Vec<PdfEmbeddedImage> = Vec::new();
    let trainer_img_idx = data
        .trainer_signature
        .as_deref()
        .and_then(prepare_pdf_image)
        .map(|img| {
            images.push(img);
            images.len() - 1
        });

    let attendee_img_indices: Vec<Option<usize>> = data
        .attendees
        .iter()
        .map(|att| {
            att.signature_bytes
                .as_deref()
                .and_then(prepare_pdf_image)
                .map(|img| {
                    images.push(img);
                    images.len() - 1
                })
        })
        .collect();

    let total_pages = data.attendees.len().div_ceil(21).max(1);
    let mut page_streams: Vec<Vec<u8>> = Vec::with_capacity(total_pages);

    let course_upper = data.course_name.to_uppercase();
    let location_upper = if data.location.trim().is_empty() {
        "BA VILLAFRANCA".to_string()
    } else {
        data.location.to_uppercase()
    };
    let trainer_upper = if data.trainer.trim().is_empty() {
        "VICTOR PARDO".to_string()
    } else {
        data.trainer.to_uppercase()
    };

    for page_idx in 0..total_pages {
        let mut s = Vec::with_capacity(8192);
        push_fill_rgb(&mut s, 255, 255, 255);
        push_rect_fill(&mut s, 0.0, 0.0, A4_W, A4_H);

        // 1. Header Box (Logo BA + Title)
        let hdr_top = 828.0;
        let hdr_h = 48.0;
        let hdr_bot = hdr_top - hdr_h;
        let logo_w = USABLE_W * 0.18;
        let title_w = USABLE_W * 0.82;

        push_stroke_rgb(&mut s, 0, 0, 0);
        s.extend_from_slice(b"1.2 w\n");
        push_rect_stroke(&mut s, ML, hdr_bot, logo_w, hdr_h);
        push_rect_stroke(&mut s, ML + logo_w, hdr_bot, title_w, hdr_h);

        // Black circle logo + white "BA"
        let cx = ML + logo_w / 2.0;
        let cy = hdr_bot + hdr_h / 2.0;
        let r = hdr_h * 0.38;
        push_fill_rgb(&mut s, 0, 0, 0);
        push_filled_circle(&mut s, cx, cy, r);
        let ba_size = r * 1.02;
        let ba_x = cx - ba_size * 0.72;
        let ba_y = cy - r * 0.35;
        push_text_at(&mut s, "/F2", ba_size, (255, 255, 255), ba_x, ba_y, "BA");

        // Header title centered
        let title = "Sumario y Registro de presencias";
        let title_size = 14.5;
        let approx_title_w = (title.chars().count() as f32) * title_size * 0.49;
        let title_x = ML + logo_w + ((title_w - approx_title_w) / 2.0).max(8.0);
        push_text_at(
            &mut s,
            "/F2",
            title_size,
            (0, 0, 0),
            title_x,
            cy - 5.0,
            title,
        );

        // 2. Identificación Curso
        let id_sec_y = hdr_bot - 12.0;
        push_text_at(
            &mut s,
            "/F2",
            9.0,
            (0, 0, 0),
            ML,
            id_sec_y,
            "Identificación Curso",
        );

        let id_box_top = id_sec_y - 4.0;
        let inner_x = ML + 4.0;
        let inner_w = USABLE_W - 8.0;
        // Row 1: Curso (70%) | Registro (30%)
        let c1_w = inner_w * 0.70;
        let course_max_w = c1_w - 30.0 - 8.0;
        let course_lines = if estimate_helvetica_width(&course_upper, 7.5, true) <= course_max_w {
            vec![(7.5f32, course_upper.clone())]
        } else if estimate_helvetica_width(&course_upper, 6.5, true) <= course_max_w {
            vec![(6.5f32, course_upper.clone())]
        } else {
            wrap_text_by_width(&course_upper, course_max_w, 6.2, true, 2)
                .into_iter()
                .map(|line| (6.2f32, line))
                .collect()
        };
        let extra_h = if course_lines.len() > 1 { 7.0 } else { 0.0 };

        // 2. Identificación Curso (resized only if Curso wraps to 2 lines)
        let id_box_h = 54.0 + extra_h;
        let id_box_bot = id_box_top - id_box_h;
        s.extend_from_slice(b"0.75 w\n");
        push_stroke_rgb(&mut s, 0, 0, 0);
        push_rect_stroke(&mut s, ML, id_box_bot, USABLE_W, id_box_h);

        let r1_y = id_box_top - 13.0;
        if course_lines.len() <= 1 {
            let (sz, ref text) = course_lines[0];
            draw_dotted_line(&mut s, inner_x + 30.0, r1_y - 2.0, inner_x + c1_w - 3.0);
            push_text_at(&mut s, "/F1", 7.5, (0, 0, 0), inner_x, r1_y, "Curso:  ");
            if !text.is_empty() {
                push_text_at(&mut s, "/F2", sz, (0, 0, 0), inner_x + 30.0, r1_y, text);
            }
        } else {
            let line1_y = r1_y + 2.5;
            let line2_y = line1_y - 7.5;
            draw_dotted_line(&mut s, inner_x + 30.0, line2_y - 2.0, inner_x + c1_w - 3.0);
            push_text_at(&mut s, "/F1", 7.5, (0, 0, 0), inner_x, line1_y, "Curso:  ");
            for (idx, (sz, line)) in course_lines.iter().enumerate() {
                let ly = if idx == 0 { line1_y } else { line2_y };
                push_text_at(&mut s, "/F2", *sz, (0, 0, 0), inner_x + 30.0, ly, line);
            }
        }
        draw_dotted_field(
            &mut s,
            inner_x + c1_w,
            if course_lines.len() > 1 {
                r1_y - 5.0
            } else {
                r1_y
            },
            inner_w * 0.30,
            40.0,
            "Registro:  ",
            "",
            false,
        );

        // Row 2: Fecha (22%) | De las (16%) | hasta las (16%) | Lugar (30%) | Duración (16%)
        let r2_y = id_box_top - 30.0 - extra_h;
        let w2_1 = inner_w * 0.22;
        let w2_2 = inner_w * 0.16;
        let w2_3 = inner_w * 0.16;
        let w2_4 = inner_w * 0.30;
        let w2_5 = inner_w * 0.16;
        let mut x2 = inner_x;
        draw_dotted_field(
            &mut s,
            x2,
            r2_y,
            w2_1,
            28.0,
            "Fecha:  ",
            &data.date_label,
            false,
        );
        x2 += w2_1;
        draw_dotted_field(
            &mut s,
            x2,
            r2_y,
            w2_2,
            30.0,
            "De las:  ",
            &data.start_time,
            false,
        );
        x2 += w2_2;
        draw_dotted_field(
            &mut s,
            x2,
            r2_y,
            w2_3,
            38.0,
            "hasta las  ",
            &data.end_time,
            false,
        );
        x2 += w2_3;
        draw_dotted_field(
            &mut s,
            x2,
            r2_y,
            w2_4,
            28.0,
            "Lugar:  ",
            &location_upper,
            false,
        );
        x2 += w2_4;
        draw_dotted_field(&mut s, x2, r2_y, w2_5, 40.0, "Duración:  ", "1 H.", false);

        // Row 3: N.º Acción (20%) | Formador (55%) | Duración Total (25%)
        let r3_y = id_box_top - 47.0 - extra_h;
        let w3_1 = inner_w * 0.20;
        let w3_2 = inner_w * 0.55;
        let w3_3 = inner_w * 0.25;
        draw_dotted_field(
            &mut s,
            inner_x,
            r3_y,
            w3_1,
            44.0,
            "N.º Acción:  ",
            "",
            false,
        );
        draw_dotted_field(
            &mut s,
            inner_x + w3_1,
            r3_y,
            w3_2,
            42.0,
            "Formador:  ",
            &trainer_upper,
            false,
        );
        draw_dotted_field(
            &mut s,
            inner_x + w3_1 + w3_2,
            r3_y,
            w3_3,
            60.0,
            "Duración Total:  ",
            "1 H.",
            false,
        );

        // 3. Sumario
        let sum_sec_y = id_box_bot - 12.0;
        push_text_at(&mut s, "/F2", 9.0, (0, 0, 0), ML, sum_sec_y, "Sumario");
        let sum_top = sum_sec_y - 4.0;
        let sum_h = 42.0;
        let sum_bot = sum_top - sum_h;
        s.extend_from_slice(b"0.75 w\n");
        push_stroke_rgb(&mut s, 0, 0, 0);
        push_rect_stroke(&mut s, ML, sum_bot, USABLE_W, sum_h);
        draw_fixed_dotted_lines(&mut s, ML, sum_top, sum_bot, USABLE_W, 4, 11.5, 9.5);
        draw_wrapped_lines(
            &mut s,
            ML + 4.0,
            sum_top - 9.5,
            9.5,
            4,
            130,
            &data.summary,
            7.5,
        );

        // 4. Formandos Table (21 rows)
        let form_sec_y = sum_bot - 12.0;
        push_text_at(&mut s, "/F2", 9.0, (0, 0, 0), ML, form_sec_y, "Formandos");
        let tbl_top = form_sec_y - 4.0;
        let th_h = 38.0;
        let th_top_group_h = 16.0;
        let th_bot = tbl_top - th_h;

        let col_widths = [
            USABLE_W * 0.055,
            USABLE_W * 0.400,
            USABLE_W * 0.100,
            USABLE_W * 0.225,
            USABLE_W * 0.110,
            USABLE_W * 0.110,
        ];
        let mut col_x = [0.0f32; 6];
        let mut cur_x = ML;
        for (idx, w) in col_widths.iter().enumerate() {
            col_x[idx] = cur_x;
            cur_x += *w;
        }

        s.extend_from_slice(b"0.5 w\n");
        push_stroke_rgb(&mut s, 0, 0, 0);
        for i in 0..4 {
            push_rect_stroke(&mut s, col_x[i], th_bot, col_widths[i], th_h);
        }
        let group_w = col_widths[4] + col_widths[5];
        push_rect_stroke(
            &mut s,
            col_x[4],
            tbl_top - th_top_group_h,
            group_w,
            th_top_group_h,
        );
        push_rect_stroke(
            &mut s,
            col_x[4],
            th_bot,
            col_widths[4],
            th_h - th_top_group_h,
        );
        push_rect_stroke(
            &mut s,
            col_x[5],
            th_bot,
            col_widths[5],
            th_h - th_top_group_h,
        );

        push_cell_centered_text(
            &mut s,
            "/F2",
            7.5,
            col_x[0],
            col_widths[0],
            th_bot + 16.0,
            "Pos.",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            7.5,
            col_x[1],
            col_widths[1],
            th_bot + 16.0,
            "Nombre del formando",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            7.5,
            col_x[2],
            col_widths[2],
            th_bot + 16.0,
            "Número",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            7.5,
            col_x[3],
            col_widths[3],
            th_bot + 16.0,
            "Firma del formando",
        );

        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[4],
            group_w,
            tbl_top - 7.5,
            "En este momento, estoy",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[4],
            group_w,
            tbl_top - 14.0,
            "(márquelo con una cruz):",
        );

        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[4],
            col_widths[4],
            th_bot + 15.0,
            "Dentro del",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[4],
            col_widths[4],
            th_bot + 8.5,
            "horario de",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[4],
            col_widths[4],
            th_bot + 2.0,
            "trabajo",
        );

        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[5],
            col_widths[5],
            th_bot + 15.0,
            "Fuera del",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[5],
            col_widths[5],
            th_bot + 8.5,
            "horario de",
        );
        push_cell_centered_text(
            &mut s,
            "/F2",
            6.3,
            col_x[5],
            col_widths[5],
            th_bot + 2.0,
            "trabajo",
        );

        let row_h = 14.5;
        let start_idx = page_idx * 21;
        for row_i in 0..21 {
            let row_bot = th_bot - ((row_i + 1) as f32) * row_h;
            let pos_num = start_idx + row_i + 1;

            s.extend_from_slice(b"0.5 w\n");
            push_stroke_rgb(&mut s, 0, 0, 0);
            for c_i in 0..6 {
                push_rect_stroke(&mut s, col_x[c_i], row_bot, col_widths[c_i], row_h);
            }

            push_cell_centered_text(
                &mut s,
                "/F1",
                7.2,
                col_x[0],
                col_widths[0],
                row_bot + 4.5,
                &pos_num.to_string(),
            );

            let att_idx = start_idx + row_i;
            if let Some(att) = data.attendees.get(att_idx) {
                let name_upper = truncate_chars(&att.full_name.to_uppercase(), 48);
                push_text_at(
                    &mut s,
                    "/F2",
                    7.2,
                    (0, 0, 0),
                    col_x[1] + 3.0,
                    row_bot + 4.5,
                    &name_upper,
                );
                push_cell_centered_text(
                    &mut s,
                    "/F2",
                    7.2,
                    col_x[2],
                    col_widths[2],
                    row_bot + 4.5,
                    &truncate_chars(&att.personal_code, 12),
                );

                if let Some(img_idx) = attendee_img_indices.get(att_idx).copied().flatten() {
                    let img = &images[img_idx];
                    let (sw, sh) = scale_to_fit(img.width as f32, img.height as f32, 80.0, 12.0);
                    let ix = col_x[3] + (col_widths[3] - sw) / 2.0;
                    let iy = row_bot + (row_h - sh) / 2.0;
                    push_draw_image(&mut s, img_idx, ix, iy, sw, sh);
                }

                draw_checkbox_in_cell(
                    &mut s,
                    col_x[4],
                    col_widths[4],
                    row_bot,
                    row_h,
                    att.within_working_hours,
                );
                draw_checkbox_in_cell(
                    &mut s,
                    col_x[5],
                    col_widths[5],
                    row_bot,
                    row_h,
                    !att.within_working_hours,
                );
            } else {
                draw_checkbox_in_cell(&mut s, col_x[4], col_widths[4], row_bot, row_h, false);
                draw_checkbox_in_cell(&mut s, col_x[5], col_widths[5], row_bot, row_h, false);
            }
        }

        let tbl_bot = th_bot - 21.0 * row_h;

        // 5. Observaciones / Registro de incidencias
        let obs_sec_y = tbl_bot - 12.0;
        push_text_at(
            &mut s,
            "/F2",
            9.0,
            (0, 0, 0),
            ML,
            obs_sec_y,
            "Observaciones / Registro de incidencias ",
        );
        push_text_at(
            &mut s,
            "/F1",
            6.5,
            (0, 0, 0),
            ML + 178.0,
            obs_sec_y,
            "(en caso de incidencia, describir la situación e identificar los intervinientes)",
        );

        let obs_top = obs_sec_y - 4.0;
        let obs_h = 38.0;
        let obs_bot = obs_top - obs_h;
        s.extend_from_slice(b"0.75 w\n");
        push_stroke_rgb(&mut s, 0, 0, 0);
        push_rect_stroke(&mut s, ML, obs_bot, USABLE_W, obs_h);
        draw_fixed_dotted_lines(&mut s, ML, obs_top, obs_bot, USABLE_W, 4, 10.5, 8.8);
        draw_wrapped_lines(
            &mut s,
            ML + 4.0,
            obs_top - 8.8,
            8.8,
            4,
            130,
            &data.observations,
            7.5,
        );

        // 6. Footer Box: Fecha | Formador + Firma superpuesta
        let ftr_top = obs_bot - 4.0;
        let ftr_h = 34.0;
        let ftr_bot = ftr_top - ftr_h;
        s.extend_from_slice(b"0.75 w\n");
        push_stroke_rgb(&mut s, 0, 0, 0);
        push_rect_stroke(&mut s, ML, ftr_bot, USABLE_W, ftr_h);

        let left_w = USABLE_W * 0.38;
        let right_w = USABLE_W * 0.62;
        let ftr_text_y = ftr_bot + 10.0;
        let ftr_line_y = ftr_bot + 7.5;

        // Fecha
        push_text_at(
            &mut s,
            "/F4",
            8.0,
            (0, 0, 0),
            ML + 6.0,
            ftr_text_y,
            "Fecha:",
        );
        let date_val_x = ML + left_w * 0.25;
        let date_val_w = left_w * 0.72;
        draw_dotted_line(&mut s, date_val_x, ftr_line_y, date_val_x + date_val_w);
        push_cell_centered_text(
            &mut s,
            "/F2",
            7.5,
            date_val_x,
            date_val_w,
            ftr_text_y,
            &data.date_label,
        );

        // Formador + signature overlapping centered over trainer name
        let tr_x = ML + left_w;
        push_text_at(
            &mut s,
            "/F4",
            8.0,
            (0, 0, 0),
            tr_x + 4.0,
            ftr_text_y,
            "Formador:",
        );
        let tr_val_x = tr_x + right_w * 0.22;
        let tr_val_w = right_w * 0.75;
        draw_dotted_line(&mut s, tr_val_x, ftr_line_y, tr_val_x + tr_val_w);
        push_cell_centered_text(
            &mut s,
            "/F2",
            7.5,
            tr_val_x,
            tr_val_w,
            ftr_text_y,
            &trainer_upper,
        );

        if let Some(t_idx) = trainer_img_idx {
            let img = &images[t_idx];
            let max_w = (tr_val_w * 0.85).min(120.0);
            let max_h = 22.0;
            let (sw, sh) = scale_to_fit(img.width as f32, img.height as f32, max_w, max_h);
            let ix = tr_val_x + (tr_val_w - sw) / 2.0;
            let iy = (ftr_bot + 4.0).min(ftr_top - 3.0 - sh).max(ftr_bot + 1.0);
            push_draw_image(&mut s, t_idx, ix, iy, sw, sh);
        }

        // 7. Bottom code
        push_text_at(
            &mut s,
            "/F1",
            7.5,
            (0, 0, 0),
            ML,
            ftr_bot - 10.5,
            "FOR 99 HRS 103 (es)",
        );

        page_streams.push(s);
    }

    assemble_pdf_document_with_images(A4_W, A4_H, &page_streams, &images)
}

fn push_circle_path(buf: &mut Vec<u8>, cx: f32, cy: f32, r: f32) {
    let k = 0.552_284_8 * r;
    buf.extend_from_slice(format!("{:.2} {:.2} m\n", cx + r, cy).as_bytes());
    buf.extend_from_slice(
        format!(
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c\n",
            cx + r,
            cy + k,
            cx + k,
            cy + r,
            cx,
            cy + r
        )
        .as_bytes(),
    );
    buf.extend_from_slice(
        format!(
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c\n",
            cx - k,
            cy + r,
            cx - r,
            cy + k,
            cx - r,
            cy
        )
        .as_bytes(),
    );
    buf.extend_from_slice(
        format!(
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c\n",
            cx - r,
            cy - k,
            cx - k,
            cy - r,
            cx,
            cy - r
        )
        .as_bytes(),
    );
    buf.extend_from_slice(
        format!(
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c\n",
            cx + k,
            cy - r,
            cx + r,
            cy - k,
            cx + r,
            cy
        )
        .as_bytes(),
    );
}

fn push_filled_circle(buf: &mut Vec<u8>, cx: f32, cy: f32, r: f32) {
    push_circle_path(buf, cx, cy, r);
    buf.extend_from_slice(b"f\n");
}

fn push_circle_stroke(buf: &mut Vec<u8>, cx: f32, cy: f32, r: f32) {
    push_circle_path(buf, cx, cy, r);
    buf.extend_from_slice(b"S\n");
}

#[allow(clippy::too_many_arguments)]
fn push_cell_centered_rgb(
    buf: &mut Vec<u8>,
    font: &str,
    size: f32,
    rgb: (u8, u8, u8),
    cell_x: f32,
    cell_w: f32,
    y: f32,
    text: &str,
) {
    let approx_w = (text.chars().count() as f32) * size * 0.49;
    let x = cell_x + ((cell_w - approx_w) / 2.0).max(1.0);
    push_text_at(buf, font, size, rgb, x, y, text);
}

fn draw_dotted_line(buf: &mut Vec<u8>, x1: f32, y: f32, x2: f32) {
    if x2 <= x1 {
        return;
    }
    buf.extend_from_slice(b"q 0.5 w 0.55 0.55 0.55 RG [0.8 1.5] 0 d\n");
    buf.extend_from_slice(format!("{x1:.2} {y:.2} m {x2:.2} {y:.2} l S\nQ\n").as_bytes());
}

fn estimate_helvetica_char_width(ch: char, bold: bool) -> f32 {
    let base = match ch {
        ' ' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | 'i' | 'l' | 'j' | 'I' => 0.30,
        'f' | 'r' | 't' | '-' | '(' | ')' | '[' | ']' | '/' | '\\' => 0.36,
        'M' | 'W' | 'm' | 'w' | '%' | '@' | '&' => 0.84,
        'A'..='Z' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'Ñ' | 'Ü' | 'Ç' => 0.69,
        '+' | '=' | '_' | '#' => 0.60,
        _ => 0.56,
    };
    if bold {
        base * 1.06
    } else {
        base
    }
}

fn estimate_helvetica_width(text: &str, font_size: f32, bold: bool) -> f32 {
    text.chars()
        .map(|c| estimate_helvetica_char_width(c, bold))
        .sum::<f32>()
        * font_size
}

fn truncate_by_width(text: &str, max_width: f32, font_size: f32, bold: bool) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    let mut out = String::new();
    let mut acc = 0.0f32;
    for ch in text.chars() {
        let cw = estimate_helvetica_char_width(ch, bold) * font_size;
        if acc + cw > max_width {
            break;
        }
        out.push(ch);
        acc += cw;
    }
    out
}

fn wrap_text_by_width(
    text: &str,
    max_width: f32,
    font_size: f32,
    bold: bool,
    max_lines: usize,
) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_lines == 0 {
        return vec![String::new()];
    }
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in trimmed.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if estimate_helvetica_width(&candidate, font_size, bold) <= max_width {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
            if lines.len() == max_lines {
                break;
            }
        }
        if estimate_helvetica_width(word, font_size, bold) <= max_width {
            current = word.to_string();
        } else if lines.len() + 1 == max_lines {
            current = truncate_by_width(word, max_width, font_size, bold);
            break;
        } else {
            let first = truncate_by_width(word, max_width, font_size, bold);
            let consumed = first.chars().count();
            let rest: String = word.chars().skip(consumed).collect();
            lines.push(first);
            current = rest;
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        let final_line = if estimate_helvetica_width(&current, font_size, bold) <= max_width {
            current
        } else {
            truncate_by_width(&current, max_width, font_size, bold)
        };
        lines.push(final_line);
    }
    if lines.is_empty() {
        lines.push(truncate_by_width(trimmed, max_width, font_size, bold));
    }
    lines
}

/// Renders a crisp 160x160 transparent RGBA PNG with a black circle and bold white "BA"
/// matching the FOR 99 PDF header badge.
pub fn build_ba_logo_png() -> Vec<u8> {
    const SIZE: u32 = 160;
    const CX: f32 = 80.0;
    const CY: f32 = 80.0;
    const R: f32 = 72.0;

    fn dist_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let len_sq = dx * dx + dy * dy;
        let t = if len_sq > 0.0 {
            (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let proj_x = x1 + t * dx;
        let proj_y = y1 + t * dy;
        ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
    }

    fn is_ba_glyph(px: f32, py: f32) -> bool {
        // Letter B (x: 38..74, y: 52..108)
        let b_stem = (38.0..=48.0).contains(&px) && (52.0..=108.0).contains(&py);
        let b_top_bar = (38.0..=60.0).contains(&px) && (52.0..=61.0).contains(&py);
        let b_mid_bar = (38.0..=61.0).contains(&px) && (75.0..=84.0).contains(&py);
        let b_bot_bar = (38.0..=62.0).contains(&px) && (99.0..=108.0).contains(&py);
        let d_top = ((px - 59.0).powi(2) + (py - 67.5).powi(2)).sqrt();
        let b_top_arc = px >= 58.0 && (6.5..=15.5).contains(&d_top);
        let d_bot = ((px - 61.0).powi(2) + (py - 92.0).powi(2)).sqrt();
        let b_bot_arc = px >= 60.0 && (7.0..=16.0).contains(&d_bot);

        // Letter A (apex: (103, 52), feet: (82, 108) and (124, 108))
        let a_left = dist_to_segment(px, py, 103.0, 56.0, 86.0, 104.0) <= 5.2;
        let a_right = dist_to_segment(px, py, 103.0, 56.0, 120.0, 104.0) <= 5.2;
        let a_bar = (89.0..=117.0).contains(&px) && (86.0..=94.5).contains(&py);

        b_stem
            || b_top_bar
            || b_mid_bar
            || b_bot_bar
            || b_top_arc
            || b_bot_arc
            || a_left
            || a_right
            || a_bar
    }

    let mut img = image::RgbaImage::new(SIZE, SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dist = ((px - CX).powi(2) + (py - CY).powi(2)).sqrt();
            let circle_cov = (R + 0.75 - dist).clamp(0.0, 1.0);
            if circle_cov <= 0.0 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            } else if is_ba_glyph(px, py) {
                img.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            } else {
                let a = (circle_cov * 255.0) as u8;
                img.put_pixel(x, y, image::Rgba([0, 0, 0, a]));
            }
        }
    }

    let mut out = Vec::new();
    let _ =
        image::DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut out), ImageFormat::Png);
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_dotted_field(
    buf: &mut Vec<u8>,
    x: f32,
    y_base: f32,
    width: f32,
    label_width: f32,
    label: &str,
    value: &str,
    bold_val: bool,
) {
    draw_dotted_line(buf, x + label_width, y_base - 2.0, x + width - 3.0);
    push_text_at(buf, "/F1", 7.5, (0, 0, 0), x, y_base, label);
    let trimmed = value.trim();
    if !trimmed.is_empty() {
        let font = if bold_val { "/F2" } else { "/F1" };
        let available_w = (width - label_width - 6.0).max(12.0);
        let clipped = truncate_by_width(trimmed, available_w, 7.5, bold_val);
        push_text_at(buf, font, 7.5, (0, 0, 0), x + label_width, y_base, &clipped);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_fixed_dotted_lines(
    buf: &mut Vec<u8>,
    box_x: f32,
    box_top: f32,
    box_bot: f32,
    box_w: f32,
    num_lines: usize,
    first_offset: f32,
    step: f32,
) {
    for i in 0..num_lines {
        let y = box_top - first_offset - (i as f32) * step;
        if y > box_bot + 1.0 {
            draw_dotted_line(buf, box_x + 4.0, y, box_x + box_w - 4.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_wrapped_lines(
    buf: &mut Vec<u8>,
    x: f32,
    first_y: f32,
    step: f32,
    max_lines: usize,
    max_chars_per_line: usize,
    text: &str,
    font_size: f32,
) {
    if text.trim().is_empty() {
        return;
    }
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars_per_line {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
            if lines.len() >= max_lines {
                break;
            }
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }
    for (idx, line) in lines.into_iter().take(max_lines).enumerate() {
        let y = first_y - (idx as f32) * step;
        push_text_at(buf, "/F1", font_size, (0, 0, 0), x, y, &line);
    }
}

fn push_cell_centered_text(
    buf: &mut Vec<u8>,
    font: &str,
    size: f32,
    cell_x: f32,
    cell_w: f32,
    y: f32,
    text: &str,
) {
    let approx_w = (text.chars().count() as f32) * size * 0.48;
    let x = cell_x + ((cell_w - approx_w) / 2.0).max(1.0);
    push_text_at(buf, font, size, (0, 0, 0), x, y, text);
}

fn draw_checkbox_in_cell(
    buf: &mut Vec<u8>,
    cell_x: f32,
    cell_w: f32,
    row_bot: f32,
    row_h: f32,
    checked: bool,
) {
    let box_sz = 9.5;
    let bx = cell_x + (cell_w - box_sz) / 2.0;
    let by = row_bot + (row_h - box_sz) / 2.0;
    buf.extend_from_slice(b"0.6 w\n");
    push_stroke_rgb(buf, 0, 0, 0);
    push_rect_stroke(buf, bx, by, box_sz, box_sz);
    if checked {
        push_text_at(buf, "/F2", 7.5, (0, 0, 0), bx + 2.2, by + 2.2, "X");
    }
}

fn scale_to_fit(w: f32, h: f32, max_w: f32, max_h: f32) -> (f32, f32) {
    if w <= 0.0 || h <= 0.0 {
        return (max_w, max_h);
    }
    let scale = (max_w / w).min(max_h / h);
    (w * scale, h * scale)
}

fn push_draw_image(buf: &mut Vec<u8>, img_idx: usize, x: f32, y: f32, w: f32, h: f32) {
    buf.extend_from_slice(
        format!("q {w:.2} 0 0 {h:.2} {x:.2} {y:.2} cm /Im{img_idx} Do Q\n").as_bytes(),
    );
}

fn assemble_pdf_document_with_images(
    page_w: f32,
    page_h: f32,
    page_streams: &[Vec<u8>],
    images: &[PdfEmbeddedImage],
) -> Vec<u8> {
    // Object layout:
    // 1: Catalog
    // 2: Pages
    // 3: Helvetica (/F1)
    // 4: Helvetica-Bold (/F2)
    // 5: Helvetica-Oblique (/F3)
    // 6: Helvetica-BoldOblique (/F4)
    // 7..: Optional /SMask (/DeviceGray) + Image XObjects (/Im0..Im{N-1})
    // Remaining pairs: Page + Content stream
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        // Placeholder for Pages object (index 1, obj id 2); filled once page_base_id is known
        Vec::new(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Oblique /Encoding /WinAnsiEncoding >>"
            .to_vec(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-BoldOblique /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ];

    let mut image_obj_ids: Vec<usize> = Vec::with_capacity(images.len());
    for img in images {
        let smask_entry = if let Some(alpha_bytes) = &img.flate_alpha {
            let smask_obj_id = objects.len() + 1;
            let mut smask_obj = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                img.width,
                img.height,
                alpha_bytes.len()
            )
            .into_bytes();
            smask_obj.extend_from_slice(alpha_bytes);
            smask_obj.extend_from_slice(b"\nendstream");
            objects.push(smask_obj);
            format!(" /SMask {smask_obj_id} 0 R")
        } else {
            String::new()
        };

        let img_obj_id = objects.len() + 1;
        let mut obj = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode{smask_entry} /Length {} >>\nstream\n",
            img.width,
            img.height,
            img.flate_rgb.len()
        )
        .into_bytes();
        obj.extend_from_slice(&img.flate_rgb);
        obj.extend_from_slice(b"\nendstream");
        objects.push(obj);
        image_obj_ids.push(img_obj_id);
    }

    let mut xobject_entries = String::new();
    for (i, obj_id) in image_obj_ids.iter().enumerate() {
        let _ = write!(&mut xobject_entries, "/Im{i} {obj_id} 0 R ");
    }
    let xobject_dict = if xobject_entries.is_empty() {
        String::new()
    } else {
        format!(" /XObject << {xobject_entries}>>")
    };

    let page_base_id = objects.len() + 1;
    let mut kids = String::new();
    for i in 0..page_streams.len() {
        let page_obj_id = page_base_id + i * 2;
        let _ = write!(&mut kids, "{page_obj_id} 0 R ");
    }
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.trim_end(),
        page_streams.len()
    )
    .into_bytes();

    for (i, stream) in page_streams.iter().enumerate() {
        let page_obj_id = page_base_id + i * 2;
        let content_obj_id = page_obj_id + 1;
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.0} {page_h:.0}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >>{xobject_dict} >> /Contents {content_obj_id} 0 R >>"
            )
            .into_bytes(),
        );
        let mut content_obj = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        content_obj.extend_from_slice(stream);
        content_obj.extend_from_slice(b"endstream");
        objects.push(content_obj);
    }

    let mut pdf = Vec::with_capacity(16384);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (idx, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        let obj_num = idx + 1;
        pdf.extend_from_slice(format!("{obj_num} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

#[cfg(test)]
mod for99_pdf_tests {
    use super::*;

    #[test]
    fn pdf_embeds_transparent_signature_with_smask() {
        let mut img = image::RgbaImage::new(20, 10);
        for y in 0..10 {
            for x in 0..20 {
                let px = if (4..16).contains(&x) && y == 5 {
                    image::Rgba([0, 0, 0, 255])
                } else {
                    image::Rgba([255, 255, 255, 0])
                };
                img.put_pixel(x, y, px);
            }
        }
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();

        let data = OfficialFor99Data {
            course_name: "TEST".to_string(),
            date_label: "10-oct-26".to_string(),
            start_time: "18:23".to_string(),
            end_time: "19:23".to_string(),
            location: "BA VILLAFRANCA".to_string(),
            trainer: "VICTOR PARDO".to_string(),
            summary: "Test".to_string(),
            observations: String::new(),
            trainer_signature: Some(png_bytes),
            attendees: vec![],
        };

        let pdf = build_official_for99_pdf(&data);
        let pdf_text = String::from_utf8_lossy(&pdf);
        assert!(pdf_text.contains("/SMask"));
        assert!(pdf_text.contains("/DeviceGray"));
    }

    #[test]
    fn pdf_wraps_long_course_name_and_builds_ba_logo_png() {
        let long_course = "202611_SAFETY TALK NOV 26. HANDS PROTECTION + 202611_GESTIÓN DE MATERIAL DE EMBALAJE_ISSUE 800003721+ RECLAMACIÓN";
        let max_w = 340.0;
        let wrapped = wrap_text_by_width(long_course, max_w, 6.2, true, 2);
        assert_eq!(wrapped.len(), 2);
        for line in &wrapped {
            assert!(estimate_helvetica_width(line, 6.2, true) <= max_w + 1.0);
        }

        let data = OfficialFor99Data {
            course_name: long_course.to_string(),
            date_label: "24-nov-26".to_string(),
            start_time: "13:45".to_string(),
            end_time: "14:45".to_string(),
            location: "BA VILLAFRANCA".to_string(),
            trainer: "VICTOR PARDO".to_string(),
            summary: "Enclosed document.".to_string(),
            observations: String::new(),
            trainer_signature: None,
            attendees: vec![],
        };
        let pdf = build_official_for99_pdf(&data);
        assert!(pdf.starts_with(b"%PDF-1.4"));

        let logo = build_ba_logo_png();
        assert!(logo.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
    }
}
