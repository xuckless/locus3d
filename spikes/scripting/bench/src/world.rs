//! The stand-in for the ECS: transforms as ten floats, entity ids shaped like Bevy's.

use std::cell::RefCell;

pub type Transform = [f32; 10];
/// Bevy ids carry a generation in the high half; the index is the low half.
const GENERATION: u64 = 1 << 32;

thread_local!(static TRANSFORMS: RefCell<Vec<Transform>> = const { RefCell::new(Vec::new()) });

pub fn reset(count: usize) {
    let grid = |i: usize| {
        [
            (i % 100) as f32,
            1.0,
            (i / 100) as f32,
            0.0,
            0.0,
            0.0,
            1.0,
            1.0,
            1.0,
            1.0,
        ]
    };
    TRANSFORMS.set((0..count).map(grid).collect());
}

/// A value every engine must agree on, up to float rounding of the last bits.
pub fn checksum() -> f64 {
    TRANSFORMS.with_borrow(|all| all.iter().flatten().map(|&v| f64::from(v)).sum())
}

pub fn query() -> Vec<u64> {
    TRANSFORMS.with_borrow(|all| (0..all.len() as u64).map(|i| i | GENERATION).collect())
}

pub fn read(id: u64) -> Transform {
    TRANSFORMS.with_borrow(|all| all[id as u32 as usize])
}

pub fn write(id: u64, value: Transform) {
    TRANSFORMS.with_borrow_mut(|all| all[id as u32 as usize] = value);
}

pub fn read_all(ids: &[u64]) -> Vec<f32> {
    ids.iter().flat_map(|&id| read(id)).collect()
}

pub fn write_all(ids: &[u64], values: &[f32]) {
    for (&id, value) in ids.iter().zip(values.as_chunks::<10>().0) {
        write(id, *value);
    }
}

/// The record's shape in JavaScript: object, then its fields, in the order of `Transform`.
pub const SHAPE: [(&str, &[&str]); 3] = [
    ("translation", &["x", "y", "z"]),
    ("rotation", &["x", "y", "z", "w"]),
    ("scale", &["x", "y", "z"]),
];
