# fish-school

4,000 fish flocking on the GPU with [gl-compute](https://crates.io/crates/gl-compute). Needs OpenGL 4.3+.

<img width="400" height="222" alt="fish" src="https://github.com/user-attachments/assets/360addb3-961d-4b50-a2aa-796ffbd077ad" />

    cargo run --release

- Move the mouse over the window: it acts as an (invisible) shark.
- Space pauses, Esc quits.
- Tune behaviour in `shaders/update.comp`, fish count in `src/sim.rs`.

Each step runs three kernels: clear the grid, bin fish into cells, update from the 3x3 neighbouring cells.

Note: gl-compute 0.1.1 does not expose a buffer's GL id, so the vertex shader relies on
the output buffer still being bound at SSBO binding 1 after the update dispatch.
