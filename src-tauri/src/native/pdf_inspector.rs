use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PdfInspectParams {
    selection_id: String,
    range: String,
}

impl NativeBackend {
    pub(super) fn inspect_pdf(&self, params: Value) -> Result<Value, BackendError> {
        let request: PdfInspectParams = decode(params)?;
        if request.selection_id.len() != 36
            || uuid::Uuid::parse_str(&request.selection_id).is_err()
            || request.range.len() > 1024
        {
            return Err(BackendError::invalid_params());
        }
        let caller = self.caller_identity()?;
        let mut file = self.selections.open_pdf(&request.selection_id, &caller)?;
        let facts = crate::pdf::inspect_file(&mut file)
            .map_err(|_| BackendError::validation("PDF inspection failed"))?;
        let fresh_caller = self.caller_identity()?;
        self.selections
            .resolve_pdf(&request.selection_id, &fresh_caller)?;
        encode(pdf_inspect_response(&facts, &request.range))
    }
}

#[cfg(test)]
mod tests {
    use super::super::pdf_inspect_response;

    fn inspection(encrypted: bool, rotations: &[i64]) -> crate::pdf::PdfInspection {
        crate::pdf::PdfInspection {
            page_count: rotations.len(),
            pages: rotations
                .iter()
                .map(|rotation| crate::pdf::PdfPageInspection {
                    object_id: (1, 0),
                    object_hash: String::new(),
                    media_box: vec![],
                    crop_box: vec![],
                    rotation: *rotation,
                    content_hash: String::new(),
                    annotations: 0,
                    links: 0,
                    widgets: 0,
                })
                .collect(),
            catalog_entry_hashes: Default::default(),
            metadata_xml_self_contained: false,
            empty_outline_tree: false,
            info_hash: None,
            embedded_file_hashes: Default::default(),
            incremental_revisions: 1,
            object_stream_count: 0,
            encrypted,
            signed: false,
        }
    }

    #[test]
    fn empty_range_and_encrypted_pdf_have_null_range_fields() {
        let empty = pdf_inspect_response(&inspection(false, &[0, 90]), "");
        assert_eq!(empty.selected_count, None);
        assert_eq!(empty.range_valid, None);
        let encrypted = pdf_inspect_response(&inspection(true, &[]), "1");
        assert_eq!(encrypted.selected_count, None);
        assert_eq!(encrypted.range_valid, None);
    }

    #[test]
    fn valid_and_invalid_ranges_return_count_only_when_valid() {
        let facts = inspection(false, &[0, 90, 180]);
        let valid = pdf_inspect_response(&facts, "1,3");
        assert_eq!(valid.selected_count, Some(2));
        assert_eq!(valid.range_valid, Some(true));
        let invalid = pdf_inspect_response(&facts, "1-4");
        assert_eq!(invalid.selected_count, None);
        assert_eq!(invalid.range_valid, Some(false));
    }

    #[test]
    fn response_caps_page_metadata_at_first_hundred() {
        let rotations = vec![0; 101];
        let result = pdf_inspect_response(&inspection(false, &rotations), "");
        assert_eq!(result.pages.len(), 100);
        assert!(result.truncated);
        assert_eq!(result.pages[0].number, 1);
        assert_eq!(result.pages[99].number, 100);
    }
}
