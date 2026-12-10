//! Page requests and pages of results, for list queries that outgrow
//! "return everything". The limit is clamped here, once, so no adapter has
//! to trust a number that came from a query string.

/// What a caller asks for: at most `limit` items after skipping `offset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    limit: u32,
    offset: u64,
}

impl PageRequest {
    pub const DEFAULT_LIMIT: u32 = 50;
    pub const MAX_LIMIT: u32 = 200;

    /// `None` means the default; values above `MAX_LIMIT` are clamped and 0
    /// becomes 1.
    pub fn new(limit: Option<u32>, offset: Option<u64>) -> Self {
        Self {
            limit: limit
                .unwrap_or(Self::DEFAULT_LIMIT)
                .clamp(1, Self::MAX_LIMIT),
            offset: offset.unwrap_or(0),
        }
    }

    pub fn limit(self) -> u32 {
        self.limit
    }

    pub fn offset(self) -> u64 {
        self.offset
    }

    /// Ask the store for one item more than the page holds: if it arrives,
    /// there is a next page.
    pub fn fetch(self) -> u32 {
        self.limit + 1
    }
}

impl Default for PageRequest {
    fn default() -> Self {
        Self::new(None, None)
    }
}

/// One page of results, and the offset of the next one if there is more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_offset: Option<u64>,
}

impl<T> Page<T> {
    /// From what the store returned for `request.fetch()` items.
    pub fn from_fetched(request: PageRequest, mut fetched: Vec<T>) -> Self {
        let limit = request.limit as usize;
        let more = fetched.len() > limit;
        fetched.truncate(limit);
        Self {
            next_offset: more.then(|| request.offset + u64::from(request.limit)),
            items: fetched,
        }
    }

    pub fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U> {
        Page {
            items: self.items.into_iter().map(f).collect(),
            next_offset: self.next_offset,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_is_clamped() {
        assert_eq!(PageRequest::new(None, None).limit(), 50);
        assert_eq!(PageRequest::new(Some(0), None).limit(), 1);
        assert_eq!(PageRequest::new(Some(10_000), None).limit(), 200);
    }

    #[test]
    fn an_extra_item_means_a_next_page() {
        let request = PageRequest::new(Some(2), Some(4));
        let page = Page::from_fetched(request, vec![1, 2, 3]);
        assert_eq!(page.items, vec![1, 2]);
        assert_eq!(page.next_offset, Some(6));
        let last = Page::from_fetched(request, vec![1, 2]);
        assert_eq!(last.next_offset, None);
    }
}
