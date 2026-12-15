//! The `limit` and `cursor` parameters of `api/openapi/component/pagination.yaml`,
//! the same for every list.
use common::paginate::{Cursor, PageRequest};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(super) struct PageQuery {
    limit: Option<u32>,
    cursor: Option<Cursor>,
}

impl From<PageQuery> for PageRequest {
    fn from(query: PageQuery) -> Self {
        Self::new(query.limit, query.cursor)
    }
}
