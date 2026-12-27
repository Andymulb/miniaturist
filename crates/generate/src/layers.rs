//! The layers that all networks share. One object at a time, so every tensor is [rows, channels].

use candle_core::{DType, Device, Tensor};

use crate::{
    Error, Result,
    kernels::{Call, Grid},
    weights::Weights,
};

/// Matrix product and bias.
pub struct Linear {
    /// [in, out], a view of the stored [out, in]
    weight: Tensor,
    /// [out]
    pub bias: Option<Tensor>,
}

impl Linear {
    /// Reads `name.weight` and, if there is one, `name.bias`.
    pub fn load(file: &Weights, name: &str, kind: DType, device: &Device) -> Result<Self> {
        let weight = file.get_as(&format!("{name}.weight"), kind, device)?.t()?;
        let bias = format!("{name}.bias");
        let bias = if file.has(&bias) { Some(file.get_as(&bias, kind, device)?) } else { None };
        Ok(Self { weight, bias })
    }

    /// A convolution that steps from patch to patch: the same as one matrix product per patch.
    pub fn load_patches(file: &Weights, name: &str, device: &Device) -> Result<Self> {
        let weight = file.get(&format!("{name}.weight"), device)?.flatten_from(1)?.t()?;
        Ok(Self { weight, bias: Some(file.get(&format!("{name}.bias"), device)?) })
    }

    /// A layer without bias whose result is three results side by side, as three layers.
    pub fn split(self) -> Result<[Self; 3]> {
        let width = self.weight.dim(1)? / 3;
        let part = |i: usize| self.weight.narrow(1, i * width, width);
        Ok([part(0)?, part(1)?, part(2)?].map(|weight| Self { weight, bias: None }))
    }

    /// Without the bias, for kernels that add it themselves.
    pub fn product(&self, x: &Tensor) -> Result<Tensor> {
        Ok(x.matmul(&self.weight)?)
    }

    /// The whole layer.
    pub fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let y = self.product(x)?;
        let Some(bias) = &self.bias else { return Ok(y) };
        let (rows, width) = y.dims2()?;
        if width % 4 != 0 {
            return Ok(y.broadcast_add(bias)?);
        }
        let g = width / 4;
        let grid = Grid::Threads([g, rows], [64.min(g), 8]);
        Call { name: "add_bias", more: &[bias], numbers: [g as u32, 0, 0, 0], grid }.change(&y)?;
        Ok(y)
    }

    /// x + the layer's result for `h`, without another copy.
    pub fn add_to(&self, x: &Tensor, h: &Tensor) -> Result<Tensor> {
        let Some(bias) = &self.bias else { return Ok((x + self.product(h)?)?) };
        let h = self.product(h)?;
        residual(&h, x, bias, None)?;
        Ok(h)
    }
}

/// h = x + gate * (h + bias), in place on `h`.
pub fn residual(h: &Tensor, x: &Tensor, bias: &Tensor, gate: Option<&Tensor>) -> Result<()> {
    let (rows, width) = h.dims2()?;
    let g = width / 4;
    // the kernel wants a buffer in any case, and ignores it when the switch is off
    let more = [x, bias, gate.unwrap_or(bias)];
    let numbers = [g as u32, gate.is_some() as u32, 0, 0];
    Call { name: "residual", more: &more, numbers, grid: Grid::Threads([g, rows], [64.min(g), 8]) }
        .change(h)?;
    Ok(())
}

/// Layer norm with fixed or learned scale and shift.
pub struct Norm {
    /// [shift | scale] in f32
    learned: Tensor,
    width: usize,
    epsilon: f32,
}

impl Norm {
    /// Reads `name.weight` and `name.bias`.
    pub fn load(file: &Weights, name: &str, epsilon: f32, device: &Device) -> Result<Self> {
        let part = |n: &str| file.get_as(&format!("{name}.{n}"), DType::F32, device);
        let learned = Tensor::cat(&[part("bias")?, part("weight")?], 0)?;
        Ok(Self { width: learned.dim(0)? / 2, learned, epsilon })
    }

    /// A norm without weights.
    pub fn plain(width: usize, epsilon: f32, device: &Device) -> Result<Self> {
        let zero = Tensor::zeros(width, DType::F32, device)?;
        let one = Tensor::ones(width, DType::F32, device)?;
        Ok(Self { learned: Tensor::cat(&[zero, one], 0)?, width, epsilon })
    }

    /// Computed in f32, given back in the type of `x`.
    pub fn forward(&self, x: &Tensor) -> Result<Tensor> {
        norm(x, &self.learned, false, self.width, self.epsilon)
    }
}

/// Layer norm, then `* scale + shift`, or `* (1 + scale) + shift`.
pub fn norm(x: &Tensor, shift_scale: &Tensor, add_one: bool, width: usize, epsilon: f32) -> Result<Tensor> {
    let rows = x.dim(0)?;
    let numbers = [width as u32, add_one as u32, epsilon.to_bits(), 0];
    let grid = Grid::Groups([rows, 1], [32, 1]);
    Ok(Call { name: "norm", more: &[shift_scale], numbers, grid }.make(x, (rows, width))?)
}

/// Brings a result to the processor. Waits for the graphics chip first, because only that reports its errors
/// (Candle #4276), and refuses numbers that can't be right.
pub fn fetch(x: &Tensor, what: &'static str) -> Result<Vec<f32>> {
    x.device().synchronize()?;
    let v = x.to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
    if v.iter().any(|v| !v.is_finite()) || v.iter().all(|a| *a == v[0]) {
        return Err(Error::Unusable(what));
    }
    Ok(v)
}
