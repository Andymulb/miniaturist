//! Runs our own Metal kernels (`glue.metal`) inside Candle's stream of commands, through its custom operations.
//!
//! Candle's matrix product and attention are fast. Its broadcasts, gathers and transposed copies are not, because
//! they compute every address with 64-bit divisions, which these graphics chips must emulate.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use candle_core::{
    CpuStorage, CustomOp1, DType, Error, InplaceOp1, Layout, MetalStorage, Result, Shape, Storage, Tensor,
    backend::BackendStorage, bail,
};
use candle_metal_kernels::metal::{Buffer, ComputePipeline, Library};
use objc2_metal::{MTLResourceOptions, MTLSize};

const SOURCE: &str = include_str!("glue.metal");

/// The compiled kernels. They belong to the one graphics chip that a Mac with Apple chip has.
static COMPILED: Mutex<Option<(Library, HashMap<String, ComputePipeline>)>> = Mutex::new(None);

fn pipeline(storage: &MetalStorage, name: String) -> Result<ComputePipeline> {
    let device = storage.device().metal_device();
    let mut compiled = COMPILED.lock().unwrap_or_else(PoisonError::into_inner);
    if compiled.is_none() {
        let library = device.new_library_with_source(SOURCE, None).map_err(Error::wrap)?;
        *compiled = Some((library, HashMap::new()));
    }
    let Some((library, known)) = compiled.as_mut() else { bail!("no kernels") };
    if let Some(p) = known.get(&name) {
        return Ok(p.clone());
    }
    let function = library.get_function(&name, None).map_err(Error::wrap)?;
    let p = device.new_compute_pipeline_state_with_function(&function).map_err(Error::wrap)?;
    known.insert(name, p.clone());
    Ok(p)
}

/// How the work is cut up: width and height of the whole, then of one group.
#[derive(Clone, Copy)]
pub enum Grid {
    /// The whole is counted in threads.
    Threads([usize; 2], [usize; 2]),
    /// The whole is counted in groups.
    Groups([usize; 2], [usize; 2]),
}

/// One call of a kernel. Order of its buffers: the tensor it is called on, `more`, the output (unless the call
/// changes the first tensor in place), `numbers`. All tensors must be contiguous.
pub struct Call<'a> {
    /// Name in `glue.metal`, without the type.
    pub name: &'static str,
    /// Further inputs.
    pub more: &'a [&'a Tensor],
    /// Sizes and switches, see the kernel.
    pub numbers: [u32; 4],
    /// How the work is cut up.
    pub grid: Grid,
}

/// From this size in bytes on, a buffer gets exactly the size it needs.
const LARGE: usize = 1 << 28;

/// Memory on the graphics chip. Candle rounds every buffer up to the next power of two and keeps it for later; for the
/// large ones of the shape decoder, that would take up to twice the memory.
fn buffer(storage: &MetalStorage, count: usize, kind: DType) -> Result<Arc<Buffer>> {
    let size = count * kind.size_in_bytes();
    if size < LARGE {
        return storage.device().new_buffer_builder().with_size_for(count, kind).build();
    }
    // the same kind of memory as Candle's own
    let options = MTLResourceOptions::StorageModePrivate | MTLResourceOptions::HazardTrackingModeUntracked;
    let buffer = storage.device().metal_device().new_buffer(size, options).map_err(Error::wrap)?;
    Ok(Arc::new(buffer))
}

/// A tensor of the type of `like` whose numbers have to be written before anybody reads them.
pub fn room(like: &Tensor, shape: impl Into<Shape>) -> Result<Tensor> {
    like.apply_op1_no_bwd(&Room(shape.into()))
}

struct Room(Shape);

impl CustomOp1 for Room {
    fn name(&self) -> &'static str {
        "room"
    }
    fn cpu_fwd(&self, _: &CpuStorage, _: &Layout) -> Result<(CpuStorage, Shape)> {
        bail!("needs the graphics chip")
    }
    fn metal_fwd(&self, like: &MetalStorage, _: &Layout) -> Result<(MetalStorage, Shape)> {
        let count = self.0.elem_count();
        let out = buffer(like, count, like.dtype())?;
        Ok((MetalStorage::new(out, like.device().clone(), count, like.dtype()), self.0.clone()))
    }
}

fn offset(layout: &Layout, kind: DType) -> Result<usize> {
    if !layout.is_contiguous() {
        bail!("our kernels need contiguous tensors")
    }
    Ok(layout.start_offset() * kind.size_in_bytes())
}

impl Call<'_> {
    /// Makes a new tensor of the type of `x`.
    pub fn make(self, x: &Tensor, shape: impl Into<Shape>) -> Result<Tensor> {
        x.apply_op1_no_bwd(&Make(self, shape.into()))
    }

    /// Changes `x`.
    pub fn change(self, x: &Tensor) -> Result<()> {
        x.inplace_op1(&self)
    }

    fn encode(&self, first: &MetalStorage, layout: &Layout, out: Option<&Buffer>) -> Result<()> {
        let kind = match first.dtype() {
            DType::F32 => "float",
            DType::F16 => "half",
            DType::BF16 => "bfloat",
            other => bail!("no kernel for {other:?}"),
        };
        let pipeline = pipeline(first, format!("{}_{kind}", self.name))?;
        let held: Vec<_> = self.more.iter().map(|t| t.storage_and_layout()).collect();
        // Metal doesn't report a group that is too large, it computes nonsense
        let (Grid::Threads(_, group) | Grid::Groups(_, group)) = self.grid;
        if group[0] * group[1] > pipeline.max_total_threads_per_threadgroup() {
            bail!("{}: a group of {group:?} threads is too large", self.name)
        }
        let guard = first.device().command_encoder()?;
        let encoder = guard.as_ref();
        encoder.set_compute_pipeline_state(&pipeline);
        let at = offset(layout, first.dtype())?;
        match out {
            Some(_) => encoder.set_input_buffer(0, Some(first.buffer()), at),
            None => encoder.set_output_buffer(0, Some(first.buffer()), at),
        }
        for (i, (storage, layout)) in held.iter().enumerate() {
            let Storage::Metal(m) = &**storage else { bail!("a tensor is not on the graphics chip") };
            encoder.set_input_buffer(1 + i, Some(m.buffer()), offset(layout, m.dtype())?);
        }
        let mut next = 1 + held.len();
        if let Some(out) = out {
            encoder.set_output_buffer(next, Some(out), 0);
            next += 1;
        }
        encoder.set_bytes(next, &self.numbers);
        let size = |s: [usize; 2]| MTLSize { width: s[0], height: s[1], depth: 1 };
        match self.grid {
            Grid::Threads(whole, group) => encoder.dispatch_threads(size(whole), size(group)),
            Grid::Groups(whole, group) => encoder.dispatch_thread_groups(size(whole), size(group)),
        }
        Ok(())
    }
}

struct Make<'a>(Call<'a>, Shape);

impl CustomOp1 for Make<'_> {
    fn name(&self) -> &'static str {
        self.0.name
    }
    fn cpu_fwd(&self, _: &CpuStorage, _: &Layout) -> Result<(CpuStorage, Shape)> {
        bail!("needs the graphics chip")
    }
    fn metal_fwd(&self, x: &MetalStorage, layout: &Layout) -> Result<(MetalStorage, Shape)> {
        let count = self.1.elem_count();
        let out = buffer(x, count, x.dtype())?;
        self.0.encode(x, layout, Some(&out))?;
        Ok((MetalStorage::new(out, x.device().clone(), count, x.dtype()), self.1.clone()))
    }
}

impl InplaceOp1 for Call<'_> {
    fn name(&self) -> &'static str {
        self.name
    }
    fn cpu_fwd(&self, _: &mut CpuStorage, _: &Layout) -> Result<()> {
        bail!("needs the graphics chip")
    }
    fn metal_fwd(&self, x: &mut MetalStorage, layout: &Layout) -> Result<()> {
        self.encode(x, layout, None)
    }
}
