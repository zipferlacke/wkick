//! 1:1-Übersetzung von `base/math` aus Gameplay Football (blunted): Vector3, Quaternion,
//! Matrix3, radian und Hilfsfunktionen. Rechenweg und Genauigkeit (float/double) wie im
//! Original, damit die Ergebnisse mit dem C++-Mitschnitt vergleichbar sind.
#![allow(clippy::excessive_precision)]

use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};

pub type Real = f32;
pub const PI: f32 = 3.1415926535897932384626433832795028841972f32;

pub fn clamp(value: f32, min: f32, max: f32) -> f32 {
    if min > value {
        return min;
    }
    if max < value {
        return max;
    }
    value
}

pub fn normalized_clamp(value: f32, min: f32, max: f32) -> f32 {
    let b = clamp(value, min, max);
    (b - min) / (max - min)
}

pub fn sign_side(n: f32) -> i32 {
    if n >= 0.0 {
        1
    } else {
        -1
    }
}

pub fn is_odd(n: i32) -> bool {
    n & 1 != 0
}

/// `curve`: linear → Sinus-S
pub fn curve(source: f32, bias: f32) -> f32 {
    ((source - 0.5) * PI).sin() * 0.5 * bias + 0.5 * bias + source * (1.0 - bias)
}

/// radian mit „gespiegelt“-Merker (GF spiegelt Bewegungen, indem es den Winkel um pi dreht)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radian {
    angle: f32,
    rotated: bool,
}
impl Radian {
    pub fn new(r: f32) -> Self {
        Radian { angle: r, rotated: false }
    }
    pub fn get(self) -> f32 {
        if self.rotated {
            self.angle - PI
        } else {
            self.angle
        }
    }
    pub fn mirror(&mut self) {
        self.rotated = !self.rotated;
    }
    pub fn add_assign(&mut self, r: Radian) {
        self.angle += r.angle;
        self.rotated ^= r.rotated;
    }
    pub fn sub_assign(&mut self, r: Radian) {
        self.angle -= r.angle;
        self.rotated ^= r.rotated;
    }
}
impl From<f32> for Radian {
    fn from(r: f32) -> Self {
        Radian::new(r)
    }
}

pub fn modulate_into_range(min: f32, max: f32, value: f32) -> f32 {
    let step = max - min;
    let mut v = value;
    while v < min {
        v += step;
    }
    while v > max {
        v -= step;
    }
    v
}

// ------------------------------------------------------------------ Vector3

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3 {
    pub c: [f32; 3],
}

#[inline]
pub const fn v3(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3 { c: [x, y, z] }
}

impl Vector3 {
    pub const ZERO: Vector3 = v3(0.0, 0.0, 0.0);
    pub fn splat(v: f32) -> Self {
        v3(v, v, v)
    }
    pub fn x(&self) -> f32 {
        self.c[0]
    }
    pub fn y(&self) -> f32 {
        self.c[1]
    }
    pub fn z(&self) -> f32 {
        self.c[2]
    }
    pub fn mirror(&mut self) {
        self.c[0] = -self.c[0];
        self.c[1] = -self.c[1];
    }
    pub fn cross(&self, f: &Vector3) -> Vector3 {
        v3(
            self.c[1] * f.c[2] - self.c[2] * f.c[1],
            self.c[2] * f.c[0] - self.c[0] * f.c[2],
            self.c[0] * f.c[1] - self.c[1] * f.c[0],
        )
    }
    pub fn dot(&self, f: &Vector3) -> f32 {
        self.c[0] * f.c[0] + self.c[1] * f.c[1] + self.c[2] * f.c[2]
    }
    /// GetLength: std::pow(float,2) rechnet in double
    pub fn length(&self) -> f32 {
        let (x, y, z) = (self.c[0] as f64, self.c[1] as f64, self.c[2] as f64);
        let mut l = (x * x + y * y + z * z).sqrt() as f32;
        if (l as f64) < 0.000001 {
            l = 0.0;
        }
        l
    }
    pub fn squared_length(&self) -> f32 {
        self.c[0] * self.c[0] + self.c[1] * self.c[1] + self.c[2] * self.c[2]
    }
    pub fn distance(&self, f: &Vector3) -> f32 {
        let v = [self.c[0] - f.c[0], self.c[1] - f.c[1], self.c[2] - f.c[2]];
        if v[0] == 0.0 && v[1] == 0.0 && v[2] == 0.0 {
            return 0.0;
        }
        let (x, y, z) = (v[0] as f64, v[1] as f64, v[2] as f64);
        let mut l = (x * x + y * y + z * z).sqrt() as f32;
        if (l as f64) < 0.000001 {
            l = 0.0;
        }
        l
    }
    pub fn normalize(&mut self) {
        let f = 1.0f32 / self.dot(self).sqrt();
        self.c[0] *= f;
        self.c[1] *= f;
        self.c[2] *= f;
    }
    pub fn normalize_or(&mut self, if_null: Vector3) {
        if self.c[0].abs() < 0.000001 && self.c[1].abs() < 0.000001 && self.c[2].abs() < 0.000001 {
            *self = if_null;
        } else {
            self.normalize();
        }
    }
    pub fn normalized(&self) -> Vector3 {
        let mut t = *self;
        t.normalize();
        t
    }
    pub fn normalized_or(&self, if_null: Vector3) -> Vector3 {
        let mut t = *self;
        t.normalize_or(if_null);
        t
    }
    /// GetNormalized(0) – häufigster Aufruf in GF
    pub fn normalized0(&self) -> Vector3 {
        self.normalized_or(Vector3::ZERO)
    }
    pub fn normalize_to(&mut self, length: f32) {
        let f = length / self.dot(self).sqrt();
        self.c[0] *= f;
        self.c[1] *= f;
        self.c[2] *= f;
    }
    pub fn normalized_to(&self, length: f32) -> Vector3 {
        let mut t = *self;
        t.normalize_to(length);
        t
    }
    pub fn normalize_max(&mut self, length: f32) {
        if self.length() > length {
            self.normalize();
            *self *= length;
        }
    }
    pub fn normalized_max(&self, length: f32) -> Vector3 {
        if self.length() > length {
            self.normalized0() * length
        } else {
            *self
        }
    }
    pub fn angle2d(&self) -> f32 {
        let mut a = self.c[1].atan2(self.c[0]);
        if a < 0.0 {
            a += 2.0 * PI;
        }
        a
    }
    pub fn angle2d_to(&self, t: &Vector3) -> f32 {
        let a = -(self.c[0] * t.c[1] - self.c[1] * t.c[0]).atan2(self.c[0] * t.c[0] + self.c[1] * t.c[1]);
        modulate_into_range(-PI, PI, a)
    }
    pub fn rotate(&mut self, q: &Quaternion) {
        let e = &q.e;
        let mut uvx = self.c[2] * e[1] - self.c[1] * e[2];
        let mut uvy = self.c[0] * e[2] - self.c[2] * e[0];
        let mut uvz = self.c[1] * e[0] - self.c[0] * e[1];
        let mut uuvx = uvz * e[1] - uvy * e[2];
        let mut uuvy = uvx * e[2] - uvz * e[0];
        let mut uuvz = uvy * e[0] - uvx * e[1];
        uvx *= 2.0 * e[3];
        uvy *= 2.0 * e[3];
        uvz *= 2.0 * e[3];
        uuvx *= 2.0;
        uuvy *= 2.0;
        uuvz *= 2.0;
        self.c[0] += uvx + uuvx;
        self.c[1] += uvy + uuvy;
        self.c[2] += uvz + uuvz;
    }
    pub fn rotate2d(&mut self, angle: f32) {
        let x = self.c[0] * angle.cos() - self.c[1] * angle.sin();
        let y = self.c[1] * angle.cos() + self.c[0] * angle.sin();
        self.c[0] = x;
        self.c[1] = y;
    }
    pub fn rotated2d(&self, angle: f32) -> Vector3 {
        let mut r = *self;
        r.rotate2d(angle);
        r
    }
    pub fn get_2d(&self) -> Vector3 {
        v3(self.c[0], self.c[1], 0.0)
    }
    pub fn absolute(&self) -> Vector3 {
        v3(self.c[0].abs(), self.c[1].abs(), self.c[2].abs())
    }
    pub fn enforce_maximum_deviation(&self, deviant: &Vector3, max_dev: f32) -> Vector3 {
        let mut r = *self;
        let d = *deviant - *self;
        let dd = d.length();
        if dd > max_dev {
            r += d.normalized() * (dd - max_dev);
        }
        r
    }
    pub fn clamped2d(&self, v1: &Vector3, v2: &Vector3) -> Vector3 {
        let mut r = *self;
        let v1_to_v2 = v2.angle2d_to(v1);
        let dir = sign_side(v1_to_v2);
        let v1_to_this = self.angle2d_to(v1);
        let v2_to_this = self.angle2d_to(v2);
        if sign_side(v1_to_this) != dir || sign_side(v2_to_this) == dir {
            r = if v1_to_this.abs() < v2_to_this.abs() { *v1 } else { *v2 };
        }
        r
    }
    /// Vector3 = Quaternion: Blickrichtung (0,0,-1) gedreht
    pub fn from_quat(q: &Quaternion) -> Vector3 {
        let blah = Quaternion::new(0.0, 0.0, -1.0, 0.0);
        let r = *q * blah * q.inverse();
        v3(r.e[0], r.e[1], r.e[2])
    }
    pub fn mul_mat3(&mut self, m: &Matrix3) {
        let t = [
            self.c[0] * m.e[0] + self.c[1] * m.e[3] + self.c[2] * m.e[6],
            self.c[0] * m.e[1] + self.c[1] * m.e[4] + self.c[2] * m.e[7],
            self.c[0] * m.e[2] + self.c[1] * m.e[5] + self.c[2] * m.e[8],
        ];
        self.c = t;
    }
    pub fn lt(&self, o: &Vector3) -> bool {
        if self.c[0] == o.c[0] {
            if self.c[1] == o.c[1] {
                self.c[2] < o.c[2]
            } else {
                self.c[1] < o.c[1]
            }
        } else {
            self.c[0] < o.c[0]
        }
    }
}

impl Add for Vector3 {
    type Output = Vector3;
    fn add(self, o: Vector3) -> Vector3 {
        v3(self.c[0] + o.c[0], self.c[1] + o.c[1], self.c[2] + o.c[2])
    }
}
impl Sub for Vector3 {
    type Output = Vector3;
    fn sub(self, o: Vector3) -> Vector3 {
        v3(self.c[0] - o.c[0], self.c[1] - o.c[1], self.c[2] - o.c[2])
    }
}
impl Neg for Vector3 {
    type Output = Vector3;
    fn neg(self) -> Vector3 {
        v3(-self.c[0], -self.c[1], -self.c[2])
    }
}
impl Mul<f32> for Vector3 {
    type Output = Vector3;
    fn mul(self, s: f32) -> Vector3 {
        v3(self.c[0] * s, self.c[1] * s, self.c[2] * s)
    }
}
impl Mul<Vector3> for Vector3 {
    type Output = Vector3;
    fn mul(self, s: Vector3) -> Vector3 {
        v3(self.c[0] * s.c[0], self.c[1] * s.c[1], self.c[2] * s.c[2])
    }
}
impl Div<f32> for Vector3 {
    type Output = Vector3;
    fn div(self, s: f32) -> Vector3 {
        v3(self.c[0] / s, self.c[1] / s, self.c[2] / s)
    }
}
impl AddAssign for Vector3 {
    fn add_assign(&mut self, o: Vector3) {
        self.c[0] += o.c[0];
        self.c[1] += o.c[1];
        self.c[2] += o.c[2];
    }
}
impl SubAssign for Vector3 {
    fn sub_assign(&mut self, o: Vector3) {
        self.c[0] -= o.c[0];
        self.c[1] -= o.c[1];
        self.c[2] -= o.c[2];
    }
}
impl MulAssign<f32> for Vector3 {
    fn mul_assign(&mut self, s: f32) {
        self.c[0] *= s;
        self.c[1] *= s;
        self.c[2] *= s;
    }
}

// ------------------------------------------------------------------ Matrix3

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix3 {
    pub e: [f32; 9],
}
impl Matrix3 {
    #[allow(clippy::too_many_arguments)]
    pub fn new(v: [f32; 9]) -> Self {
        Matrix3 { e: v }
    }
}

// ------------------------------------------------------------------ Quaternion

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quaternion {
    pub e: [f32; 4],
}
pub const QUATERNION_IDENTITY: Quaternion = Quaternion { e: [0.0, 0.0, 0.0, 1.0] };

impl Default for Quaternion {
    fn default() -> Self {
        QUATERNION_IDENTITY
    }
}

impl Quaternion {
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Quaternion { e: [x, y, z, w] }
    }
    pub fn from_mat3(m: &Matrix3) -> Self {
        let t = &m.e;
        let tr = t[0] + t[4] + t[8];
        let (mut q, n4);
        if tr > 0.0 {
            q = Quaternion::new(t[7] - t[5], t[2] - t[6], t[3] - t[1], tr + 1.0);
            n4 = q.e[3];
        } else if t[0] > t[4] && t[0] > t[8] {
            q = Quaternion::new(1.0 + t[0] - t[4] - t[8], t[1] + t[3], t[2] + t[6], t[7] - t[5]);
            n4 = q.e[0];
        } else if t[4] > t[8] {
            q = Quaternion::new(t[1] + t[3], 1.0 + t[4] - t[0] - t[8], t[5] + t[7], t[2] - t[6]);
            n4 = q.e[1];
        } else {
            q = Quaternion::new(t[2] + t[6], t[5] + t[7], 1.0 + t[8] - t[0] - t[4], t[3] - t[1]);
            n4 = q.e[2];
        }
        q.scale(0.5 / n4.sqrt());
        q
    }
    /// Quaternion = Vector3 (Blickrichtung)
    pub fn from_dir(vec: &Vector3) -> Self {
        let mut z = *vec;
        z.normalize();
        let mut y = v3(0.0, -1.0, 0.0);
        let mut x = y.cross(&z);
        x.normalize();
        y = z.cross(&x);
        Quaternion::from_mat3(&Matrix3::new([x.c[0], x.c[1], x.c[2], y.c[0], y.c[1], y.c[2], z.c[0], z.c[1], z.c[2]]))
    }
    pub fn scale(&mut self, f: f32) {
        for v in self.e.iter_mut() {
            *v *= f;
        }
    }
    pub fn magnitude(&self) -> f32 {
        let e = &self.e;
        if e[0] == 0.0 && e[1] == 0.0 && e[2] == 0.0 && e[3] == 0.0 {
            return 0.0;
        }
        let m = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2] + e[3] * e[3]).sqrt();
        if (m as f64) < 0.000001 {
            return 0.0;
        }
        m
    }
    pub fn inverse(&self) -> Quaternion {
        let n = self.magnitude();
        if n < 0.000001 {
            QUATERNION_IDENTITY
        } else {
            let inv = (1.0f64 / n as f64) as f32;
            Quaternion::new(-self.e[0] * inv, -self.e[1] * inv, -self.e[2] * inv, self.e[3] * inv)
        }
    }
    pub fn normalize(&mut self) {
        let e = &self.e;
        let q = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2] + e[3] * e[3]) as f64;
        if q < 0.000001f32 as f64 {
            *self = QUATERNION_IDENTITY;
        } else if (1.0 - q).abs() < 2.107342e-08 {
            self.scale((2.0 / (1.0 + q)) as f32);
        } else {
            self.scale((1.0 / q.sqrt()) as f32);
        }
    }
    pub fn normalized(&self) -> Quaternion {
        let mut t = *self;
        t.normalize();
        t
    }
    pub fn dot(&self, s: &Quaternion) -> f32 {
        self.e[0] * s.e[0] + self.e[1] * s.e[1] + self.e[2] * s.e[2] + self.e[3] * s.e[3]
    }
    pub fn lerped(&self, bias: f32, to: &Quaternion) -> Quaternion {
        (*self * (1.0 - bias) + *to * bias).normalized()
    }
    pub fn slerped(&self, bias: f32, to: &Quaternion) -> Quaternion {
        let mut qb = *to;
        let a = &self.e;
        let mut cos_ht = (a[3] * qb.e[3] + a[0] * qb.e[0] + a[1] * qb.e[1] + a[2] * qb.e[2]) as f64;
        if cos_ht < 0.0 {
            qb = -qb;
            cos_ht = -cos_ht;
        }
        if cos_ht.abs() >= 1.0 {
            return *self;
        }
        let ht = cos_ht.acos();
        let sin_ht = (1.0 - cos_ht * cos_ht).sqrt();
        if sin_ht.abs() < 0.000001f32 as f64 {
            return Quaternion::new(
                (a[0] as f64 * 0.5 + qb.e[0] as f64 * 0.5) as f32,
                (a[1] as f64 * 0.5 + qb.e[1] as f64 * 0.5) as f32,
                (a[2] as f64 * 0.5 + qb.e[2] as f64 * 0.5) as f32,
                (a[3] as f64 * 0.5 + qb.e[3] as f64 * 0.5) as f32,
            );
        }
        let ra = ((1.0 - bias) as f64 * ht).sin() / sin_ht;
        let rb = (bias as f64 * ht).sin() / sin_ht;
        Quaternion::new(
            (a[0] as f64 * ra + qb.e[0] as f64 * rb) as f32,
            (a[1] as f64 * ra + qb.e[1] as f64 * rb) as f32,
            (a[2] as f64 * ra + qb.e[2] as f64 * rb) as f32,
            (a[3] as f64 * ra + qb.e[3] as f64 * rb) as f32,
        )
    }
    pub fn rotation_to(&self, to: &Quaternion) -> Quaternion {
        *to * self.inverse()
    }
    pub fn angle_axis(&self) -> (f32, Vector3) {
        let angle = 2.0 * self.e[3].acos();
        let div = (1.0f32 - self.e[3] * self.e[3]).sqrt() as f64;
        let axis = if div < 0.000001f32 as f64 {
            v3(self.e[0], self.e[1], self.e[2])
        } else {
            v3((self.e[0] as f64 / div) as f32, (self.e[1] as f64 / div) as f32, (self.e[2] as f64 / div) as f32)
        };
        (angle, axis)
    }
    pub fn set_angle_axis(&mut self, angle: f32, axis: &Vector3) {
        let h = 0.5 * angle;
        let s = h.sin();
        self.e = [s * axis.c[0], s * axis.c[1], s * axis.c[2], h.cos()];
    }
    pub fn from_angle_axis(angle: f32, axis: &Vector3) -> Self {
        let mut q = QUATERNION_IDENTITY;
        q.set_angle_axis(angle, axis);
        q
    }
    pub fn rotation_multiplied_by(&self, factor: f32) -> Quaternion {
        let (mut angle, axis) = self.angle_axis();
        if angle > PI {
            angle -= 2.0 * PI;
        }
        angle = (angle * factor) % (2.0 * PI);
        let mut r = QUATERNION_IDENTITY;
        r.set_angle_axis(angle, &axis);
        r.normalized()
    }
    pub fn rotation_angle(&self, to: &Quaternion) -> f32 {
        2.0 * clamp(self.dot(to), -1.0, 1.0).acos()
    }
    pub fn make_same_neighborhood(&mut self, src: &Quaternion) -> f32 {
        let mut d = self.dot(src);
        if d < 0.0 {
            d = -d;
            *self = -*self;
        }
        d
    }
    pub fn conjugated(&self) -> Quaternion {
        Quaternion::new(-self.e[0], -self.e[1], -self.e[2], self.e[3])
    }
    pub fn angles(&self) -> (f32, f32, f32) {
        let e = &self.e;
        let (x, y, z) = (0usize, 2usize, 1usize);
        let st = e[x] * e[y] + e[z] * e[3];
        if !(-0.49999..=0.49999).contains(&st) {
            if st > 0.0 {
                return (0.0, PI * 0.5, 2.0 * e[x].atan2(e[z]));
            }
            return (0.0, -PI * 0.5, -2.0 * e[x].atan2(e[z]));
        }
        let (sqx, sqy, sqz) = (e[x] * e[x], e[y] * e[y], e[z] * e[z]);
        let zz = (2.0 * e[y] * e[3] - 2.0 * e[x] * e[z]).atan2(1.0 - 2.0 * sqy - 2.0 * sqz);
        let yy = (2.0 * e[x] * e[y] + 2.0 * e[z] * e[3]).asin();
        let xx = (2.0 * e[x] * e[3] - 2.0 * e[y] * e[z]).atan2(1.0 - 2.0 * sqx - 2.0 * sqz);
        (xx, yy, zz)
    }
    pub fn set_angles(&mut self, x: f32, y: f32, z: f32) {
        let (c1, s1) = ((y as f64 / 2.0).cos() as f32, (y as f64 / 2.0).sin() as f32);
        let (c2, s2) = ((z as f64 / 2.0).cos() as f32, (z as f64 / 2.0).sin() as f32);
        let (c3, s3) = ((x as f64 / 2.0).cos() as f32, (x as f64 / 2.0).sin() as f32);
        let c1c2 = c1 * c2;
        let s1s2 = s1 * s2;
        self.e[3] = c1c2 * c3 - s1s2 * s3;
        self.e[0] = c1c2 * s3 + s1s2 * c3;
        self.e[1] = s1 * c2 * c3 + c1 * s2 * s3;
        self.e[2] = c1 * s2 * c3 - s1 * c2 * s3;
    }
    pub fn construct_matrix(&self) -> Matrix3 {
        let e = &self.e;
        let (xx, xy, xz, xw) = (e[0] * e[0], e[0] * e[1], e[0] * e[2], e[0] * e[3]);
        let (yy, yz, yw) = (e[1] * e[1], e[1] * e[2], e[1] * e[3]);
        let (zz, zw) = (e[2] * e[2], e[2] * e[3]);
        Matrix3::new([
            1.0 - 2.0 * (yy + zz),
            2.0 * (xy - zw),
            2.0 * (xz + yw),
            2.0 * (xy + zw),
            1.0 - 2.0 * (xx + zz),
            2.0 * (yz - xw),
            2.0 * (xz - yw),
            2.0 * (yz + xw),
            1.0 - 2.0 * (xx + yy),
        ])
    }
}

impl Mul<f32> for Quaternion {
    type Output = Quaternion;
    fn mul(self, s: f32) -> Quaternion {
        Quaternion::new(self.e[0] * s, self.e[1] * s, self.e[2] * s, self.e[3] * s)
    }
}
impl Mul<Quaternion> for Quaternion {
    type Output = Quaternion;
    fn mul(self, f: Quaternion) -> Quaternion {
        let a = &self.e;
        let b = &f.e;
        Quaternion::new(
            a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
            a[3] * b[1] + a[1] * b[3] + a[2] * b[0] - a[0] * b[2],
            a[3] * b[2] + a[2] * b[3] + a[0] * b[1] - a[1] * b[0],
            a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
        )
    }
}
impl Mul<Vector3> for Quaternion {
    type Output = Vector3;
    fn mul(self, fac: Vector3) -> Vector3 {
        let q = v3(self.e[0], self.e[1], self.e[2]);
        let mut uv = q.cross(&fac);
        let mut uuv = q.cross(&uv);
        uv *= 2.0 * self.e[3];
        uuv *= 2.0;
        fac + uv + uuv
    }
}
impl Add for Quaternion {
    type Output = Quaternion;
    fn add(self, o: Quaternion) -> Quaternion {
        Quaternion::new(self.e[0] + o.e[0], self.e[1] + o.e[1], self.e[2] + o.e[2], self.e[3] + o.e[3])
    }
}
impl Sub for Quaternion {
    type Output = Quaternion;
    fn sub(self, o: Quaternion) -> Quaternion {
        Quaternion::new(self.e[0] - o.e[0], self.e[1] - o.e[1], self.e[2] - o.e[2], self.e[3] - o.e[3])
    }
}
impl Neg for Quaternion {
    type Output = Quaternion;
    fn neg(self) -> Quaternion {
        Quaternion::new(-self.e[0], -self.e[1], -self.e[2], -self.e[3])
    }
}

// ------------------------------------------------------------------ Zufall wie in GF
//
// GF: boost::mt19937 + boost::uniform_real<float>(0,1) über `variate_generator`.

pub struct Mt19937 {
    mt: [u32; 624],
    idx: usize,
}
impl Mt19937 {
    pub fn new(seed: u32) -> Self {
        let mut mt = [0u32; 624];
        mt[0] = seed;
        for i in 1..624 {
            mt[i] = 1812433253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        Mt19937 { mt, idx: 624 }
    }
    pub fn seed(&mut self, seed: u32) {
        *self = Mt19937::new(seed);
    }
    pub fn next_u32(&mut self) -> u32 {
        if self.idx >= 624 {
            for i in 0..624 {
                let y = (self.mt[i] & 0x8000_0000) | (self.mt[(i + 1) % 624] & 0x7fff_ffff);
                let mut v = self.mt[(i + 397) % 624] ^ (y >> 1);
                if y & 1 != 0 {
                    v ^= 0x9908_b0df;
                }
                self.mt[i] = v;
            }
            self.idx = 0;
        }
        let mut y = self.mt[self.idx];
        self.idx += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }
    /// boost::uniform_real<float>(0,1): (eng() - min) / (max - min + 1) in float
    pub fn uniform(&mut self) -> f32 {
        loop {
            let n = self.next_u32() as f32;
            let r = n / 4294967296.0f32;
            if r < 1.0 {
                return r;
            }
        }
    }
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        let stretch = max - min;
        min + self.uniform() * stretch
    }
}
