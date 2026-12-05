//! Instanced drawing with raw GL. gl-compute only covers compute work.

use std::ffi::CString;

pub struct Renderer {
    program: u32,
    vao: u32,
    world: i32,
    time: i32,
}

unsafe fn compile(kind: u32, src: &str) -> u32 {
    let shader = gl::CreateShader(kind);
    let src = CString::new(src).unwrap();
    gl::ShaderSource(shader, 1, &src.as_ptr(), std::ptr::null());
    gl::CompileShader(shader);
    let mut ok = 0;
    gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut log = vec![0u8; 4096];
        let mut len = 0;
        gl::GetShaderInfoLog(shader, 4096, &mut len, log.as_mut_ptr().cast());
        panic!("shader: {}", String::from_utf8_lossy(&log[..len as usize]));
    }
    shader
}

impl Renderer {
    /// A GL context must be current and the `gl` functions loaded.
    pub unsafe fn new() -> Self {
        let vs = compile(gl::VERTEX_SHADER, include_str!("../shaders/fish.vert"));
        let fs = compile(gl::FRAGMENT_SHADER, include_str!("../shaders/fish.frag"));
        let program = gl::CreateProgram();
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);
        gl::LinkProgram(program);
        let mut ok = 0;
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut ok);
        assert!(ok != 0, "render program failed to link");
        gl::DeleteShader(vs);
        gl::DeleteShader(fs);
        let mut vao = 0;
        gl::GenVertexArrays(1, &mut vao);
        Self {
            program,
            vao,
            world: gl::GetUniformLocation(program, c"world".as_ptr()),
            time: gl::GetUniformLocation(program, c"time".as_ptr()),
        }
    }

    /// Draws the fish in the buffer currently bound at SSBO binding 1.
    pub unsafe fn draw(&self, count: u32, world: [f32; 2], time: f32, size: (u32, u32)) {
        // Letterbox so the world keeps its aspect ratio.
        let (w, h) = (size.0 as f32, size.1 as f32);
        let scale = (w / world[0]).min(h / world[1]);
        let (vw, vh) = (world[0] * scale, world[1] * scale);

        gl::Viewport(0, 0, size.0 as i32, size.1 as i32);
        gl::ClearColor(0.0, 0.02, 0.05, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::Viewport(((w - vw) / 2.0) as i32, ((h - vh) / 2.0) as i32, vw as i32, vh as i32);
        gl::Enable(gl::SCISSOR_TEST);
        gl::Scissor(((w - vw) / 2.0) as i32, ((h - vh) / 2.0) as i32, vw as i32, vh as i32);
        gl::ClearColor(0.02, 0.12, 0.22, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::Disable(gl::SCISSOR_TEST);

        gl::UseProgram(self.program);
        gl::Uniform2f(self.world, world[0], world[1]);
        gl::Uniform1f(self.time, time);
        gl::BindVertexArray(self.vao);
        gl::DrawArraysInstanced(gl::TRIANGLES, 0, 9, count as i32);
    }
}
