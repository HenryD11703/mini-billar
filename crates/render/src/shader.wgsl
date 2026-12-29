struct Patch {
    geom: vec4f, // centro x, centro y, medio ancho, medio alto
    kind: vec4f, // tipo, 1 si es elipse, fuerza 1 a 3, ráfaga 0 a 1
    dir: vec4f,  // dirección x, y, avance de la animación
};
struct Globals {
    view_proj: mat4x4f,
    light_proj: mat4x4f,
    eye: vec4f,
    light: vec4f,
    info: vec4f, // tiempo, troneras, parches, huecos
    table: vec4f, // ancho, alto
    pockets: array<vec4f, 8>,
    patches: array<Patch, 8>,
    pits: array<vec4f, 4>,
};
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_samp: sampler_comparison;
@group(1) @binding(2) var digits: texture_2d<f32>;
@group(1) @binding(3) var digits_samp: sampler;

struct In {
    @location(0) pos: vec3f,
    @location(1) nor: vec3f,
    @location(2) m0: vec4f,
    @location(3) m1: vec4f,
    @location(4) m2: vec4f,
    @location(5) m3: vec4f,
    @location(6) color: vec4f,
    @location(7) info: vec4f, // material, dato, brillo, 0
};
struct Out {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) nor: vec3f,
    @location(2) local: vec3f,
    @location(3) color: vec4f,
    @location(4) @interpolate(flat) info: vec4f,
};

@vertex fn vs(v: In) -> Out {
    let m = mat4x4f(v.m0, v.m1, v.m2, v.m3);
    let w = m * vec4f(v.pos, 1.0);
    var o: Out;
    o.clip = g.view_proj * w;
    o.world = w.xyz;
    // Con escalas distintas por eje, la normal necesita la matriz de cofactores.
    let k = mat3x3f(cross(m[1].xyz, m[2].xyz), cross(m[2].xyz, m[0].xyz), cross(m[0].xyz, m[1].xyz));
    o.nor = normalize(k * v.nor);
    o.local = v.pos;
    o.color = v.color;
    o.info = v.info;
    return o;
}
@vertex fn vs_shadow(v: In) -> @builtin(position) vec4f {
    let m = mat4x4f(v.m0, v.m1, v.m2, v.m3);
    return g.light_proj * m * vec4f(v.pos, 1.0);
}

fn hash(p: vec2f) -> f32 {
    var q = fract(p * vec2f(0.1031, 0.1030));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x),
               mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), u.x), u.y);
}
fn shadow(world: vec3f) -> f32 {
    let p = g.light_proj * vec4f(world, 1.0);
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    var s = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            s += textureSampleCompareLevel(shadow_map, shadow_samp, uv + vec2f(f32(x), f32(y)) * 1.3 / 2048.0, p.z - 0.0025);
        }
    }
    return s / 9.0;
}
/// Flechas que avanzan: `a` a lo largo, `b` a lo ancho, en metros.
fn arrows(a: f32, b: f32, phase: f32, size: f32) -> f32 {
    let row = floor(b / size);
    let v = abs(fract(b / size) - 0.5) * 2.0;
    let u = fract(a / (size * 2.6) - phase + hash(vec2f(row, 7.0)) + v * 0.17);
    return smoothstep(0.0, 0.03, u) * smoothstep(0.17, 0.12, u) * smoothstep(0.85, 0.7, v);
}

struct Mat { color: vec3f, n: vec3f, gloss: f32 };

fn cloth(p: vec2f) -> Mat {
    var m: Mat;
    m.n = vec3f(0.0, 1.0, 0.0);
    m.gloss = 0.0;
    m.color = vec3f(0.013, 0.19, 0.27) * (0.92 + 0.16 * noise(p * 420.0));
    for (var i = 0; i < i32(g.info.z); i++) {
        let z = g.patches[i];
        let d = (p - z.geom.xy) / z.geom.zw;
        let edge = 0.004 / min(z.geom.z, z.geom.w);
        let wob = (noise(p * 38.0 + f32(i) * 9.0) - 0.5) * select(0.09, 0.05, z.kind.x > 0.5 && z.kind.x < 1.5);
        var r = max(abs(d.x), abs(d.y));
        if (z.kind.y > 0.5) { r = length(d) + wob; }
        let k = smoothstep(1.0 + edge, 1.0 - edge, r);
        if (k <= 0.0) { continue; }
        let f = z.kind.z;
        var c = m.color;
        var n = m.n;
        var gloss = 0.0;
        let along = dot(p, z.dir.xy);
        let across = dot(p, vec2f(-z.dir.y, z.dir.x));
        if (z.kind.x < 0.5) { // arena
            let grain = noise(p * 330.0);
            c = mix(vec3f(0.80, 0.58, 0.29), vec3f(0.50, 0.25, 0.08), (f - 1.0) * 0.5) * (0.72 + 0.5 * grain);
            let w = p * 26.0 + noise(p * 9.0) * 4.0;
            n = normalize(vec3f(sin(w.x + w.y) * 0.28 + grain * 0.3 - 0.15, 1.0, cos(w.y * 1.3) * 0.12));
        } else if (z.kind.x < 1.5) { // aceite
            let q = p - z.geom.xy;
            let rr = length(q) + 0.001;
            let spin = sign(z.dir.x);
            let swirl = atan2(q.y, q.x) * 2.0 - spin * (r * 5.5 + z.dir.z * 6.0);
            let band = smoothstep(0.80, 0.97, sin(swirl)) * smoothstep(0.82, 0.55, r) * smoothstep(0.08, 0.3, r);
            // Película de colores solo en la orilla, como un charco de aceite.
            let film = 0.5 + 0.5 * cos(vec3f(0.0, 2.1, 4.2) + r * 13.0 + noise(p * 16.0) * 2.5);
            let rim = smoothstep(0.62, 0.86, r) * smoothstep(1.02, 0.9, r);
            c = vec3f(0.007, 0.010, 0.018) + film * rim * 0.16 + band * vec3f(0.55, 0.72, 0.85) * (0.25 + f * 0.15);
            gloss = 1.0;
        } else if (z.kind.x < 2.5) { // agua
            let t = g.info.x;
            let q = vec2f(along - z.dir.z * 0.35, across);
            let e = 0.006;
            let h = noise(q * 24.0) + 0.5 * noise(q * 55.0 + t * 0.6);
            let hx = noise((q + vec2f(e, 0.0)) * 24.0) + 0.5 * noise((q + vec2f(e, 0.0)) * 55.0 + t * 0.6);
            let hy = noise((q + vec2f(0.0, e)) * 24.0) + 0.5 * noise((q + vec2f(0.0, e)) * 55.0 + t * 0.6);
            n = normalize(vec3f((h - hx) * 0.9, 1.0, (h - hy) * 0.9));
            c = mix(vec3f(0.07, 0.42, 0.68), vec3f(0.01, 0.16, 0.42), (f - 1.0) * 0.5) * (0.75 + h * 0.35);
            c = mix(c, vec3f(0.85, 0.95, 1.0), arrows(along, across, z.dir.z, 0.05) * 0.45);
            gloss = 1.0;
        } else if (z.kind.x < 3.5) { // viento
            let a = arrows(along, across, z.dir.z, 0.045);
            c = mix(m.color, vec3f(1.0), 0.07 + a * (0.1 + 0.65 * z.kind.w));
        } else { // hielo
            let v = abs(noise(p * 17.0) - 0.5);
            let crack = smoothstep(0.02, 0.0, v) * 0.5;
            c = mix(vec3f(0.42, 0.66, 0.78), vec3f(0.20, 0.47, 0.68), (f - 1.0) * 0.5) * (0.9 + 0.15 * noise(p * 7.0)) + crack * 0.35;
            gloss = 0.7;
        }
        m.color = mix(m.color, c, k);
        m.n = normalize(mix(m.n, n, k));
        m.gloss = mix(m.gloss, gloss, k);
    }
    return m;
}

@fragment fn fs(o: Out) -> @location(0) vec4f {
    let kind = i32(o.info.x + 0.5);
    let p = o.world.xz;
    var sh = 1.0;
    let lit = shadow(o.world);
    // Todo lo que forma la mesa se recorta en las troneras.
    if (kind == 1 || kind == 4) {
        for (var i = 0; i < i32(g.info.y); i++) {
            if (distance(p, g.pockets[i].xy) < g.pockets[i].z && o.world.y > -0.095) { discard; }
        }
    }
    if (kind == 1) {
        for (var i = 0; i < i32(g.info.w); i++) {
            let q = g.pits[i];
            if (p.x > q.x && p.y > q.y && p.x < q.z && p.y < q.w) { discard; }
        }
    }
    if (kind == 3) { return o.color; }
    if (kind == 6) { return vec4f(o.color.rgb * (0.62 + 0.38 * lit), 1.0); }
    if (kind == 5) {
        let inside = p.x > 0.0 && p.y > 0.0 && p.x < g.table.x && p.y < g.table.y;
        if (o.world.y > 0.0 && inside) { discard; }
        let deep = clamp((o.world.y + 0.09) / 0.13, 0.0, 1.0);
        return vec4f(o.color.rgb * (0.12 + 0.5 * smoothstep(0.55, 1.0, deep)), 1.0);
    }

    let v = normalize(g.eye.xyz - o.world);
    var n = normalize(o.nor);
    if (dot(n, v) < 0.0) { n = -n; }
    var c = o.color.rgb;
    var gloss = o.info.z;
    if (kind == 1) {
        let m = cloth(p);
        c = m.color;
        gloss = m.gloss;
        // Lo alto se tiñe de dorado y lo hondo de azul oscuro. Las curvas de nivel
        // corren cuesta abajo: salen de las lomas y entran en los hoyos.
        let y = o.world.y;
        let high = smoothstep(0.0, 0.06, y);
        let low = smoothstep(0.0, 0.045, -y);
        c = mix(c, c * 0.35 + vec3f(0.62, 0.50, 0.12), high * 0.8);
        c = mix(c, c * 0.25 + vec3f(0.012, 0.012, 0.075), low * 0.9);
        let tilt = length(n.xz);
        let line = abs(fract(y / 0.0125 + g.info.x * 0.45) - 0.5) * 0.0125 / max(tilt, 0.02);
        c = mix(c, select(vec3f(0.30, 0.55, 0.95), vec3f(1.0, 0.98, 0.85), y > 0.0), smoothstep(0.0034, 0.0016, line) * smoothstep(0.04, 0.14, tilt) * 0.6);
        n = normalize(vec3f(n.x * 2.4, n.y, n.z * 2.4) + m.n - vec3f(0.0, 1.0, 0.0));
    } else if (kind == 4) { // marco a rayas
        let s = select(o.world.x, o.world.z, o.info.y > 0.5);
        let q = max(max(-p.x, p.x - g.table.x), max(-p.y, p.y - g.table.y));
        let red = step(0.5, fract(s / 0.18)) * step(0.052, q);
        c = mix(vec3f(1.0, 0.94, 0.85), vec3f(0.70, 0.045, 0.014), red);
    } else if (kind == 7) { // rampa con flechas hacia el corte
        let u = o.local.x * o.info.y * 3.0 - abs(o.local.z) * 1.2 - g.info.x * 0.9;
        let top = step(0.2, abs(normalize(o.nor).y));
        let arrow = smoothstep(0.5, 0.56, fract(u)) * smoothstep(1.0, 0.94, fract(u)) * step(abs(o.local.z), 0.4);
        c = mix(c * 0.45, mix(c, vec3f(1.0, 0.94, 0.85), arrow * 0.85), top);
    } else if (kind == 2) { // bola
        let d = normalize(o.local);
        let num = o.info.y;
        if (num > 0.5) {
            let r = length(d.xz);
            let disc = smoothstep(0.60, 0.57, r);
            let uv = vec2f(d.x * sign(d.y), d.z) / 0.60 * 0.5 + 0.5;
            let a = textureSampleLevel(digits, digits_samp, vec2f((clamp(uv.x, 0.02, 0.98) + num) / 10.0, clamp(uv.y, 0.02, 0.98)), 0.0).r;
            c = mix(c, mix(vec3f(1.0, 0.95, 0.88), vec3f(0.008, 0.03, 0.045), a), disc);
        } else {
            let a = abs(d);
            c = mix(c, vec3f(0.70, 0.045, 0.014), smoothstep(0.984, 0.989, max(a.x, max(a.y, a.z))));
        }
    }
    let l = g.light.xyz;
    let diff = max(dot(n, l), 0.0) * lit;
    let sky = mix(vec3f(0.36, 0.29, 0.22), vec3f(0.42, 0.46, 0.5), n.y * 0.5 + 0.5);
    var col = c * (sky + diff * vec3f(1.0, 0.93, 0.8) * 0.95);
    if (gloss > 0.0) {
        let r = reflect(-v, n);
        let fres = 0.04 + 0.6 * pow(1.0 - max(dot(n, v), 0.0), 4.0);
        let spec = pow(max(dot(r, l), 0.0), 90.0) * lit * 1.3;
        let lamp = smoothstep(0.55, 0.95, r.y) * 0.5 + 0.35;
        col += gloss * (spec + fres * lamp * vec3f(1.0, 0.96, 0.9));
    }
    return vec4f(col, o.color.a);
}
