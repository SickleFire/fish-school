//! The boids simulation, running entirely on the GPU through gl-compute.

use bytemuck::{Pod, Zeroable};
use gl_compute::{BufferUsage, ComputeDevice, Kernel, PingPong, Result};

pub const COUNT: u32 = 4000;
/// Half extents of the tank.
pub const WORLD: [f32; 2] = [1.6, 0.9];
const GRID: [i32; 2] = [40, 22]; // cells are at least VIEW (0.08) wide
const CELLS: u32 = (GRID[0] * GRID[1]) as u32;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Fish {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
}

pub struct Sim {
    fish: PingPong<Fish>,
    heads: gl_compute::Buffer<i32>,
    next: gl_compute::Buffer<i32>,
    clear: Kernel,
    bin: Kernel,
    update: Kernel,
}

fn initial_fish() -> Vec<Fish> {
    let mut seed = 0x2545_f491_u32;
    let mut rand = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    (0..COUNT)
        .map(|_| {
            let angle = rand() * std::f32::consts::PI;
            Fish {
                pos: [rand() * WORLD[0] * 0.9, rand() * WORLD[1] * 0.9],
                vel: [angle.cos() * 0.3, angle.sin() * 0.3],
            }
        })
        .collect()
}

impl Sim {
    pub fn new(device: &ComputeDevice) -> Result<Self> {
        let init = initial_fish();
        let a = device.buffer_from_slice(&init, BufferUsage::ReadWrite)?;
        let b = device.buffer_from_slice(&init, BufferUsage::ReadWrite)?;
        Ok(Self {
            fish: PingPong::new(a, b)?,
            heads: device.buffer_uninit(CELLS as usize, BufferUsage::ReadWrite)?,
            next: device.buffer_uninit(COUNT as usize, BufferUsage::ReadWrite)?,
            clear: device.create_kernel_from_glsl(include_str!("../shaders/clear.comp"))?,
            bin: device.create_kernel_from_glsl(include_str!("../shaders/bin.comp"))?,
            update: device.create_kernel_from_glsl(include_str!("../shaders/update.comp"))?,
        })
    }

    /// Advances one step. The newest state is left bound at binding 1
    /// for the renderer (and is also `self.fish.front()`).
    pub fn step(&mut self, dt: f32, shark: Option<[f32; 2]>) -> Result<()> {
        self.clear
            .dispatch()
            .bind_buffer(2, &self.heads)
            .set_uniform("cells", CELLS)?
            .run_1d(CELLS)?;

        self.bin
            .dispatch()
            .bind_buffer(0, self.fish.front())
            .bind_buffer(2, &self.heads)
            .bind_buffer(3, &self.next)
            .set_uniform("count", COUNT)?
            .set_uniform("grid", GRID)?
            .set_uniform("world", WORLD)?
            .run_1d(COUNT)?;

        let s = shark.map_or([0.0; 3], |p| [p[0], p[1], 1.0]);
        self.update
            .dispatch()
            .bind_buffer(0, self.fish.front())
            .bind_buffer(1, self.fish.back())
            .bind_buffer(2, &self.heads)
            .bind_buffer(3, &self.next)
            .set_uniform("count", COUNT)?
            .set_uniform("grid", GRID)?
            .set_uniform("world", WORLD)?
            .set_uniform("dt", dt)?
            .set_uniform("shark", s)?
            .run_1d(COUNT)?;

        self.fish.swap();
        Ok(())
    }

    pub fn read(&self) -> Result<Vec<Fish>> {
        self.fish.front().read_vec()
    }
}
