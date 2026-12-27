//! The whole way from the photo to a model, in the order of TRELLIS.2. Only one network is in memory at a time.

use std::cell::Cell;

use candle_core::{DType, Device, Tensor};
use image::RgbImage;
use miniaturist_geometry::Mesh;

use crate::{
    CutOut, Draft, Error, Latent, Origin, Progress, Result,
    color::colors_at,
    decoder::{self, Children, Decoder, ShapeDecoder},
    encoder::{self, Encoder},
    files::{self, Files, ModelFile},
    flow::{self, Flow},
    layers::fetch,
    noise::Noise,
    nudity, picture,
    sampler::{self, Limit, Plan},
    structure::{self, StructureDecoder},
    surface,
    voxels::Voxel,
};

/// Makes a quick model. The same picture and seed give the same model on the same version and kind of Mac.
///
/// Before anything else it checks the picture: one that seems to show nudity ends with [`Error::Refused`].
///
/// `go_on` hears about every step that is done. If it answers `false`, the work ends there with [`Error::Stopped`].
/// A single step may take many seconds: whoever can't wait that long has to end the process.
pub fn draft(
    files: &Files,
    picture: &CutOut,
    seed: u32,
    go_on: &dyn Fn(Progress) -> bool,
) -> Result<(Draft, Mesh)> {
    Run::start(files, false, go_on)?.draft(picture, seed)
}

/// Makes the fine model from a draft and the picture that the draft was made from.
///
/// The picture is checked again, because it could be another one. `go_on` is the same as for [`draft`].
pub fn finish(
    files: &Files,
    picture: &CutOut,
    draft: &Draft,
    go_on: &dyn Fn(Progress) -> bool,
) -> Result<(Latent, Mesh)> {
    Run::start(files, false, go_on)?.finish(picture, draft)
}

/// Gives colours to a finished model: the same mesh as from [`finish`], with a colour at each point.
///
/// `picture` is the one that the model was made from. The colours are as much of a guess as the shape is, on the side that the
/// photo doesn't show above all. The first `attempt` is 0; each further one gives other colours for the same shape. The
/// picture is checked again, and `go_on` is the same as for [`draft`].
pub fn color(
    files: &Files,
    picture: &CutOut,
    origin: &Origin,
    attempt: u8,
    go_on: &dyn Fn(Progress) -> bool,
) -> Result<Mesh> {
    Run::start(files, false, go_on)?.color(picture, origin, attempt)
}

/// How much memory the graphics chip of this Mac may use, in bytes. 0 if there is none that can compute.
pub fn usable_memory() -> u64 {
    let chip = candle_metal_kernels::metal::Device::system_default();
    chip.map_or(0, |chip| chip.recommended_max_working_set_size() as u64)
}

/// One call of [`draft`], [`finish`] or [`color`].
pub struct Run<'a> {
    files: &'a Files,
    pub device: Device,
    /// Compute everything in 32 bit and without [`Limit`], to compare it with the original. It takes twice the memory.
    exact: bool,
    progress: Cell<Progress>,
    go_on: &'a dyn Fn(Progress) -> bool,
}

impl<'a> Run<'a> {
    pub fn start(files: &'a Files, exact: bool, go_on: &'a dyn Fn(Progress) -> bool) -> Result<Self> {
        let progress = Cell::new(Progress { done: 0, of: 0 });
        Ok(Self { files, device: Device::new_metal(0)?, exact, progress, go_on })
    }

    /// See [`draft`].
    pub fn draft(&self, picture: &CutOut, seed: u32) -> Result<(Draft, Mesh)> {
        // the picture, 22 passes, the structure, 21 passes, the mesh
        self.report(0, 46)?;
        let mut noise = Noise::new(seed);
        let tokens = self.tokens(&self.prepare(picture, &files::MODEL)?, 512)?;
        let voxels = self.structure(&tokens, &mut noise)?;
        let latent = self.shape(&files::SHAPE_FLOW_512, &voxels, &tokens, &mut noise, None)?;
        let (_, mesh) = self.decode(&voxels, &latent, 512)?;
        Ok((Draft { seed, voxels: small(&voxels), latent: latent.as_chunks().0.to_vec() }, mesh))
    }

    /// See [`finish`].
    pub fn finish(&self, picture: &CutOut, draft: &Draft) -> Result<(Latent, Mesh)> {
        if !is_whole(&draft.voxels, &draft.latent, 32) {
            return Err(Error::Draft);
        }
        // the picture, the places, 21 passes, the mesh
        self.report(0, 24)?;
        // the original goes on with its random numbers where the draft stopped
        let mut noise = Noise::new(draft.seed);
        noise.take(structure::NOISE);
        noise.take(draft.latent.as_flattened().len());
        let tokens = self.tokens(&self.prepare(picture, &files::MODEL)?, 1024)?;
        let voxels = self.refine(large(&draft.voxels), draft.latent.as_flattened())?;
        let latent = self.shape(&files::SHAPE_FLOW_1024, &voxels, &tokens, &mut noise, Some(draft))?;
        let (_, mesh) = self.decode(&voxels, &latent, 1024)?;
        Ok((Latent { voxels: small(&voxels), latent: latent.as_chunks().0.to_vec() }, mesh))
    }

    /// See [`color`].
    pub fn color(&self, picture: &CutOut, origin: &Origin, attempt: u8) -> Result<Mesh> {
        let Origin { draft, finished } = origin;
        let parts = [(&draft.voxels, &draft.latent, 32), (&finished.voxels, &finished.latent, 64)];
        if !parts.into_iter().all(|(voxels, latent, side)| is_whole(voxels, latent, side)) {
            return Err(Error::Shape);
        }
        // the picture, 12 passes, the mesh, its colours
        self.report(0, 15)?;
        // the original goes on with its random numbers where the shape stopped; every further attempt goes on from there
        let count = finished.latent.as_flattened().len();
        let mut noise = Noise::new(draft.seed);
        noise.take(structure::NOISE);
        noise.take(draft.latent.as_flattened().len());
        for _ in 0..=attempt {
            noise.take(count);
        }
        let needed = [files::IMAGE_ENCODER, files::SHAPE_DECODER, files::COLOR_FLOW, files::COLOR_DECODER];
        let tokens = self.tokens(&self.prepare(picture, &needed)?, 1024)?;
        let (voxels, shape) = (large(&finished.voxels), finished.latent.as_flattened());
        let latent = self.color_latent(&files::COLOR_FLOW, &voxels, shape, &tokens, noise.take(count))?;
        let (levels, mut mesh) = self.decode(&voxels, shape, 1024)?;
        mesh.colors = self.colors(&voxels, &latent, &levels, &mesh, 1024)?;
        Ok(mesh)
    }

    /// The picture for the networks, if the picture check allows it: nothing else gives them one. Looks at all files that
    /// are `needed` too, so that a missing one doesn't show only after minutes.
    fn prepare(&self, picture: &CutOut, needed: &[ModelFile]) -> Result<RgbImage> {
        let subject = picture::subject(&picture.rgba)?;
        for file in needed {
            self.files.open(file)?;
        }
        if nudity::refused(self.files, &subject, &self.device)? {
            return Err(Error::Refused);
        }
        Ok(picture::on(&subject, 0))
    }

    fn report(&self, done: u32, of: u32) -> Result<()> {
        let progress = Progress { done, of };
        self.progress.set(progress);
        if (self.go_on)(progress) { Ok(()) } else { Err(Error::Stopped) }
    }

    /// One more step is done.
    fn step(&self) -> Result<()> {
        let Progress { done, of } = self.progress.get();
        self.report(done + 1, of)
    }

    /// The type that a network computes in, if the original uses `kind`.
    fn kind(&self, kind: DType) -> DType {
        if self.exact { DType::F32 } else { kind }
    }

    /// What is where in the picture, seen with `size` x `size` pixels: [5 + (size / 16)^2, 1024]
    pub fn tokens(&self, picture: &RgbImage, size: u32) -> Result<Tensor> {
        let network = Encoder::load(&self.files.open(&files::IMAGE_ENCODER)?, &self.device)?;
        let tokens = network.forward(&picture::pixels(picture, size, &encoder::LOOK), size as usize)?;
        fetch(&tokens, "image encoder")?;
        self.end(network)?;
        Ok(tokens)
    }

    /// The places at 32^3 that the model touches.
    pub fn structure(&self, tokens: &Tensor, noise: &mut Noise) -> Result<Vec<Voxel>> {
        let noise = structure::by_place(&noise.take(structure::NOISE));
        let latent = self.flow(
            &files::STRUCTURE_FLOW,
            &sampler::STRUCTURE,
            None,
            &Place { voxels: &structure::cube(16), shape: &[], tokens },
            noise,
        )?;
        let latent = Tensor::from_vec(latent, (16 * 16 * 16, structure::CHANNELS), &self.device)?;
        let file = self.files.open(&files::STRUCTURE_DECODER)?;
        let network = StructureDecoder::load(&file, self.kind(DType::F16), &self.device)?;
        let voxels = structure::occupied(&network.forward(&latent)?)?;
        self.end(network)?;
        Ok(voxels)
    }

    /// 32 numbers for each voxel, as the shape decoder reads them. `draft`: what the model is made from, if it isn't one
    /// itself.
    pub fn shape(
        &self,
        network: &ModelFile,
        voxels: &[Voxel],
        tokens: &Tensor,
        noise: &mut Noise,
        draft: Option<&Draft>,
    ) -> Result<Vec<f32>> {
        let noise = noise.take(voxels.len() * decoder::CHANNELS);
        let flatness =
            |draft: &Draft| sampler::flatness(&decoder::SHAPE.normalise(draft.latent.as_flattened()));
        let limit = (!self.exact).then(|| Limit { draft: draft.map(flatness) });
        let place = Place { voxels, shape: &[], tokens };
        let latent = self.flow(network, &sampler::SHAPE, limit.as_ref(), &place, noise)?;
        Ok(decoder::SHAPE.denormalise(&latent))
    }

    /// 32 numbers for each voxel, as the decoder for the colours reads them. `shape`: what [`Self::shape`] gave.
    pub fn color_latent(
        &self,
        network: &ModelFile,
        voxels: &[Voxel],
        shape: &[f32],
        tokens: &Tensor,
        noise: Vec<f32>,
    ) -> Result<Vec<f32>> {
        let shape: Vec<f32> = decoder::SHAPE.normalise(shape).into_iter().map(|value| value as f32).collect();
        let place = Place { voxels, shape: &shape, tokens };
        Ok(decoder::COLORS.denormalise(&self.flow(network, &sampler::COLORS, None, &place, noise)?))
    }

    /// The places at 64^3 that the finished model touches.
    pub fn refine(&self, voxels: Vec<Voxel>, latent: &[f32]) -> Result<Vec<Voxel>> {
        let network = self.shape_decoder()?;
        let voxels = decoder::coarsen(&network.refine(voxels, latent)?);
        self.end(network)?;
        Ok(voxels)
    }

    /// The voxels that the shape decoder makes on each level, and the mesh of the last ones. `size`: cells along one side,
    /// 512 or 1024.
    pub fn decode(&self, voxels: &[Voxel], latent: &[f32], size: u32) -> Result<(Vec<Children>, Mesh)> {
        let network = self.shape_decoder()?;
        let (levels, values) = network.decode(voxels, latent)?;
        let mesh = surface::mesh(last(&levels), &values, size);
        self.end(network)?;
        Ok((levels, mesh))
    }

    /// A colour for each point of the mesh that [`Self::decode`] gave together with the `levels`.
    pub fn colors(
        &self,
        voxels: &[Voxel],
        latent: &[f32],
        levels: &[Children],
        mesh: &Mesh,
        size: u32,
    ) -> Result<Vec<[u8; 3]>> {
        let network = self.color_decoder()?;
        let values = network.follow(voxels, latent, levels)?;
        let colors = colors_at(&mesh.positions, last(levels), &values, size);
        self.end(network)?;
        Ok(colors)
    }

    pub fn color_decoder(&self) -> Result<Decoder> {
        Decoder::load(&self.files.open(&files::COLOR_DECODER)?, self.kind(DType::F16), &self.device)
    }

    pub fn shape_decoder(&self) -> Result<ShapeDecoder> {
        ShapeDecoder::load(&self.files.open(&files::SHAPE_DECODER)?, self.kind(DType::F16), &self.device)
    }

    /// From noise to a result, one step for each pass through the network.
    fn flow(
        &self,
        network: &ModelFile,
        plan: &Plan,
        limit: Option<&Limit>,
        &Place { voxels, shape, tokens }: &Place,
        noise: Vec<f32>,
    ) -> Result<Vec<f32>> {
        let network = Flow::load(&self.files.open(network)?, self.kind(DType::BF16), &self.device)?;
        let places = flow::places(voxels, &self.device)?;
        let blank = tokens.zeros_like()?;
        let result = sampler::run(plan, limit, noise, |x, t, with_picture| {
            let x = Tensor::from_vec(side_by_side(x, shape), (voxels.len(), ()), &self.device)?;
            let tokens = if with_picture { tokens } else { &blank };
            let direction = fetch(&network.forward(&x, t, tokens, &places)?, "flow network")?;
            self.step()?;
            Ok(direction)
        })?;
        drop(network);
        self.device.synchronize()?;
        Ok(result)
    }

    /// A network has done its work: its memory becomes free.
    fn end<T>(&self, network: T) -> Result<()> {
        drop(network);
        self.device.synchronize()?;
        self.step()
    }
}

/// What a flow network knows besides its state.
struct Place<'a> {
    voxels: &'a [Voxel],
    /// Only for colours: 32 numbers for each voxel, normalised. Otherwise empty.
    shape: &'a [f32],
    tokens: &'a Tensor,
}

/// Each voxel's 32 numbers of the state, then those of the shape, if there is one.
pub fn side_by_side(state: &[f32], shape: &[f32]) -> Vec<f32> {
    if shape.is_empty() {
        return state.to_vec();
    }
    let rows = state.as_chunks::<{ decoder::CHANNELS }>().0.iter().zip(shape.as_chunks().0);
    rows.flat_map(|(state, shape): (_, &[f32; decoder::CHANNELS])| [*state, *shape]).flatten().collect()
}

/// The finest voxels.
pub fn last(levels: &[Children]) -> &[Voxel] {
    levels.last().map_or(&[], |children| &children.voxels)
}

/// Whether a stored shape can be one: there are as many voxels as latents, all in a grid of `side` cells.
fn is_whole(voxels: &[[u8; 3]], latent: &[[f32; 32]], side: u8) -> bool {
    !voxels.is_empty() && voxels.len() == latent.len() && voxels.as_flattened().iter().all(|a| *a < side)
}

/// Voxels as they were before they were stored.
fn large(voxels: &[[u8; 3]]) -> Vec<Voxel> {
    voxels.iter().map(|v| v.map(i32::from)).collect()
}

/// Voxels as they are stored.
fn small(voxels: &[Voxel]) -> Vec<[u8; 3]> {
    voxels.iter().map(|v| v.map(|a| a as u8)).collect()
}
