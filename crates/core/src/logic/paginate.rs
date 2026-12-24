//! Splitting a list into pages.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// 1-based, always within `1..=last`.
    pub current: usize,
    pub last: usize,
    pub total: usize,
    /// The items on this page, as indices into the list.
    pub range: Range<usize>,
}

impl Page {
    pub fn new(total: usize, page: usize, per_page: usize) -> Self {
        let per_page = per_page.max(1);
        let last = total.div_ceil(per_page).max(1);
        let current = page.clamp(1, last);
        let start = (current - 1) * per_page;
        Self { current, last, total, range: start..(start + per_page).min(total) }
    }

    /// Number of the first item shown, counting from 1; 0 when there are none.
    pub fn from(&self) -> usize {
        if self.total == 0 { 0 } else { self.range.start + 1 }
    }

    pub fn to(&self) -> usize {
        self.range.end
    }

    pub fn previous(&self) -> Option<usize> {
        (self.current > 1).then(|| self.current - 1)
    }

    pub fn next(&self) -> Option<usize> {
        (self.current < self.last).then_some(self.current + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_knows_its_range_and_neighbours() {
        let p = Page::new(25, 2, 10);
        assert_eq!(p.range, 10..20);
        assert_eq!((p.current, p.last, p.total), (2, 3, 25));
        assert_eq!((p.from(), p.to()), (11, 20));
        assert_eq!((p.previous(), p.next()), (Some(1), Some(3)));
    }

    #[test]
    fn the_last_page_may_be_short() {
        let p = Page::new(25, 3, 10);
        assert_eq!(p.range, 20..25);
        assert_eq!((p.previous(), p.next()), (Some(2), None));
    }

    #[test]
    fn out_of_range_pages_are_clamped() {
        assert_eq!(Page::new(25, 99, 10).current, 3);
        assert_eq!(Page::new(25, 0, 10).current, 1);
    }

    #[test]
    fn an_empty_list_has_one_empty_page() {
        let p = Page::new(0, 1, 10);
        assert_eq!(p.range, 0..0);
        assert_eq!((p.from(), p.to(), p.last), (0, 0, 1));
        assert_eq!((p.previous(), p.next()), (None, None));
    }

    #[test]
    fn a_page_size_of_zero_does_not_divide_by_zero() {
        assert_eq!(Page::new(3, 1, 0).last, 3);
    }
}
