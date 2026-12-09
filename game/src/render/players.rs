//! Spielermodelle (aus Grundkörpern), Trikots, prozedurale Animation, Ball.
use super::*;
use crate::sim::player::{Injury, PState};

pub struct PlayersPlugin;

impl Plugin for PlayersPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                spawn_match.after(super::bridge_system),
                animate_players.after(spawn_match),
                animate_ball.after(spawn_match),
            ),
        );
    }
}

#[derive(Component)]
pub struct PlayerVis {
    pub idx: usize,
    pub scale: f32,
}
#[derive(Component)]
struct Joint {
    kind: JointKind,
}
#[derive(Clone, Copy, PartialEq)]
enum JointKind {
    LegL,
    LegR,
    ArmL,
    ArmR,
    Body,
}
#[derive(Component)]
struct Marker;
#[derive(Component)]
struct ShadowOf;
#[derive(Component)]
pub struct BallVis;
#[derive(Component)]
struct BallShadow;
#[derive(Component)]
struct MatchEntity;

fn spawn_match(
    mut commands: Commands,
    game: Res<Game>,
    shared: Res<Shared>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    existing: Query<Entity, With<MatchEntity>>,
    model: Res<super::humans::HumanModel>,
    time: Res<Time>,
    mut gen: Local<u32>,
    mut wait: Local<f32>,
) {
    if *gen == game.generation {
        return;
    }
    // auf die Spielerfiguren warten (höchstens 20 s, sonst einfache Figuren)
    if game.m.is_some() && !model.ready() && !model.failed && *wait < 20.0 {
        *wait += time.delta_secs();
        return;
    }
    *wait = 0.0;
    *gen = game.generation;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(m) = game.m.as_ref() else { return };

    // Materialien je Team (Feldspieler + Torwart)
    struct KitMats {
        /// Trikot/Hose/Stutzen als Textur für die GF-Figur
        tex: Handle<Image>,
        shirt: Handle<StandardMaterial>,
        sleeve: Handle<StandardMaterial>,
        shorts: Handle<StandardMaterial>,
        socks: Handle<StandardMaterial>,
    }
    let mut make_kit = |kit: &crate::data::Kit| -> KitMats {
        let base = parse_color(&kit.shirt, Color::srgb(0.8, 0.1, 0.1));
        let pattern = kit.pattern.clone().unwrap_or_else(|| "plain".into());
        let other = parse_color(
            kit.pattern_color.as_deref().unwrap_or("#ffffff"),
            Color::WHITE,
        );
        let tex = if pattern != "plain" {
            Some(images.add(kit_texture(base, &pattern, other)))
        } else {
            None
        };
        let shirt = mats.add(StandardMaterial {
            base_color: if tex.is_some() { Color::WHITE } else { base },
            base_color_texture: tex,
            perceptual_roughness: 0.75,
            ..default()
        });
        let sleeve_c = kit
            .sleeves
            .as_deref()
            .map(|s| parse_color(s, base))
            .unwrap_or(base);
        let shorts_c = parse_color(&kit.shorts, Color::WHITE);
        let socks_c = parse_color(&kit.socks, Color::WHITE);
        let gf = images.add(super::gf_kit_image(base, sleeve_c, shorts_c, socks_c, &pattern, other));
        KitMats {
            tex: gf,
            shirt,
            sleeve: mats.add(StandardMaterial {
                base_color: sleeve_c,
                perceptual_roughness: 0.75,
                ..default()
            }),
            shorts: mats.add(StandardMaterial {
                base_color: parse_color(&kit.shorts, Color::WHITE),
                perceptual_roughness: 0.75,
                ..default()
            }),
            socks: mats.add(StandardMaterial {
                base_color: parse_color(&kit.socks, Color::WHITE),
                perceptual_roughness: 0.8,
                ..default()
            }),
        }
    };
    let kits: Vec<(KitMats, KitMats)> = m
        .teams
        .iter()
        .map(|t| {
            let pat = t
                .setup
                .kit
                .pattern
                .clone()
                .unwrap_or_else(|| "einfarbig".into());
            crate::bridge::log(format!(
                "Trikots erzeugen: {} ({}, {}) + Torwart",
                t.setup.name, t.setup.kit.shirt, pat
            ));
            (make_kit(&t.setup.kit), make_kit(&t.setup.gk_kit))
        })
        .collect();
    crate::bridge::log(format!(
        "Spielermodelle bauen: {} Spieler (Gesicht, Haare, Größe je Spieler)",
        m.players.len()
    ));

    for (idx, p) in m.players.iter().enumerate() {
        let (field, gk) = &kits[p.team as usize];
        let k = if p.is_gk { gk } else { field };
        let scale = (p.height / 1.82).clamp(0.85, 1.15);
        // Aussehen deterministisch aus dem Namen
        let hsh = p
            .name
            .bytes()
            .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        let skin = shared.skin[(hsh % shared.skin.len() as u32) as usize].clone();
        let hair = shared.hair_mats[((hsh / 7) % shared.hair_mats.len() as u32) as usize].clone();
        commands
            .spawn((
                Transform::from_scale(Vec3::splat(scale)),
                Visibility::Hidden,
                PlayerVis { idx, scale },
                MatchEntity,
            ))
            .with_children(|root| {
                root.spawn((
                    Mesh3d(shared.shadow.clone()),
                    MeshMaterial3d(shared.shadow_mat.clone()),
                    Transform::from_xyz(0.0, 0.01, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                    ShadowOf,
                ));
                for (kind, slot) in [(0usize, 0u8), (1, 1), (2, 2), (3, 3)] {
                    let _ = kind;
                    root.spawn((
                        Mesh3d(shared.ring.clone()),
                        MeshMaterial3d(shared.ring_mats[slot as usize].clone()),
                        Transform::from_xyz(0.0, 0.03, 0.0).with_scale(Vec3::new(1.0, 0.05, 1.0)),
                        Visibility::Hidden,
                        Marker,
                        Name::new(format!("ring{}", slot)),
                    ));
                }
                if model.ready() {
                    let squad = if p.team == 0 { &m.cfg.home } else { &m.cfg.away };
                    if let Some(def) = squad.players.get(p.def_idx) {
                        let look = super::humans::resolve_look(def, idx, &m.cfg.weather, &k.tex);
                        super::humans::spawn_human(root, &model, look);
                    }
                } else {
                // Oberkörper (dreht sich mit für Lehnen)
                root.spawn((
                    Transform::default(),
                    Visibility::Inherited,
                    Joint {
                        kind: JointKind::Body,
                    },
                ))
                .with_children(|body| {
                    body.spawn((
                        Mesh3d(shared.shorts.clone()),
                        MeshMaterial3d(k.shorts.clone()),
                        Transform::from_xyz(0.0, 0.92, 0.0),
                    ));
                    body.spawn((
                        Mesh3d(shared.capsule_torso.clone()),
                        MeshMaterial3d(k.shirt.clone()),
                        Transform::from_xyz(0.0, 1.3, 0.0).with_scale(Vec3::new(0.8, 1.0, 1.15)),
                    ));
                    body.spawn((
                        Mesh3d(shared.head.clone()),
                        MeshMaterial3d(skin.clone()),
                        Transform::from_xyz(0.0, 1.73, 0.0),
                    ));
                    body.spawn((
                        Mesh3d(shared.hair.clone()),
                        MeshMaterial3d(hair.clone()),
                        Transform::from_xyz(-0.015, 1.77, 0.0).with_scale(Vec3::new(1.0, 0.7, 1.0)),
                    ));
                    for (kind, z) in [(JointKind::ArmL, -0.26f32), (JointKind::ArmR, 0.26)] {
                        body.spawn((
                            Transform::from_xyz(0.0, 1.54, z),
                            Visibility::Inherited,
                            Joint { kind },
                        ))
                        .with_children(|arm| {
                            arm.spawn((
                                Mesh3d(shared.capsule_arm.clone()),
                                MeshMaterial3d(k.sleeve.clone()),
                                Transform::from_xyz(0.0, -0.1, 0.0)
                                    .with_scale(Vec3::new(1.2, 0.45, 1.2)),
                            ));
                            arm.spawn((
                                Mesh3d(shared.capsule_arm.clone()),
                                MeshMaterial3d(skin.clone()),
                                Transform::from_xyz(0.0, -0.33, 0.0),
                            ));
                        });
                    }
                });
                for (kind, z) in [(JointKind::LegL, -0.1f32), (JointKind::LegR, 0.1)] {
                    root.spawn((
                        Transform::from_xyz(0.0, 0.92, z),
                        Visibility::Inherited,
                        Joint { kind },
                    ))
                    .with_children(|leg| {
                        leg.spawn((
                            Mesh3d(shared.capsule_limb.clone()),
                            MeshMaterial3d(skin.clone()),
                            Transform::from_xyz(0.0, -0.22, 0.0)
                                .with_scale(Vec3::new(1.1, 0.6, 1.1)),
                        ));
                        leg.spawn((
                            Mesh3d(shared.capsule_limb.clone()),
                            MeshMaterial3d(k.socks.clone()),
                            Transform::from_xyz(0.0, -0.6, 0.0)
                                .with_scale(Vec3::new(1.0, 0.75, 1.0)),
                        ));
                        leg.spawn((
                            Mesh3d(shared.boot.clone()),
                            MeshMaterial3d(shared.boot_mat.clone()),
                            Transform::from_xyz(0.05, -0.88, 0.0),
                        ));
                    });
                }
                }
                // Pfeil über dem Kopf des gesteuerten Spielers
                root.spawn((
                    Mesh3d(shared.arrow.clone()),
                    MeshMaterial3d(shared.ring_mats[0].clone()),
                    Transform::from_xyz(0.0, 2.35, 0.0)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::PI)),
                    Visibility::Hidden,
                    Marker,
                    Name::new("arrow"),
                ));
            });
    }

    // Schiedsrichter und Linienrichter (GF-Figur, schwarzes Trikot)
    if model.ready() {
        let black = Color::srgb(0.06, 0.06, 0.07);
        let ref_kit = images.add(super::gf_kit_image(black, black, black, black, "plain", black));
        if let Some(def) = m.cfg.home.players.first() {
            for k in 0..3usize {
                let mut d = def.clone();
                d.name = if k == 0 { "Schiedsrichter Wagner".into() } else { format!("Assistent {k} Becker") };
                d.look = None;
                d.height = Some(182);
                let idx = crate::sim::officials::OFFICIAL_BASE + k;
                let mut look = super::humans::resolve_look(&d, idx, &m.cfg.weather, &ref_kit);
                look.boots = Color::srgb(0.03, 0.03, 0.03);
                commands
                    .spawn((Transform::default(), Visibility::Hidden, PlayerVis { idx, scale: 1.0 }, MatchEntity))
                    .with_children(|root| {
                        root.spawn((
                            Mesh3d(shared.shadow.clone()),
                            MeshMaterial3d(shared.shadow_mat.clone()),
                            Transform::from_xyz(0.0, 0.01, 0.0).with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                            ShadowOf,
                        ));
                        super::humans::spawn_human(root, &model, look);
                    });
            }
        }
    }

    let snow = m.env.cfg.kind == WeatherKind::Snow;
    crate::bridge::log(if snow {
        "Ball vorbereiten: orange (Schnee)"
    } else {
        "Ball vorbereiten"
    });
    commands.spawn((
        Mesh3d(shared.ball.clone()),
        MeshMaterial3d(if snow {
            shared.ball_mat_snow.clone()
        } else {
            shared.ball_mat.clone()
        }),
        Transform::from_translation(w(0.0, 0.0, 0.11)),
        BallVis,
        MatchEntity,
    ));
    commands.spawn((
        Mesh3d(shared.shadow.clone()),
        MeshMaterial3d(shared.shadow_mat.clone()),
        Transform::from_xyz(0.0, 0.012, 0.0)
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
            .with_scale(Vec3::splat(0.35)),
        BallShadow,
        MatchEntity,
    ));
}

fn animate_players(
    game: Res<Game>,
    time: Res<Time>,
    shared: Res<Shared>,
    mut roots: Query<(&PlayerVis, &mut Transform, &mut Visibility, &Children), Without<Joint>>,
    mut joints: Query<(&Joint, &mut Transform), Without<PlayerVis>>,
    mut markers: Query<
        (
            &Name,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (With<Marker>, Without<PlayerVis>),
    >,
    children_q: Query<&Children>,
    model: Res<super::humans::HumanModel>,
) {
    let humans = model.ready();
    let Some(m) = game.view() else { return };
    let dt = time.delta_secs().min(0.1);
    let smooth = if game.smooth() {
        1.0 - (-dt * 18.0).exp()
    } else {
        1.0
    };
    let t = time.elapsed_secs();
    for (pv, mut tf, mut vis, children) in &mut roots {
        let Some(p) = m.person(pv.idx) else {
            continue;
        };
        // Ausgewechselte bleiben sichtbar, bis sie vom Platz gegangen sind; Offizielle immer
        let shown = (p.on_pitch || p.leaving || pv.idx >= crate::sim::officials::OFFICIAL_BASE) && !crate::sim::extras::in_tunnel(p.pos);
        *vis = if shown { Visibility::Inherited } else { Visibility::Hidden };
        if !shown {
            continue;
        }
        let speed = p.vel.length();
        let fwd = p.facing;
        let mut root_y = 0.0;
        let mut tilt_fwd = if humans { 0.0 } else { (speed * 0.022).min(0.2) }; // nach vorne lehnen
        let mut roll = 0.0;
        let swing_amp = (speed / 7.5).min(1.0) * 0.75;
        let ph = p.anim * 2.3;
        let (mut leg_l, mut leg_r) = (
            (ph).sin() * swing_amp,
            (ph + std::f32::consts::PI).sin() * swing_amp,
        );
        let (mut arm_l, mut arm_r) = (-leg_l * 0.7, -leg_r * 0.7);
        let (mut arm_l_side, mut arm_r_side) = (0.12, -0.12);
        match p.state {
            PState::Kicking { .. } => {
                leg_r = 1.25;
                leg_l = -0.2;
                arm_l = -0.6;
                arm_l_side = 0.8;
                tilt_fwd = if humans { 0.0 } else { 0.12 };
            }
            PState::Tackle { .. } => {
                leg_r = 1.1;
                tilt_fwd = 0.25;
            }
            PState::Slide { .. } => {
                root_y = 0.15;
                tilt_fwd = -1.15;
                leg_r = 1.3;
                leg_l = 1.0;
                arm_l = -1.6;
                arm_r = -1.6;
            }
            PState::Fallen { .. } => {
                root_y = 0.12;
                tilt_fwd = -1.45;
                leg_l = 0.3;
                leg_r = 0.1;
                arm_l_side = 1.2;
                arm_r_side = -1.2;
            }
            PState::Dive { .. } => {
                let side = Vec2::new(fwd.cos(), fwd.sin()).perp_dot(p.vel).signum();
                roll = side * 1.35;
                root_y = p.z.max(0.3) * 0.7;
                arm_l = 2.9;
                arm_r = 2.9;
                tilt_fwd = 0.0;
            }
            PState::Jump { .. } => {
                root_y = if humans { p.z.max(0.0) * 0.6 } else { p.z.max(0.35) };
                arm_l_side = 0.9;
                arm_r_side = -0.9;
                leg_l = 0.25;
                leg_r = -0.15;
            }
            PState::Celebrate { .. } => {
                root_y = if humans { 0.0 } else { ((t * 7.0 + pv.idx as f32).sin()).abs() * 0.35 };
                arm_l_side = 2.6;
                arm_r_side = -2.6;
            }
            PState::Normal => {
                if matches!(p.injury, Injury::Knock { .. } | Injury::Hurt) {
                    // humpeln
                    leg_l *= 0.5;
                    root_y = (ph.sin()).abs() * -0.04;
                }
            }
        }
        // Torwart mit Ball: Arme vor dem Körper
        if m.ball.held && m.ball.last_touch == Some(pv.idx) {
            arm_l = 1.4;
            arm_r = 1.4;
        }
        let target = w(p.pos.x, p.pos.y, root_y);
        tf.translation = tf.translation.lerp(target, smooth);
        let rot = Quat::from_rotation_y(fwd)
            * Quat::from_rotation_x(roll)
            * Quat::from_rotation_z(-tilt_fwd);
        tf.rotation = if smooth < 1.0 {
            tf.rotation.slerp(rot, smooth)
        } else {
            rot
        };
        tf.scale = Vec3::splat(pv.scale);

        for c in children.iter() {
            if let Ok((j, mut jt)) = joints.get_mut(c) {
                match j.kind {
                    JointKind::LegL => jt.rotation = Quat::from_rotation_z(leg_l),
                    JointKind::LegR => jt.rotation = Quat::from_rotation_z(leg_r),
                    _ => {}
                }
            }
            if let Ok(grand) = children_q.get(c) {
                for g in grand.iter() {
                    if let Ok((j, mut jt)) = joints.get_mut(g) {
                        match j.kind {
                            JointKind::ArmL => {
                                jt.rotation =
                                    Quat::from_rotation_x(arm_l_side) * Quat::from_rotation_z(arm_l)
                            }
                            JointKind::ArmR => {
                                jt.rotation =
                                    Quat::from_rotation_x(arm_r_side) * Quat::from_rotation_z(arm_r)
                            }
                            _ => {}
                        }
                    }
                }
            }
            // Markierungen für menschlich gesteuerte Spieler
            if let Ok((name, mut v, mut mat)) = markers.get_mut(c) {
                let ctl = m.controllers.iter().find(|c| c.active == Some(pv.idx));
                let n = name.as_str();
                let show = match ctl {
                    Some(cc) => n == format!("ring{}", cc.slot.min(3)) || n == "arrow",
                    None => false,
                };
                *v = if show {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                if n == "arrow" {
                    if let Some(cc) = ctl {
                        mat.0 = shared.ring_mats[cc.slot.min(3) as usize].clone();
                    }
                }
            }
        }
    }
}

fn animate_ball(
    game: Res<Game>,
    time: Res<Time>,
    mut ball: Query<&mut Transform, (With<BallVis>, Without<BallShadow>)>,
    mut shadow: Query<&mut Transform, (With<BallShadow>, Without<BallVis>)>,
    hold: Res<super::humans::HandHold>,
) {
    let Some(m) = game.view() else { return };
    let dt = time.delta_secs().min(0.1);
    let b = &m.ball;
    if let Ok(mut tf) = ball.single_mut() {
        // in den Händen (Einwurf, Torwart): genau dorthin, wo die Hände sind
        let target = hold.pos.unwrap_or_else(|| w(b.pos.x, b.pos.y, b.pos.z));
        let k = if game.smooth() && hold.pos.is_none() {
            1.0 - (-dt * 25.0).exp()
        } else {
            1.0
        };
        tf.translation = tf.translation.lerp(target, k);
        let spin = w(b.spin.x, b.spin.y, b.spin.z);
        if spin.length() > 0.01 {
            tf.rotation = (Quat::from_scaled_axis(spin * dt) * tf.rotation).normalize();
        }
    }
    if let Ok(mut st) = shadow.single_mut() {
        let h = b.pos.z;
        st.translation = w(b.pos.x - h * 0.15, b.pos.y + h * 0.1, 0.012);
        st.scale = Vec3::splat(0.32 + h * 0.03);
    }
}
