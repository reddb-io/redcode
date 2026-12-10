//! 1:1 port of `packages/app/src/runtime/persistence/equality.ts`.

pub fn same<T: PartialEq>(a: Option<&[T]>, b: Option<&[T]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_optional_slices_elementwise() {
        assert!(same::<i32>(None, None));
        assert!(!same(Some(&[1, 2][..]), None));
        assert!(!same(None, Some(&[1, 2][..])));
        assert!(same(Some(&[1, 2][..]), Some(&[1, 2][..])));
        assert!(!same(Some(&[1, 2][..]), Some(&[1, 3][..])));
        assert!(!same(Some(&[1, 2][..]), Some(&[1][..])));
    }
}
