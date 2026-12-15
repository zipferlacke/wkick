//! Prüft die 1:1 übersetzte GF-Bewegungsengine: Sammlung laden, Figur stehen/laufen/drehen lassen.
use wkick::gf::animation::BodyPart;
use wkick::gf::defines::*;
use wkick::gf::humanoid::*;
use wkick::gf::math::*;

/// Kleinstwelt: Ball weit weg, ein Spieler, Befehl = zum Ziel laufen.
pub struct TestWorld {
    pub t: i64,
    pub pos: Vector3,
    pub mov: Vector3,
    pub dir: Vector3,
    pub target: Vector3,
    pub speed: f32,
    pub look: Option<Vector3>,
    pub rng: Mt19937,
    pub ball: Vector3,
    pub special: Option<i32>,
}

impl World for TestWorld {
    fn ball_predict(&self, _ms: i32) -> Vector3 {
        self.ball
    }
    fn ball_movement(&self) -> Vector3 {
        Vector3::ZERO
    }
    fn mental_ball_prediction(&self, _i: i32, _ms: i32) -> Vector3 {
        self.ball
    }
    fn ball_touch(&mut self, _t: Vector3) {}
    fn ball_set_rotation(&mut self, _x: f32, _y: f32, _z: f32, _b: f32) {}
    fn ball_set_position(&mut self, _p: Vector3) {}
    fn ball_retainer(&self) -> Option<usize> {
        None
    }
    fn set_ball_retainer(&mut self, _p: Option<usize>) {}
    fn actual_time_ms(&self) -> i64 {
        self.t
    }
    fn is_in_play(&self) -> bool {
        true
    }
    fn is_in_set_piece(&self) -> bool {
        false
    }
    fn designated_possession_player(&self) -> Option<usize> {
        None
    }
    fn team_designated_possession_player(&self, _t: u8) -> Option<usize> {
        None
    }
    fn last_touch_team(&self) -> Option<u8> {
        None
    }
    fn team_last_touch_bias(&self, _t: u8, _d: i32) -> f32 {
        0.0
    }
    fn team_last_touch_player(&self, _t: u8) -> Option<usize> {
        None
    }
    fn team_best_possession_player(&self, _t: u8) -> Option<usize> {
        None
    }
    fn team_dynamic_side(&self, _t: u8) -> f32 {
        -1.0
    }
    fn set_last_touch_player(&mut self, _p: usize, _t: TouchType) {}
    fn select_player(&mut self, _t: u8, _p: usize) {}
    fn team_of(&self, _p: usize) -> u8 {
        0
    }
    fn player_position(&self, _p: usize) -> Vector3 {
        self.pos
    }
    fn player_movement(&self, _p: usize) -> Vector3 {
        self.mov
    }
    fn player_direction_vec(&self, _p: usize) -> Vector3 {
        self.dir
    }
    fn player_body_direction_vec(&self, _p: usize) -> Vector3 {
        self.dir
    }
    fn stats(&self, _p: usize) -> PlayerStats {
        PlayerStats::default()
    }
    fn max_velocity(&self, _p: usize) -> f32 {
        SPRINT_VELOCITY
    }
    fn height(&self, _p: usize) -> f32 {
        1.85
    }
    fn has_possession(&self, _p: usize) -> bool {
        false
    }
    fn is_goalkeeper(&self, _p: usize) -> bool {
        false
    }
    fn reaction_time_ms(&self, _p: usize) -> i32 {
        100
    }
    fn controller_float_velocity(&self, _p: usize) -> f32 {
        self.speed
    }
    fn allow_last_ditch(&self, _p: usize, _i: bool) -> bool {
        false
    }
    fn last_touch_bias(&self, _p: usize, _d: i32, _t: Option<i64>) -> f32 {
        0.0
    }
    fn last_touch_time_ms(&self, _p: usize) -> i64 {
        -100000
    }
    fn last_touch_type(&self, _p: usize) -> TouchType {
        TouchType::None
    }
    fn closest_opponent_distance(&self, _p: usize) -> f32 {
        100.0
    }
    fn time_needed_to_get_to_ball_ms(&self, _p: usize) -> i32 {
        10000
    }
    fn desired_time_to_ball_ms(&self, _p: usize) -> i32 {
        10000
    }
    fn external_controller_direction(&self, _p: usize) -> Option<Vector3> {
        None
    }
    fn request_command(&mut self, _p: usize, q: &mut PlayerCommandQueue) {
        let to = self.target - self.pos;
        let dist = to.get_2d().length();
        let (dir, v) = if dist < 0.3 { (self.dir, 0.0) } else { (to.get_2d().normalized(), self.speed.min(dist * 3.0)) };
        let look = self.look.unwrap_or(self.pos + dir * 10.0);
        if let Some(v) = self.special {
            q.push(PlayerCommand {
                desired_function_type: FunctionType::Special,
                use_special_var1: true,
                special_var1: v,
                ..Default::default()
            });
        }
        q.push(PlayerCommand {
            desired_function_type: FunctionType::Movement,
            use_desired_movement: true,
            desired_direction: dir,
            desired_velocity_float: v,
            use_desired_look_at: true,
            desired_look_at: look,
            ..Default::default()
        });
    }
    fn ai_get_pass(&mut self, _p: usize, _f: FunctionType, d: Vector3, pw: f32, _a: f32, _b: f32, _t: Option<usize>) -> (Vector3, f32, Option<usize>) {
        (d, pw, None)
    }
    fn ai_get_shot_direction(&mut self, _p: usize, d: Vector3, _a: f32) -> Vector3 {
        d
    }
    fn random(&mut self, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }
    fn trigger_controlled_ball_collision(&mut self, _p: usize) {}
    fn take_controlled_ball_collision(&mut self, _p: usize) -> bool {
        false
    }
}

fn world() -> TestWorld {
    TestWorld {
        t: 0,
        pos: Vector3::ZERO,
        mov: Vector3::ZERO,
        dir: v3(0.0, -1.0, 0.0),
        target: Vector3::ZERO,
        speed: 0.0,
        look: None,
        rng: Mt19937::new(42),
        ball: v3(40.0, 30.0, 0.11),
        special: None,
    }
}

/// läuft n Bilder à 10 ms, gibt (Position, Bewegungsname) je Bild zurück
fn run(h: &mut Humanoid, w: &mut TestWorld, frames: usize) -> Vec<(Vector3, String)> {
    let mut out = vec![];
    for _ in 0..frames {
        h.process(w);
        h.calculate_geom_offsets(w);
        h.fetch_put_buffers();
        w.t += 10;
        w.mov = h.movement();
        w.pos = h.position();
        w.dir = h.direction_vec();
        out.push((h.position(), h.current_anim_name().to_string()));
    }
    out
}

#[test]
fn collection_loads_all_gf_moves() {
    let c = wkick::gf::anims();
    let n = c.animations.len();
    // 293 Dateien (ohne Vorlagen) ×2 gespiegelt + automatisch erzeugte Übergänge
    assert!(n > 500, "nur {n} Bewegungen");
    let movement = c.animations.iter().filter(|a| a.anim_type == wkick::gf::animation::DefString::Movement).count();
    eprintln!("Bewegungen gesamt {n}, davon Fortbewegung {movement}");
}

#[test]
fn idle_stays_put_and_runs_reach_target() {
    let anims = wkick::gf::anims();
    let mut w = world();
    let mut h = Humanoid::new(anims, 0, 1.85, &mut w, Vector3::ZERO, v3(0.0, -10.0, 0.0));
    w.pos = h.position();
    let idle = run(&mut h, &mut w, 300);
    let drift = idle.last().unwrap().0.length();
    assert!(drift < 0.3, "Stehen driftet {drift}");
    // jetzt 20 m laufen (Sprint)
    w.target = v3(20.0, 0.0, 0.0);
    w.speed = SPRINT_VELOCITY;
    let r = run(&mut h, &mut w, 700);
    let d = (r.last().unwrap().0 - w.target).get_2d().length();
    let names: std::collections::BTreeSet<_> = r.iter().map(|x| x.1.clone()).collect();
    eprintln!("benutzte Bewegungen: {}", names.len());
    for n in names.iter().take(30) {
        eprintln!("  {n}");
    }
    assert!(d < 1.5, "Ziel verfehlt um {d}");
    assert!(names.len() >= 4, "zu wenige Bewegungen gewählt");
    // Geschwindigkeit nie unrealistisch, Bild zu Bild kein Sprung
    let mut vmax: f32 = 0.0;
    for p in r.windows(2) {
        let v = (p[1].0 - p[0].0).get_2d().length() * 100.0;
        vmax = vmax.max(v);
    }
    assert!(vmax < 10.5, "vmax {vmax}");
    // Gelenke: Knöchel bleiben unter Knie, Kopf/Nacken oben
    let (ankle, _) = h.joint(BodyPart::LeftAnkle);
    let (neck, _) = h.joint(BodyPart::Neck);
    assert!(neck.c[2] > 1.2 && ankle.c[2] < 0.4, "Körper verdreht: Nacken {} Knöchel {}", neck.c[2], ankle.c[2]);
}

#[test]
fn turn_on_the_spot_and_back() {
    let anims = wkick::gf::anims();
    let mut w = world();
    let mut h = Humanoid::new(anims, 0, 1.85, &mut w, Vector3::ZERO, v3(0.0, -10.0, 0.0));
    w.pos = h.position();
    w.target = v3(0.0, 12.0, 0.0); // hinter der Figur
    w.speed = WALK_VELOCITY;
    let r = run(&mut h, &mut w, 600);
    let d = (r.last().unwrap().0 - w.target).get_2d().length();
    assert!(d < 1.5, "Ziel hinten verfehlt um {d}");
}

#[test]
fn raw_sprint_anim_foot_is_planted() {
    use wkick::gf::animation::*;
    let c = wkick::gf::anims();
    let id = c.find("media/animations/movement/sprint/000_idlelevel1.anim").expect("sprint");
    let a = c.anim(id);
    let mut skel = Skeleton::player_object();
    skel.nodes[BodyPart::Player as usize].absolute = true;
    let mut offs = empty_offsets();
    let mut prev: Option<(Vector3, Vector3)> = None;
    for f in 0..a.frame_count() {
        a.apply(&mut skel, f, -1, false, 0.0, Vector3::ZERO, 0.0, &mut offs, None, 10, false);
        let la = skel.derived_position(BodyPart::LeftAnkle);
        let ra = skel.derived_position(BodyPart::RightAnkle);
        let pl = skel.position(BodyPart::Player);
        if let Some((p0, p1)) = prev {
            eprintln!(
                "{f:2} player ({:.3},{:.3},{:.3}) L ({:.3},{:.3},{:.3}) vL {:.2} R ({:.3},{:.3},{:.3}) vR {:.2}",
                pl.c[0], pl.c[1], pl.c[2], la.c[0], la.c[1], la.c[2], (la - p0).get_2d().length() * 100.0, ra.c[0], ra.c[1], ra.c[2], (ra - p1).get_2d().length() * 100.0
            );
        }
        prev = Some((la, ra));
    }
}

#[test]
fn walks_slowly_with_own_walk_moves() {
    let anims = wkick::gf::anims();
    let mut w = world();
    let mut h = Humanoid::new(anims, 0, 1.85, &mut w, Vector3::ZERO, v3(0.0, -10.0, 0.0));
    w.pos = h.position();
    run(&mut h, &mut w, 100);
    w.target = v3(0.0, -12.0, 0.0);
    w.speed = 1.5;
    let r = run(&mut h, &mut w, 1000);
    let names: std::collections::BTreeSet<_> = r.iter().map(|x| x.1.clone()).collect();
    for n in &names {
        eprintln!("  {n}");
    }
    let mut vmax: f32 = 0.0;
    for p in r.windows(2).skip(100).take(500) {
        vmax = vmax.max((p[1].0 - p[0].0).get_2d().length() * 100.0);
    }
    let d = (r.last().unwrap().0 - w.target).get_2d().length();
    eprintln!("Gehen: Ziel verfehlt um {d:.2}, schnellstes Tempo {vmax:.2}");
    assert!(names.iter().any(|n| n.contains("wkick/movement/walk")), "eigene Gehbewegung benutzt");
    assert!(vmax < 2.3, "geht, rennt nicht");
    assert!(d < 1.0);
}

#[test]
fn list_walk_moves() {
    let c = wkick::gf::anims();
    for (i, a) in c.animations.iter().enumerate() {
        if a.is_wkick_walk() {
            eprintln!("{i} {} in {:.2} out {:.2} outang {:.2} q {} type {:?} ib {:?}", a.name, a.incoming_velocity(), a.outgoing_velocity(), a.outgoing_angle(), a.vars.quadrant_id(), a.anim_type, a.incoming_body_direction());
        }
    }
}

#[test]
fn own_special_moves_are_selected_like_gf_specials() {
    for (v, name) in [(10, "selfie"), (11, "phone"), (12, "photo")] {
        let anims = wkick::gf::anims();
        let mut w = world();
        let mut h = Humanoid::new(anims, 0, 1.85, &mut w, Vector3::ZERO, v3(0.0, -10.0, 0.0));
        w.pos = h.position();
        w.special = Some(v);
        let r = run(&mut h, &mut w, 150);
        assert!(r.iter().any(|x| x.1.contains(name)), "{name} gewählt");
        let drift = r.last().unwrap().0.length();
        assert!(drift < 0.3, "{name}: bleibt stehen ({drift})");
    }
}

/// Platzverweis-Gang: lange gerade gehen – jeder neue Gehschritt mit dem anderen Fuß, der Körper
/// pendelt nicht (früher derselbe Schritt bis zu 3× hintereinander → Bein springt, „wackelt“)
#[test]
fn walking_alternates_feet_and_does_not_wobble() {
    let anims = wkick::gf::anims();
    let mut w = world();
    let mut h = Humanoid::new(anims.clone(), 0, 1.85, &mut w, Vector3::ZERO, v3(0.0, -10.0, 0.0));
    w.pos = h.position();
    run(&mut h, &mut w, 100);
    w.target = v3(0.0, -40.0, 0.0);
    w.speed = 1.4;
    let mut last_id = usize::MAX;
    let mut feet = vec![];
    let mut angles = vec![];
    for k in 0..2000 {
        run(&mut h, &mut w, 1);
        let id = h.current_anim.id;
        if id != last_id {
            let a = anims.anim(id);
            if a.is_wkick_walk() && k > 200 {
                feet.push((a.name.clone(), a.current_foot));
            }
            last_id = id;
        }
        if k > 400 && k < 1800 {
            let bd = h.body_direction_vec();
            angles.push(bd.c[1].atan2(bd.c[0]));
        }
    }
    let repeats = feet.windows(2).filter(|p| p[0].1 == p[1].1).count();
    let (lo, hi) = angles.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    eprintln!("Schritte {} gleicher Fuß hintereinander {repeats}, Blick {:.3}..{:.3}", feet.len(), lo, hi);
    for f in feet.iter().take(12) {
        eprintln!("  {} {:?}", f.0, f.1);
    }
    assert!(feet.len() >= 6, "geht mit eigenen Schritten");
    assert_eq!(repeats, 0, "Füße wechseln sich ab");
    assert!(hi - lo < 0.12, "Körper pendelt nicht ({:.3} rad)", hi - lo);
}
