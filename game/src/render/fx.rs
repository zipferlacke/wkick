//! Wetterpartikel (Regen, Schnee) und Spritzer bei Pfützen.
use super::*;
use crate::sim::util::Rng;

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (weather_particles, splashes));
    }
}

#[derive(Component)]
struct Particle {
    vel: Vec3,
    snow: bool,
}

#[derive(Component)]
struct Splash {
    vel: Vec3,
    life: f32,
}

#[derive(Default)]
struct WState {
    gen: u32,
    rng: Option<Rng>,
}

fn weather_particles(
    mut commands: Commands,
    game: Res<Game>,
    shared: Res<Shared>,
    time: Res<Time>,
    cam: Query<&MainCamera>,
    mut parts: Query<(Entity, &mut Transform, &mut Particle)>,
    mut st: Local<WState>,
) {
    st.rng.get_or_insert_with(|| Rng::new(99));
    let dt = time.delta_secs().min(0.1);
    let quality = bridge::with(|b| b.quality);
    let (kind, intensity, wind) = match game.m.as_ref() {
        Some(m) => (
            m.env.cfg.kind,
            m.env.cfg.intensity,
            w(m.env.wind.x, m.env.wind.y, 0.0),
        ),
        None => (WeatherKind::Clear, 0.0, Vec3::ZERO),
    };
    let center = cam.single().map(|c| c.look).unwrap_or(Vec3::ZERO);
    if st.gen != game.generation {
        st.gen = game.generation;
        for (e, _, _) in &parts {
            commands.entity(e).despawn();
        }
        let base = match quality {
            0 => 150.0,
            1 => 400.0,
            _ => 900.0,
        };
        let (n, snow) = match kind {
            WeatherKind::Rain => ((base * (0.3 + intensity)) as usize, false),
            WeatherKind::Snow => ((base * 0.8 * (0.3 + intensity)) as usize, true),
            _ => (0, false),
        };
        let rng = st.rng.as_mut().unwrap();
        if n > 0 {
            crate::bridge::log(format!(
                "{}: {} Partikel",
                if snow { "Schneefall" } else { "Regen" },
                n
            ));
        }
        for _ in 0..n {
            let p = center
                + Vec3::new(
                    rng.range(-45.0, 45.0),
                    rng.range(0.0, 30.0),
                    rng.range(-35.0, 35.0),
                );
            let vel = if snow {
                Vec3::new(0.0, -rng.range(0.8, 1.6), 0.0)
            } else {
                Vec3::new(0.0, -rng.range(14.0, 18.0), 0.0)
            };
            commands.spawn((
                Mesh3d(if snow {
                    shared.flake.clone()
                } else {
                    shared.drop.clone()
                }),
                MeshMaterial3d(if snow {
                    shared.flake_mat.clone()
                } else {
                    shared.drop_mat.clone()
                }),
                Transform::from_translation(p),
                Particle { vel, snow },
            ));
        }
        return;
    }
    let rng = st.rng.as_mut().unwrap();
    for (_, mut tf, mut p) in &mut parts {
        let wind_eff = if p.snow { wind * 0.6 } else { wind * 0.25 };
        if p.snow {
            p.vel.x += rng.range(-0.5, 0.5) * dt;
            p.vel.z += rng.range(-0.5, 0.5) * dt;
        }
        tf.translation += (p.vel + wind_eff) * dt;
        if !p.snow {
            // Tropfen in Fallrichtung neigen
            let dir = (p.vel + wind_eff).normalize_or_zero();
            tf.rotation = Quat::from_rotation_arc(Vec3::NEG_Y, dir);
        }
        let rel = tf.translation - center;
        if tf.translation.y < 0.0 || rel.x.abs() > 46.0 || rel.z.abs() > 36.0 {
            tf.translation = center
                + Vec3::new(
                    rng.range(-45.0, 45.0),
                    rng.range(20.0, 30.0),
                    rng.range(-35.0, 35.0),
                );
        }
    }
}

fn splashes(
    mut commands: Commands,
    mut fxq: ResMut<FxQueue>,
    shared: Res<Shared>,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Transform, &mut Splash)>,
    mut rng: Local<Option<Rng>>,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(7));
    let dt = time.delta_secs().min(0.1);
    for (pos, v) in std::mem::take(&mut fxq.splashes) {
        let n = (8.0 + v * 3.0).min(40.0) as usize;
        for _ in 0..n {
            let a = rng.range(0.0, std::f32::consts::TAU);
            let h = rng.range(0.5, 1.5) * (v * 0.25).min(3.0);
            let vel = Vec3::new(
                a.cos() * rng.range(0.5, 2.5),
                h + 1.0,
                a.sin() * rng.range(0.5, 2.5),
            );
            commands.spawn((
                Mesh3d(shared.flake.clone()),
                MeshMaterial3d(shared.splash_mat.clone()),
                Transform::from_translation(pos + Vec3::Y * 0.05)
                    .with_scale(Vec3::splat(rng.range(0.6, 1.4))),
                Splash { vel, life: 0.9 },
            ));
        }
    }
    for (e, mut tf, mut s) in &mut q {
        s.vel.y -= 9.81 * dt;
        tf.translation += s.vel * dt;
        s.life -= dt;
        if s.life <= 0.0 || tf.translation.y < 0.0 {
            commands.entity(e).despawn();
        }
    }
}
