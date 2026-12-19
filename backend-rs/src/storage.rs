use base64::{
    engine::general_purpose::{STANDARD as BASE64, URL_SAFE as BASE64_URL},
    Engine as _,
};
use std::path::{Component, Path, PathBuf};
use tokio::fs;
use uuid::Uuid;

use crate::error::AppError;

const MAX_SIGNATURE_BASE64_LEN: usize = 700_000;
const PNG_MAGIC: [u8; 4] = [0x89, 0x50, 0x4E, 0x47];
const JPEG_MAGIC: [u8; 3] = [0xFF, 0xD8, 0xFF];

#[derive(Debug, Clone)]
pub struct StorageService {
    upload_dir: PathBuf,
}

impl StorageService {
    pub fn new(upload_dir: impl Into<PathBuf>) -> Self {
        Self {
            upload_dir: upload_dir.into(),
        }
    }

    pub async fn save_signature(&self, base64_data: &str) -> Result<String, AppError> {
        let trimmed = base64_data.trim();
        if trimmed.is_empty() {
            return Err(AppError::BadRequest(
                "La firma no puede estar vacía.".to_string(),
            ));
        }
        if trimmed.len() > MAX_SIGNATURE_BASE64_LEN {
            return Err(AppError::BadRequest(
                "La firma supera el tamaño máximo permitido.".to_string(),
            ));
        }

        let (ext, b64_payload, expected_magic): (&str, &str, &[u8]) =
            if let Some(rest) = trimmed.strip_prefix("data:image/png;base64,") {
                ("png", rest, &PNG_MAGIC)
            } else if let Some(rest) = trimmed.strip_prefix("data:image/jpeg;base64,") {
                ("jpg", rest, &JPEG_MAGIC)
            } else {
                return Err(AppError::BadRequest(
                    "Formato de firma inválido. Solo se admite PNG o JPEG en Base64.".to_string(),
                ));
            };

        let bytes = BASE64
            .decode(b64_payload.trim())
            .map_err(|_| AppError::BadRequest("Firma Base64 malformada.".to_string()))?;

        if !bytes.starts_with(expected_magic) {
            return Err(AppError::BadRequest(
                "Contenido binario de la firma no coincide con la cabecera de imagen.".to_string(),
            ));
        }

        fs::create_dir_all(&self.upload_dir)
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Error creando directorio: {e}")))?;

        let filename = format!("{}.{ext}", Uuid::new_v4());
        let target = self.resolve_safe_path(&self.upload_dir, &filename)?;
        fs::write(&target, &bytes)
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Error guardando firma: {e}")))?;

        Ok(filename)
    }

    pub async fn load_signature(&self, file_name: &str) -> Result<Option<Vec<u8>>, AppError> {
        let path = self.resolve_safe_path(&self.upload_dir, file_name)?;
        match fs::read(&path).await {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(AppError::Internal(anyhow::anyhow!(
                "Error leyendo firma: {e}"
            ))),
        }
    }

    /// Resolves raw signature bytes from a DB reference (skips `ADMIN_MANUAL_CHECKOUT`,
    /// handles `data:image/...;base64,...`, local disk files, and raw Base64 fallback).
    pub async fn resolve_signature_bytes(&self, raw: Option<&str>) -> Option<Vec<u8>> {
        let sig = raw.map(str::trim).filter(|s| !s.is_empty())?;
        if sig == "ADMIN_MANUAL_CHECKOUT" {
            return None;
        }
        if sig.starts_with("data:image") {
            let (_, b64) = sig.split_once(',')?;
            let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
            return BASE64
                .decode(&cleaned)
                .or_else(|_| BASE64_URL.decode(&cleaned))
                .ok()
                .filter(|b| !b.is_empty());
        }
        if let Ok(Some(bytes)) = self.load_signature(sig).await {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
        let cleaned: String = sig.chars().filter(|c| !c.is_whitespace()).collect();
        BASE64
            .decode(&cleaned)
            .or_else(|_| BASE64_URL.decode(&cleaned))
            .ok()
            .filter(|b| !b.is_empty())
    }

    pub async fn save_formation_document(
        &self,
        formation_id: i32,
        original_filename: &str,
        bytes: &[u8],
    ) -> Result<(String, String), AppError> {
        if bytes.is_empty() {
            return Err(AppError::BadRequest(
                "El archivo adjunto no puede estar vacío.".to_string(),
            ));
        }
        if formation_id <= 0 {
            return Err(AppError::BadRequest(
                "Identificador de formación inválido.".to_string(),
            ));
        }
        let clean_name = sanitize_filename(original_filename);
        let formations_root = self.upload_dir.join("formations");
        let dir = self.resolve_safe_path(&formations_root, &formation_id.to_string())?;
        fs::create_dir_all(&dir).await.map_err(|e| {
            AppError::Internal(anyhow::anyhow!(
                "Error creando directorio de documentos: {e}"
            ))
        })?;

        let stored_name = format!("{}_{clean_name}", Uuid::new_v4());
        let target = self.resolve_safe_path(&dir, &stored_name)?;
        fs::write(&target, bytes)
            .await
            .map_err(|e| AppError::Internal(anyhow::anyhow!("Error guardando documento: {e}")))?;

        let item_id = format!("local:{formation_id}/{stored_name}");
        Ok((clean_name, item_id))
    }

    pub async fn read_formation_document(
        &self,
        formation_id: i32,
        item_id: &str,
    ) -> Result<Vec<u8>, AppError> {
        let Some(rel) = item_id.strip_prefix("local:") else {
            return Err(AppError::BadGateway(
                "El documento externo en OneDrive no está disponible sin sincronización configurada."
                    .to_string(),
            ));
        };

        let expected_prefix = format!("{formation_id}/");
        let Some(stored_name) = rel.strip_prefix(&expected_prefix) else {
            return Err(AppError::Forbidden(
                "El documento no pertenece a esta formación.".to_string(),
            ));
        };

        if formation_id <= 0 {
            return Err(AppError::BadRequest(
                "Identificador de formación inválido.".to_string(),
            ));
        }
        let formations_root = self.upload_dir.join("formations");
        let dir = self.resolve_safe_path(&formations_root, &formation_id.to_string())?;
        let path = self.resolve_safe_path(&dir, stored_name)?;
        fs::read(&path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::NotFound("Documento no encontrado en almacenamiento local.".to_string())
            } else {
                AppError::Internal(anyhow::anyhow!("Error leyendo documento: {e}"))
            }
        })
    }

    pub fn resolve_safe_path(&self, base_dir: &Path, filename: &str) -> Result<PathBuf, AppError> {
        let rel_path = Path::new(filename);
        let mut components = rel_path.components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(part)), None) => {
                let candidate = base_dir.join(part);
                if !candidate.starts_with(base_dir) {
                    return Err(AppError::BadRequest(
                        "Ruta de archivo inválida.".to_string(),
                    ));
                }
                Ok(candidate)
            }
            _ => Err(AppError::BadRequest(
                "Nombre de archivo inválido (posible path traversal).".to_string(),
            )),
        }
    }
}

fn sanitize_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "document".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_path_traversal_in_resolve_safe_path() {
        let svc = StorageService::new("uploads/signatures");
        let base = Path::new("uploads/signatures");
        assert!(svc.resolve_safe_path(base, "../etc/passwd").is_err());
        assert!(svc.resolve_safe_path(base, "sub/file.png").is_err());
        assert!(svc.resolve_safe_path(base, "/abs/file.png").is_err());
        assert!(svc.resolve_safe_path(base, "valid_sig.png").is_ok());
    }

    #[tokio::test]
    async fn save_signature_validates_format_magic_and_size() {
        let tmp = std::env::temp_dir().join(format!("sc_sig_test_{}", Uuid::new_v4()));
        let svc = StorageService::new(&tmp);

        assert!(svc.save_signature("").await.is_err());
        assert!(svc
            .save_signature("data:image/gif;base64,R0lGODlh")
            .await
            .is_err());

        // PNG header declarado pero contenido JPEG/basura
        let bad_magic = format!("data:image/png;base64,{}", BASE64.encode(b"not_a_png"));
        assert!(svc.save_signature(&bad_magic).await.is_err());

        // Oversize > 700_000
        let huge = format!("data:image/png;base64,{}", "A".repeat(700_001));
        assert!(svc.save_signature(&huge).await.is_err());

        // PNG válido mínimo (magic bytes + chunk mínimo)
        let mut png_bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        png_bytes.extend_from_slice(&[0u8; 8]);
        let valid_png = format!("data:image/png;base64,{}", BASE64.encode(&png_bytes));
        let saved = svc.save_signature(&valid_png).await.unwrap();
        assert!(saved.ends_with(".png"));
        assert!(tmp.join(&saved).exists());

        let loaded = svc.load_signature(&saved).await.unwrap().unwrap();
        assert_eq!(loaded, png_bytes);
        assert!(svc.load_signature("missing.png").await.unwrap().is_none());
        assert!(svc.load_signature("../escape.png").await.is_err());

        let _ = fs::remove_dir_all(&tmp).await;
    }

    #[tokio::test]
    async fn save_and_read_formation_document_round_trip() {
        let tmp = std::env::temp_dir().join(format!("sc_doc_test_{}", Uuid::new_v4()));
        let svc = StorageService::new(&tmp);

        let (name, item_id) = svc
            .save_formation_document(10, "../../my doc (1).pdf", b"%PDF-1.4\n...")
            .await
            .unwrap();
        assert_eq!(name, "my_doc__1_.pdf");
        assert!(item_id.starts_with("local:10/"));

        let content = svc.read_formation_document(10, &item_id).await.unwrap();
        assert_eq!(content, b"%PDF-1.4\n...");
        assert!(svc.read_formation_document(99, &item_id).await.is_err());
        assert!(svc
            .read_formation_document(10, "onedrive-id-123")
            .await
            .is_err());

        let _ = fs::remove_dir_all(&tmp).await;
    }
}
