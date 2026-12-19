// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::vec::Vec;
use core::marker::PhantomData;
use core::ops::Range;

pub(crate) trait TypedIndex: Copy {
    fn new(value: usize) -> Self;
    fn get(self) -> usize;
}

macro_rules! index_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub(crate) struct $name(usize);

        impl TypedIndex for $name {
            fn new(value: usize) -> Self {
                Self(value)
            }

            fn get(self) -> usize {
                self.0
            }
        }
    };
}

index_type!(ClusterIndex);
index_type!(ConstructIndex);
index_type!(LineIndex);
index_type!(BreakIndex);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IndexVec<I, T> {
    values: Vec<T>,
    index: PhantomData<fn(I) -> I>,
}

impl<I, T> IndexVec<I, T> {
    pub(crate) const fn empty() -> Self {
        Self::from_vec(Vec::new())
    }

    pub(crate) const fn from_vec(values: Vec<T>) -> Self {
        Self {
            values,
            index: PhantomData,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.values.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub(crate) fn push(&mut self, value: T) {
        self.values.push(value);
    }

    pub(crate) fn last(&self) -> Option<&T> {
        self.values.last()
    }

    pub(crate) fn iter(&self) -> core::slice::Iter<'_, T> {
        self.values.iter()
    }

    pub(crate) fn as_slice(&self) -> &[T] {
        &self.values
    }
}

impl<I: TypedIndex, T> IndexVec<I, T> {
    pub(crate) fn get(&self, index: I) -> Option<&T> {
        self.values.get(index.get())
    }

    pub(crate) fn get_mut(&mut self, index: I) -> Option<&mut T> {
        self.values.get_mut(index.get())
    }

    pub(crate) fn iter_enumerated(&self) -> impl Iterator<Item = (I, &T)> {
        self.values
            .iter()
            .enumerate()
            .map(|(index, value)| (I::new(index), value))
    }

    pub(crate) fn range_of(&self, range: Range<I>) -> Option<&[T]> {
        self.values.get(range.start.get()..range.end.get())
    }
}

#[cfg(test)]
mod tests {
    use super::{ClusterIndex, IndexVec, TypedIndex as _};

    #[test]
    fn typed_access_preserves_positions_and_ranges() {
        let mut values =
            IndexVec::<ClusterIndex, i32>::from_vec(alloc::vec![10_i32, 20_i32, 30_i32]);
        assert_eq!(values.get(ClusterIndex::new(1)), Some(&20_i32));
        assert_eq!(
            values.range_of(ClusterIndex::new(1)..ClusterIndex::new(3)),
            Some(&[20_i32, 30_i32][..])
        );
        assert_eq!(
            values
                .iter_enumerated()
                .map(|(index, _)| index.get())
                .collect::<alloc::vec::Vec<_>>(),
            [0, 1, 2]
        );
        *values.get_mut(ClusterIndex::new(2)).expect("present index") = 31_i32;
        assert_eq!(values.as_slice(), [10_i32, 20_i32, 31_i32]);
    }
}
