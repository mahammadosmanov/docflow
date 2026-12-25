use super::*;

use super::signed_comparison::private_pdf_copy;
use crate::{
    cap_fs::{CapabilityRoot, DirectoryAccess},
    ocr::render_page_thumbnail_data_url,
};

/// One page at a time. Separate from the comparison lock, which rejects instead of waiting.
static RENDER_LOCK: Mutex<()> = Mutex::new(());

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReviewPageRequest {
    item_id: String,
}

impl NativeBackend {
    /// Renders the first page of one listed review file. It never changes the file
    /// and gives the review plan no input.
    pub(super) fn review_page_preview(&self, params: Value) -> Result<Value, BackendError> {
        let request: ReviewPageRequest = decode(params)?;
        let resolve = || {
            self.selections.resolve_scope(
                &request.item_id,
                &self.caller_identity()?,
                SelectionScope::ReviewItem,
            )
        };
        let path = resolve()?;
        let _render = RENDER_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let parent = path.parent().ok_or_else(page_unavailable)?;
        let source = CapabilityRoot::open_with_access(parent, DirectoryAccess::ReadOnly)
            .and_then(|root| root.authorize(&path)?.anchor()?.open_read())
            .map_err(|_| page_unavailable())?;
        let (_directory, private_pdf) = private_pdf_copy(source).map_err(|_| page_unavailable())?;
        let image =
            render_page_thumbnail_data_url(&private_pdf, 0).map_err(|_| page_unavailable())?;
        // The user or session can change while the page renders.
        resolve()?;
        Ok(json!({ "image": image }))
    }
}

fn page_unavailable() -> BackendError {
    BackendError::validation("error.review.pageUnavailable")
}
