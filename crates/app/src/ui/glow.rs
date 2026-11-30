//! The light beside the sidebar: a soft wash from its edge, wider at the
//! foot, behind the chat. An SkSL shader works it out per pixel in floating
//! point and dithers it with noise (TPDF) before the 8-bit rounding: as
//! Skia gradients its near-black steps showed as lines even dithered (a
//! fixed ±1 pattern), here each step is spread by noise, so none has an
//! edge. On the GPU: no image to hold, nothing to redo on a resize.

use super::style::Palette;
use freya::{
    engine::prelude::{Data, RuntimeEffect},
    prelude::*,
};
use std::cell::RefCell;

/// The wash from the edge: its alpha there, falling as (1 - t)^4 across.
const WASH: f32 = 0.072;
/// The pool at the bottom corner, in parts of the height: its reach to the
/// right and up (an oval, wider than tall), how far its centre sits below
/// the bottom; and its alpha at the centre, falling as (1 - t²)^6 to
/// nothing at the rim.
const POOL: (f32, f32, f32, f32) = (1.15, 0.85, 0.05, 0.10);

const SKSL: &str = "
uniform float4 area;  // x, y, width, height
uniform float4 bg;    // rgb
uniform float4 ac;    // rgb, a: strength
uniform float4 shape; // wash, pool reach right, up, centre below
uniform float4 more;  // pool alpha

// Dave Hoskins' hash without sine: 0..1, stable per pixel
float hash(float2 p) {
    float3 q = fract(float3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

half4 main(float2 p) {
    float2 at = p - area.xy;
    float w = area.z;
    float h = area.w;
    float wash = shape.x * pow(1.0 - clamp(at.x / w, 0.0, 1.0), 4.0);
    float2 d = float2(at.x / (shape.y * h), (h * (1.0 + shape.w) - at.y) / (shape.z * h));
    float d2 = dot(d, d);
    float pool = d2 < 1.0 ? more.x * pow(1.0 - d2, 6.0) : 0.0;
    float a = (1.0 - (1.0 - wash) * (1.0 - pool)) * ac.a;
    // triangle noise, -1..1 of an 8-bit step, before the rounding
    float n = (hash(p) + hash(p + 17.17) - 1.0) / 255.0;
    return half4(half3(mix(bg.rgb, ac.rgb, a) + n), 1.0);
}
";

/// Fills kept: the panel's and a box's (two strengths), each in both themes.
const KEPT: usize = 4;

thread_local! {
    /// The fills made, by (background, accent, strength): the same one keeps
    /// its identity, so Freya does not take it for a change each render.
    /// One per key: the panel and a box (separate windows, one UI thread)
    /// took turns recompiling the shader with a single slot.
    static MADE: RefCell<Vec<Made>> = const { RefCell::new(Vec::new()) };
}

/// A fill and the (background, accent, strength) it was made for.
type Made = ((u32, u32, u32), Fill);

fn rgb(c: Color) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0)
}

fn fill(bg: Color, accent: Color, k: f32) -> Option<Fill> {
    let effect = RuntimeEffect::make_for_shader(SKSL, None)
        .inspect_err(|e| log::error!("glow shader: {e}"))
        .ok()?;
    let ([br, bgr, bb], [ar, ag, ab]) = (rgb(bg), rgb(accent));
    let fixed = [br, bgr, bb, 0.0, ar, ag, ab, k];
    let shape = [WASH, POOL.0, POOL.1, POOL.2, POOL.3, 0.0, 0.0, 0.0];
    let shader = ShaderFill::new(SKSL, effect, move |effect: &RuntimeEffect, area: Area| {
        let mut u = vec![area.min_x(), area.min_y(), area.width(), area.height()];
        u.extend(fixed);
        u.extend(shape);
        let bytes: Vec<u8> = u.iter().flat_map(|f| f.to_ne_bytes()).collect();
        effect.make_shader(Data::new_copy(&bytes), &[], None)
    });
    Some(shader.into())
}

/// A box's glow (the fix and translation boxes): small, so stronger.
pub const BOX: f32 = 3.0;

/// The glow as a fill: the panel's, or a box's whole background (the
/// shader fits whatever it fills).
pub fn wash(p: &Palette, strength: f32) -> Fill {
    // light: the same mix of a dark accent on near-white shows less
    let k = strength * if p.dark { 1.0 } else { 1.5 };
    let (bg, accent) = (p.bg, p.accent);
    let id = |c: Color| u32::from_be_bytes([c.a(), c.r(), c.g(), c.b()]);
    let key = (id(bg), id(accent), k.to_bits());
    MADE.with_borrow_mut(|made| {
        if let Some((_, f)) = made.iter().find(|(k, _)| *k == key) {
            return f.clone();
        }
        let Some(f) = fill(bg, accent, k) else {
            return Fill::Color(bg);
        };
        if made.len() == KEPT {
            made.remove(0);
        }
        made.push((key, f.clone()));
        f
    })
}

/// The glow behind the chat and the divider, from `left` (points: the
/// sidebar's width) to the window's right and bottom edges.
pub fn glow(p: &Palette, left: f32) -> Rect {
    let scale = *Platform::get().current_window().scale_factor.read() as f32;
    let background = wash(p, 1.0);
    rect()
        .position(Position::new_absolute().top(0.0).left(left))
        // each level down is a layer up (freya-core data.rs: parent + n + 1):
        // on the body's own, under the sidebar and everything in the chat
        .layer(Layer::Relative(-1))
        // a size function works in device pixels, `left` is in points
        .width(Size::func_data(
            move |c| Some(c.parent - left * scale),
            &(left * scale).to_bits(),
        ))
        .height(Size::fill())
        .background(background)
}
