//! What every list answers: `NotePage`, `FilePage`... of `api/openapi`, which
//! differ only in their items.
use common::paginate::{Cursor, Page};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PageResponse<T> {
    items: Vec<T>,
    /// Absent on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    next_cursor: Option<Cursor>,
}

/// Read model -> wire type, item by item.
impl<View, T: From<View>> From<Page<View>> for PageResponse<T> {
    fn from(page: Page<View>) -> Self {
        Self {
            items: page.items.into_iter().map(T::from).collect(),
            next_cursor: page.next,
        }
    }
}
