//! The binary numbers a glTF file refers to.

use super::{File, MISSING, json::BufferView};
use crate::files::{
    Fault,
    numbers::{Encoding, Kind, Numbers},
};

/// Numbers in rows, one row per point or corner.
pub struct Rows<'a> {
    pub count: usize,
    bytes: &'a [u8],
    /// Bytes from one row to the next.
    stride: usize,
    kind: Kind,
    /// True if whole numbers stand for shares of the highest one.
    normalized: bool,
}

impl<'a> File<'a> {
    /// The numbers of an accessor, which has to have at least `width` of them in a row.
    pub fn rows(&self, accessor: usize, width: usize) -> Result<Rows<'a>, Fault> {
        let accessor = self.json.accessors.get(accessor).ok_or(MISSING)?;
        if accessor.sparse.is_some() {
            return Err("it has sparse accessors, which the app doesn't read".into());
        }
        let (kind, size) = match accessor.component_type {
            5120 => (Kind::I8, 1),
            5121 => (Kind::U8, 1),
            5122 => (Kind::I16, 2),
            5123 => (Kind::U16, 2),
            5125 => (Kind::U32, 4),
            5126 => (Kind::F32, 4),
            other => return Err(format!("it has numbers of an unknown type, {other}").into()),
        };
        let columns = match accessor.shape.as_str() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            other => return Err(format!("it has rows of an unknown shape, {other}").into()),
        };
        let (view, bytes) = self.view(accessor.buffer_view.ok_or(MISSING)?)?;
        let bytes = bytes.get(accessor.byte_offset..).ok_or(MISSING)?;
        let row = columns * size;
        let stride = usize::from(view.byte_stride).max(row);
        let room = (bytes.len() + stride - row) / stride;
        if columns < width || accessor.count > room {
            return Err(MISSING.into());
        }
        Ok(Rows { count: accessor.count, bytes, stride, kind, normalized: accessor.normalized })
    }

    /// A buffer view and its bytes.
    pub fn view(&self, view: usize) -> Result<(&BufferView, &'a [u8]), Fault> {
        let view = self.json.buffer_views.get(view).ok_or(MISSING)?;
        if view.buffer != 0 {
            return Err("a part of it is in another file".into());
        }
        let bytes = self.data.get(view.byte_offset..).and_then(|bytes| bytes.get(..view.byte_length));
        Ok((view, bytes.ok_or(MISSING)?))
    }
}

impl Rows<'_> {
    /// The first numbers of the rows for some points, whose numbers go up.
    pub fn pick<const N: usize>(&self, points: &[u32]) -> Result<impl Iterator<Item = [f64; N]>, Fault> {
        match points.last() {
            Some(&last) if last as usize >= self.count => Err(MISSING.into()),
            _ => Ok(points.iter().map(|&point| self.get(point as usize))),
        }
    }

    /// The first numbers of a row, or zeros if there is no such row.
    pub fn get<const N: usize>(&self, row: usize) -> [f64; N] {
        let rest = self.bytes.get(row * self.stride..).unwrap_or_default();
        let mut numbers = Numbers { rest, encoding: Encoding::LittleEndian };
        std::array::from_fn(|_| {
            let number = numbers.next(self.kind).unwrap_or_default();
            if self.normalized { (number / self.kind.one()).max(-1.0) } else { number }
        })
    }
}
