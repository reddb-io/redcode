//! 1:1 port of `packages/app/src/session/timeline/virtual-items.ts`.

pub fn filter_virtual_indexes(indexes: &[isize], count: usize) -> Vec<usize> {
    indexes
        .iter()
        .filter_map(|&index| {
            if index >= 0 && (index as usize) < count {
                Some(index as usize)
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_out_of_bounds_and_negative_indexes() {
        assert_eq!(filter_virtual_indexes(&[-1, 0, 2, 3, 5], 3), vec![0, 2]);
        assert_eq!(filter_virtual_indexes(&[0, 1], 0), Vec::<usize>::new());
    }
}
