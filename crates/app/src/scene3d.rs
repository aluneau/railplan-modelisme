//! 3D drawing: vectors and camera, mesh building, and the OpenGL renderer
//! (one directional light with a shadow map). Millimetres, z up.

use eframe::egui_glow::ShaderVersion;
use eframe::glow::{self, HasContext};
use egui::{Color32, Pos2, Rect};
use geom::Vec2;
use std::ops::{Add, Mul, Neg, Sub};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub const UP: V3 = V3 { x: 0.0, y: 0.0, z: 1.0 };
    pub fn on(p: Vec2, z: f64) -> V3 {
        v3(p.x, p.y, z)
    }
    pub fn xy(self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }
    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn normalized(self) -> V3 {
        let l = self.length();
        if l > 1e-12 { self * (1.0 / l) } else { V3::UP }
    }
    pub fn lerp(self, o: V3, t: f64) -> V3 {
        self + (o - self) * t
    }
}
impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, k: f64) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        self * -1.0
    }
}

/// Column-major 4 × 4 matrix.
pub type M4 = [f64; 16];

fn mul(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[i / 4 * 4 + k]).sum())
}

fn look_at(eye: V3, at: V3) -> M4 {
    let f = (at - eye).normalized();
    let up = if f.z.abs() > 0.9999 { v3(0.0, 1.0, 0.0) } else { V3::UP };
    let s = f.cross(up).normalized();
    let u = s.cross(f);
    [
        s.x,
        u.x,
        -f.x,
        0.0, //
        s.y,
        u.y,
        -f.y,
        0.0, //
        s.z,
        u.z,
        -f.z,
        0.0, //
        -s.dot(eye),
        -u.dot(eye),
        f.dot(eye),
        1.0,
    ]
}

/// What the picture is taken from.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    pub eye: V3,
    pub at: V3,
    /// Vertical field of view, radians.
    pub fov: f64,
    pub near: f64,
    pub far: f64,
}

impl Shot {
    pub fn matrix(&self, aspect: f64) -> M4 {
        let f = 1.0 / (self.fov / 2.0).tan();
        let d = self.near - self.far;
        let mut p = [0.0; 16];
        p[0] = f / aspect.max(1e-6);
        p[5] = f;
        p[10] = (self.far + self.near) / d;
        p[11] = -1.0;
        p[14] = 2.0 * self.far * self.near / d;
        mul(&p, &look_at(self.eye, self.at))
    }

    /// Where a point shows on screen, and how far it is from the eye. `None` behind the eye.
    pub fn project(&self, p: V3, rect: Rect) -> Option<(Pos2, f64)> {
        let m = self.matrix(rect.width() as f64 / rect.height().max(1.0) as f64);
        let c = |r: usize| m[r] * p.x + m[4 + r] * p.y + m[8 + r] * p.z + m[12 + r];
        let w = c(3);
        if w <= self.near {
            return None;
        }
        let x = rect.center().x + (c(0) / w) as f32 * rect.width() / 2.0;
        let y = rect.center().y - (c(1) / w) as f32 * rect.height() / 2.0;
        Some((Pos2::new(x, y), w))
    }
}

// ------------------------------------------------------------------ meshes

/// Position, normal, colour. A null normal means "gives its own light".
const FLOATS: usize = 10;

/// Triangles ready for the GPU.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub data: Vec<f32>,
}

impl Mesh {
    pub fn vertices(&self) -> usize {
        self.data.len() / FLOATS
    }

    fn vertex(&mut self, p: V3, n: V3, c: Color32) {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        let f = |v: u8| v as f32 / 255.0;
        self.data.extend([
            p.x as f32,
            p.y as f32,
            p.z as f32,
            n.x as f32,
            n.y as f32,
            n.z as f32, //
            f(r),
            f(g),
            f(b),
            f(a),
        ]);
    }

    pub fn tri(&mut self, a: V3, b: V3, c: V3, color: Color32) {
        let n = (b - a).cross(c - a);
        if n.length() < 1e-9 {
            return;
        }
        let n = n.normalized();
        for p in [a, b, c] {
            self.vertex(p, n, color);
        }
    }

    pub fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, color: Color32) {
        self.tri(a, b, c, color);
        self.tri(a, c, d, color);
    }

    /// A quad that shines by itself (lamps, markings).
    pub fn glow_quad(&mut self, a: V3, b: V3, c: V3, d: V3, color: Color32) {
        for p in [a, b, c, a, c, d] {
            self.vertex(p, V3::default(), color);
        }
    }

    /// A box in a local frame, from corner `lo` to corner `hi`.
    pub fn block(&mut self, f: &Frame3, lo: V3, hi: V3, color: Color32) {
        self.block_faces(f, lo, hi, |m, q| m.quad(q[0], q[1], q[2], q[3], color));
    }

    pub fn glow_block(&mut self, f: &Frame3, lo: V3, hi: V3, color: Color32) {
        self.block_faces(f, lo, hi, |m, q| m.glow_quad(q[0], q[1], q[2], q[3], color));
    }

    fn block_faces(&mut self, f: &Frame3, lo: V3, hi: V3, mut face: impl FnMut(&mut Mesh, [V3; 4])) {
        let p = |i: usize| {
            f.at(v3(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            ))
        };
        for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
            face(self, [p(a), p(b), p(c), p(d)]);
        }
    }

    /// Extrude an outline from `z0` to `z1`, with a flat top (no bottom).
    pub fn prism(&mut self, outline: &[Vec2], z0: f64, z1: f64, side: Color32, top: Color32) {
        let n = outline.len();
        for i in 0..n {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            self.quad(V3::on(a, z0), V3::on(b, z0), V3::on(b, z1), V3::on(a, z1), side);
        }
        for [a, b, c] in model::table::triangulate(outline) {
            self.tri(V3::on(outline[a], z1), V3::on(outline[b], z1), V3::on(outline[c], z1), top);
        }
    }

    /// Sweep a cross-section (offset to the left, height) along a line.
    pub fn sweep(&mut self, line: &[(V3, Vec2)], section: &[(f64, f64)], color: Color32) {
        self.sweep_with(line, |_| section.to_vec(), color, false);
    }

    /// A flat strip that shines by itself, between two offsets.
    pub fn strip(&mut self, line: &[(V3, Vec2)], from: f64, to: f64, z: f64, color: Color32) {
        self.sweep_with(line, |_| vec![(from, z), (to, z)], color, true);
    }

    /// Sweep a cross-section that depends on the point (same number of corners all along).
    pub fn sweep_with(
        &mut self,
        line: &[(V3, Vec2)],
        section: impl Fn(V3) -> Vec<(f64, f64)>,
        color: Color32,
        glow: bool,
    ) {
        let ring = |&(p, t): &(V3, Vec2)| -> Vec<V3> {
            let left = t.perp();
            section(p).into_iter().map(|(o, z)| p + v3(left.x * o, left.y * o, z)).collect()
        };
        for w in line.windows(2) {
            let (a, b) = (ring(&w[0]), ring(&w[1]));
            for k in 1..a.len() {
                if glow {
                    self.glow_quad(a[k - 1], b[k - 1], b[k], a[k], color);
                } else {
                    self.quad(a[k - 1], b[k - 1], b[k], a[k], color);
                }
            }
        }
    }
}

/// A local frame: x forward, y left, z up.
#[derive(Debug, Clone, Copy)]
pub struct Frame3 {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}

impl Frame3 {
    pub fn flat(o: V3, forward: Vec2) -> Frame3 {
        Frame3::along(o, v3(forward.x, forward.y, 0.0))
    }
    pub fn along(o: V3, forward: V3) -> Frame3 {
        let x = forward.normalized();
        let y = V3::UP.cross(x).normalized();
        Frame3 { o, x, y, z: x.cross(y) }
    }
    pub fn at(&self, p: V3) -> V3 {
        self.o + self.x * p.x + self.y * p.y + self.z * p.z
    }
}

// ------------------------------------------------------------------ OpenGL

const SHADOW: i32 = 2048;
/// Direction towards the light.
const SUN: V3 = V3 { x: -0.42, y: -0.5, z: 0.76 };

const VERT: &str = r#"
in vec3 a_pos; in vec3 a_nrm; in vec4 a_col;
uniform mat4 u_vp; uniform mat4 u_light;
out vec3 v_pos; out vec3 v_nrm; out vec4 v_col; out vec4 v_sh;
void main() {
    v_pos = a_pos; v_nrm = a_nrm; v_col = a_col;
    v_sh = u_light * vec4(a_pos + a_nrm * 0.8, 1.0);
    gl_Position = u_vp * vec4(a_pos, 1.0);
}"#;

const FRAG: &str = r#"
in vec3 v_pos; in vec3 v_nrm; in vec4 v_col; in vec4 v_sh;
uniform vec3 u_eye; uniform vec3 u_sun; uniform vec3 u_bg; uniform vec2 u_fog; uniform float u_ambient;
uniform sampler2DShadow u_shadow;
out vec4 o_col;
void main() {
    vec3 c = v_col.rgb;
    if (dot(v_nrm, v_nrm) > 0.01) {
        vec3 n = normalize(v_nrm);
        vec3 e = normalize(u_eye - v_pos);
        if (dot(n, e) < 0.0) n = -n;
        vec3 s = v_sh.xyz / v_sh.w * 0.5 + 0.5;
        float lit = 1.0;
        if (s.x > 0.0 && s.x < 1.0 && s.y > 0.0 && s.y < 1.0 && s.z < 1.0) {
            lit = 0.0;
            for (int i = -1; i <= 1; i++) for (int j = -1; j <= 1; j++)
                lit += texture(u_shadow, vec3(s.xy + vec2(float(i), float(j)) / 2048.0, s.z - 0.0008));
            lit /= 9.0;
        }
        float d = max(dot(n, u_sun), 0.0) * lit;
        float sky = 0.5 + 0.5 * n.z;
        float shine = pow(max(dot(n, normalize(u_sun + e)), 0.0), 40.0) * 0.12 * lit;
        c = c * (u_ambient * (0.65 + 0.35 * sky) + 0.55 * d) + shine;
    }
    float fog = smoothstep(u_fog.x, u_fog.y, length(u_eye - v_pos));
    o_col = vec4(mix(c, u_bg, fog), v_col.a);
}"#;

const FRAG_DEPTH: &str = "out vec4 o_col; void main() { o_col = vec4(1.0); }";

/// One picture to draw.
pub struct Picture {
    pub shot: Shot,
    /// The scenery, sent to the GPU only when `rev` changes.
    pub fixed: Arc<Mesh>,
    pub rev: u64,
    pub moving: Mesh,
    /// See-through surfaces, drawn last.
    pub glass: Arc<Mesh>,
    pub background: Color32,
    pub dark: bool,
    /// Centre and radius of what casts shadows.
    pub focus: (V3, f64),
}

struct Buffer {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    count: i32,
}

pub struct Gpu {
    program: glow::Program,
    depth_program: glow::Program,
    fixed: Buffer,
    moving: Buffer,
    glass: Buffer,
    rev: Option<u64>,
    shadow_fbo: glow::Framebuffer,
    shadow_tex: glow::Texture,
}

fn floats(m: &M4) -> [f32; 16] {
    m.map(|v| v as f32)
}

impl Gpu {
    pub fn new(gl: &glow::Context) -> Result<Gpu, String> {
        // SAFETY: plain OpenGL calls on the context egui made current for this paint callback.
        unsafe {
            let version = ShaderVersion::get(gl);
            if !version.is_new_shader_interface() {
                return Err(lang::tr!("OpenGL trop ancien", "OpenGL is too old", "OpenGL ist zu alt").into());
            }
            let head = if version.is_embedded() {
                "#version 300 es\nprecision highp float;\nprecision highp sampler2DShadow;\n"
            } else {
                "#version 330 core\n"
            };
            let program = link(gl, head, VERT, FRAG)?;
            let depth_program = link(gl, head, VERT, FRAG_DEPTH)?;
            let shadow_tex = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(shadow_tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::DEPTH_COMPONENT24 as i32,
                SHADOW,
                SHADOW,
                0,
                glow::DEPTH_COMPONENT,
                glow::UNSIGNED_INT,
                glow::PixelUnpackData::Slice(None),
            );
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE),
                (glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            let shadow_fbo = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(shadow_fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(shadow_tex), 0);
            gl.draw_buffers(&[glow::NONE]);
            gl.read_buffer(glow::NONE);
            let fixed = Buffer::new(gl)?;
            let moving = Buffer::new(gl)?;
            let glass = Buffer::new(gl)?;
            Ok(Gpu { program, depth_program, fixed, moving, glass, rev: None, shadow_fbo, shadow_tex })
        }
    }

    pub fn draw(
        &mut self,
        gl: &glow::Context,
        p: &Picture,
        viewport: egui::epaint::ViewportInPixels,
        target: Option<glow::Framebuffer>,
    ) {
        let (w, h) = (viewport.width_px.max(1), viewport.height_px.max(1));
        let view = p.shot.matrix(w as f64 / h as f64);
        let (c, r) = p.focus;
        let sun = SUN.normalized();
        let mut ortho = [0.0; 16];
        (ortho[0], ortho[5], ortho[10], ortho[15]) = (1.0 / r, 1.0 / r, -1.0 / (2.0 * r), 1.0);
        ortho[14] = -1.0;
        // the light stands 2 r away: depths from 0 to 4 r map to −1…1
        let light = mul(&ortho, &look_at(c + sun * (2.0 * r), c));

        // SAFETY: as above; egui restores its own state after the callback.
        unsafe {
            if self.rev != Some(p.rev) {
                self.fixed.upload(gl, &p.fixed, glow::STATIC_DRAW);
                self.glass.upload(gl, &p.glass, glow::STATIC_DRAW);
                self.rev = Some(p.rev);
            }
            self.moving.upload(gl, &p.moving, glow::STREAM_DRAW);

            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);

            // what the light sees
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.shadow_fbo));
            gl.disable(glow::SCISSOR_TEST);
            gl.viewport(0, 0, SHADOW, SHADOW);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.use_program(Some(self.depth_program));
            set_m4(gl, self.depth_program, "u_vp", &light);
            self.fixed.draw(gl);
            self.moving.draw(gl);

            // the picture
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.enable(glow::SCISSOR_TEST);
            gl.viewport(viewport.left_px, viewport.from_bottom_px, w, h);
            let [br, bg, bb, _] = p.background.to_array().map(|v| v as f32 / 255.0);
            gl.clear_color(br, bg, bb, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.use_program(Some(self.program));
            set_m4(gl, self.program, "u_vp", &view);
            set_m4(gl, self.program, "u_light", &light);
            let loc = |n: &str| gl.get_uniform_location(self.program, n);
            let e = p.shot.eye;
            gl.uniform_3_f32(loc("u_eye").as_ref(), e.x as f32, e.y as f32, e.z as f32);
            gl.uniform_3_f32(loc("u_sun").as_ref(), sun.x as f32, sun.y as f32, sun.z as f32);
            gl.uniform_3_f32(loc("u_bg").as_ref(), br, bg, bb);
            let away = (e - c).length();
            gl.uniform_2_f32(loc("u_fog").as_ref(), (away + r * 1.2) as f32, (away + r * 4.0) as f32);
            gl.uniform_1_f32(loc("u_ambient").as_ref(), if p.dark { 0.45 } else { 0.68 });
            gl.uniform_1_i32(loc("u_shadow").as_ref(), 0);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.shadow_tex));
            self.fixed.draw(gl);
            self.moving.draw(gl);
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            self.glass.draw(gl);
            gl.depth_mask(true);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(None);
        }
    }
}

impl Buffer {
    unsafe fn new(gl: &glow::Context) -> Result<Buffer, String> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = (FLOATS * 4) as i32;
            for (i, size, at) in [(0, 3, 0), (1, 3, 12), (2, 4, 24)] {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_pointer_f32(i, size, glow::FLOAT, false, stride, at);
            }
            gl.bind_vertex_array(None);
            Ok(Buffer { vao, vbo, count: 0 })
        }
    }

    unsafe fn upload(&mut self, gl: &glow::Context, m: &Mesh, usage: u32) {
        unsafe {
            // f32 has no padding and any alignment suits bytes
            let bytes = std::slice::from_raw_parts(m.data.as_ptr().cast::<u8>(), std::mem::size_of_val(&m.data[..]));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, usage);
        }
        self.count = m.vertices() as i32;
    }

    unsafe fn draw(&self, gl: &glow::Context) {
        if self.count > 0 {
            unsafe {
                gl.bind_vertex_array(Some(self.vao));
                gl.draw_arrays(glow::TRIANGLES, 0, self.count);
            }
        }
    }
}

unsafe fn set_m4(gl: &glow::Context, program: glow::Program, name: &str, m: &M4) {
    unsafe {
        let loc = gl.get_uniform_location(program, name);
        gl.uniform_matrix_4_f32_slice(loc.as_ref(), false, &floats(m));
    }
}

unsafe fn link(gl: &glow::Context, head: &str, vert: &str, frag: &str) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for (i, name) in ["a_pos", "a_nrm", "a_col"].into_iter().enumerate() {
            gl.bind_attrib_location(program, i as u32, name);
        }
        for (kind, src) in [(glow::VERTEX_SHADER, vert), (glow::FRAGMENT_SHADER, frag)] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{head}{src}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(gl.get_shader_info_log(s));
            }
            gl.attach_shader(program, s);
            gl.delete_shader(s);
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) { Ok(program) } else { Err(gl.get_program_info_log(program)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_shows_in_the_middle_and_up_is_up() {
        let s = Shot { eye: v3(0.0, -1000.0, 500.0), at: v3(0.0, 0.0, 0.0), fov: 0.7, near: 5.0, far: 9000.0 };
        let r = Rect::from_min_size(Pos2::new(100.0, 50.0), egui::Vec2::new(800.0, 600.0));
        let (p, d) = s.project(s.at, r).unwrap();
        assert!(p.distance(r.center()) < 0.01);
        assert!((d - s.eye.length()).abs() < 1e-6);
        assert!(s.project(v3(0.0, 0.0, 100.0), r).unwrap().0.y < p.y, "higher points show higher");
        assert!(s.project(v3(100.0, 0.0, 0.0), r).unwrap().0.x > p.x, "seen from the south, east is right");
        assert!(s.project(v3(0.0, -2000.0, 500.0), r).is_none(), "behind the eye");
    }

    #[test]
    fn a_block_is_closed_and_a_prism_has_its_top() {
        let mut m = Mesh::default();
        m.block(&Frame3::flat(V3::default(), Vec2::new(1.0, 0.0)), v3(0.0, 0.0, 0.0), v3(1.0, 2.0, 3.0), Color32::RED);
        assert_eq!(m.vertices(), 36);
        let mut m = Mesh::default();
        let l = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0), (10.0, 20.0), (0.0, 20.0)];
        let l: Vec<Vec2> = l.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        m.prism(&l, 0.0, 5.0, Color32::RED, Color32::BLUE);
        // the top covers the whole L (triangles after the 6 walls, 10 numbers per vertex)
        let top: f64 = m.data[6 * 6 * 10..]
            .chunks(30)
            .map(|t| {
                let p = |i: usize| v3(t[i] as f64, t[i + 1] as f64, t[i + 2] as f64);
                assert_eq!(p(0).z, 5.0);
                (p(10) - p(0)).cross(p(20) - p(0)).length() / 2.0
            })
            .sum();
        assert!((top - 300.0).abs() < 1e-6, "{top}");
    }
}
