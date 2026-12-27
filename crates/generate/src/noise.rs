//! The random numbers of PyTorch for a seed: `torch.manual_seed(seed)`, then `torch.randn` on the processor.
//!
//! Own code after PyTorch's `DistributionTemplates.h` (`normal_fill`, BSD-3-Clause) and the Mersenne Twister of
//! Matsumoto and Nishimura (MT19937).

/// Goes on where the last call stopped.
pub struct Noise {
    state: [u32; 624],
    next: usize,
}

impl Noise {
    /// Starts from a seed.
    pub fn new(seed: u32) -> Self {
        let mut state = [seed; 624];
        for i in 1..624 {
            let last = state[i - 1];
            state[i] = 1_812_433_253_u32.wrapping_mul(last ^ last >> 30).wrapping_add(i as u32);
        }
        Self { state, next: 624 }
    }

    fn bits(&mut self) -> u32 {
        if self.next == 624 {
            for i in 0..624 {
                let y = self.state[i] & 0x8000_0000 | self.state[(i + 1) % 624] & 0x7fff_ffff;
                let twist = if y & 1 == 1 { 0x9908_b0df } else { 0 };
                self.state[i] = self.state[(i + 397) % 624] ^ y >> 1 ^ twist;
            }
            self.next = 0;
        }
        let mut y = self.state[self.next];
        self.next += 1;
        y ^= y >> 11;
        y ^= y << 7 & 0x9d2c_5680;
        y ^= y << 15 & 0xefc6_0000;
        y ^ y >> 18
    }

    /// From 0 up to, not including, 1.
    fn uniform(&mut self) -> f32 {
        (self.bits() & 0xff_ffff) as f32 * (-24f32).exp2()
    }

    /// The next `count` normally distributed numbers. `count` has to be at least 16.
    pub fn take(&mut self, count: usize) -> Vec<f32> {
        assert!(count >= 16, "PyTorch uses another method for fewer than 16 numbers");
        let mut v: Vec<f32> = (0..count).map(|_| self.uniform()).collect();
        v.as_chunks_mut::<16>().0.iter_mut().for_each(|v| to_normal(v));
        if !count.is_multiple_of(16) {
            let tail = &mut v[count - 16..];
            tail.fill_with(|| self.uniform());
            to_normal(tail);
        }
        v
    }
}

/// Box-Muller on 8 pairs: the first 8 values get the cosines, the last 8 the sines.
fn to_normal(v: &mut [f32]) {
    for i in 0..8 {
        let radius = (-2. * (1. - v[i]).ln()).sqrt();
        let angle = (2. * std::f64::consts::PI * v[i + 8] as f64) as f32;
        // sine and cosine in f64, rounded once: closest to the function of Apple that PyTorch uses
        let (sin, cos) = (angle as f64).sin_cos();
        v[i] = radius * cos as f32;
        v[i + 8] = radius * sin as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mersenne_twister_is_the_standard_one() {
        // the C++ standard fixes the 10,000th number of the default seed
        let mut noise = Noise::new(5489);
        assert_eq!((0..10_000).map(|_| noise.bits()).last(), Some(4_123_659_995));
    }

    #[test]
    fn numbers_are_normal() {
        let v = Noise::new(1).take(100_001);
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let spread = (v.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / v.len() as f32).sqrt();
        assert!(mean.abs() < 0.02 && (spread - 1.).abs() < 0.02, "{mean} {spread}");
    }
}
