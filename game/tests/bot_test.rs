//! Ein "Mensch" (Bot) spielt eine Halbzeit gegen die CPU – nur über das Pad,
//! einmal wie mit Tastatur (8 Richtungen, volle Auslenkung), einmal wie mit Controller (analog).
use glam::Vec2;
use wkick::data::*;
use wkick::sim::control::*;
use wkick::sim::*;
use wkick::sim::player::PState;
#[path = "sim_test.rs"]
mod common;

struct Bot {
    pr: [u8; N_BTN],
    held: u8,
    hold_t: f32,
    hold_b: usize,
    cool: f32,
    keyboard: bool,
}

impl Bot {
    fn tap(&mut self, b: usize, secs: f32) {
        if self.hold_t > 0.0 || self.cool > 0.0 {
            return;
        }
        self.pr[b] = self.pr[b].wrapping_add(1);
        self.held |= 1 << b;
        self.hold_t = secs;
        self.hold_b = b;
        self.cool = secs + 0.4;
    }
    fn quant(&self, v: Vec2) -> Vec2 {
        if !self.keyboard || v.length() < 0.1 {
            return v.clamp_length_max(1.0);
        }
        // 8 Richtungen wie Tasten
        let a = (v.y.atan2(v.x) / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
        Vec2::new(a.cos(), a.sin())
    }
    fn think(&mut self, m: &Match) -> Vec2 {
        let c = &m.controllers[0];
        let Some(a) = c.active else { return Vec2::ZERO };
        let me = &m.players[a];
        let team = me.team;
        let goal = m.goal_pos(team);
        let bx = m.ball.xy();
        let opp: Vec<usize> = m.on_pitch(1 - team);
        let near_opp = opp.iter().map(|&j| m.players[j].pos.distance(me.pos)).fold(99.0, f32::min);
        if let Phase::SetPiece { .. } = m.phase {
            if m.ball.owner == Some(a) || me.pos.distance(bx) < 1.5 {
                self.tap(B_PASS, 0.15);
            }
            return Vec2::ZERO;
        }
        if m.ball.owner == Some(a) {
            let to_goal = goal - me.pos;
            if to_goal.length() < 28.0 {
                if self.cool <= 0.0 && self.hold_t <= 0.0 && std::env::var("SHOTLOG").is_ok() {
                    println!("Schuss-Versuch aus {:.1} m, act {:?}", to_goal.length(), me.act.map(|a| wkick::sim::anims::get(a.id).name.clone()));
                }
                self.tap(B_SHOOT, 0.3);
                return self.quant(to_goal.normalize());
            }
            // Gegner ausweichen
            let mut dir = to_goal.normalize();
            for &j in &opp {
                let d = m.players[j].pos - me.pos;
                if d.length() < 5.0 && d.normalize().dot(dir) > 0.3 {
                    dir -= d.normalize() * 0.8;
                }
            }
            if near_opp < 2.2 {
                // Pass zum freiesten Mitspieler nach vorn
                let mates = m.on_pitch(team);
                if let Some(&r) = mates.iter().filter(|&&r| r != a && !m.players[r].is_gk).max_by(|&&x, &&y| {
                    let f = |r: usize| {
                        let rp = &m.players[r];
                        let free = opp.iter().map(|&j| m.players[j].pos.distance(rp.pos)).fold(99.0, f32::min);
                        free.min(8.0) - rp.pos.distance(me.pos) * 0.15 + (rp.pos - me.pos).dot(to_goal.normalize()) * 0.1
                    };
                    f(x).partial_cmp(&f(y)).unwrap()
                }) {
                    self.tap(B_PASS, 0.12);
                    return self.quant((m.players[r].pos - me.pos).normalize());
                }
            }
            return self.quant(dir.normalize_or_zero());
        }
        // ohne Ball: hin zum Ball, Zweikampf führen
        let to = bx - me.pos;
        if m.possession_team() == Some(1 - team) && to.length() < 1.8 {
            self.tap(B_LOB, 0.05);
        }
        if m.possession_team() == Some(team) {
            // Mitspieler hat den Ball → mitlaufen nach vorn
            return self.quant(((goal - me.pos).normalize() * 0.6).clamp_length_max(1.0));
        }
        if to.length() > 25.0 {
            self.tap(B_SWITCH, 0.05);
        }
        self.quant(to.normalize_or_zero())
    }
    fn pad(&mut self, mv: Vec2) -> Pad {
        Pad { mv, held: self.held, presses: self.pr, aim: Vec2::ZERO }
    }
    fn tick(&mut self) {
        if self.hold_t > 0.0 {
            self.hold_t -= DT;
            if self.hold_t <= 0.0 {
                self.held &= !(1 << self.hold_b);
            }
        }
        self.cool -= DT;
    }
}

fn play(keyboard: bool, seed: u64) -> (TeamStats, TeamStats, [u8; 2], f32, u32) {
    let cfg = MatchConfig {
        home: common::team_pub("Heim", 78),
        away: common::team_pub("Gast", 78),
        rules: Rules::default(),
        weather: WeatherConfig::default(),
        seed,
        difficulty: 0.5,
        controllers: vec![ControllerAssign { slot: 0, team: 0, assist: Some("semi".into()), hold_ball: None, ball_mode: Some("leave".into()) }],
        training: None,
    };
    let mut m = Match::new(cfg);
    let mut bot = Bot { pr: [0; N_BTN], held: 0, hold_t: 0.0, hold_b: 0, cool: 0.0, keyboard };
    let mut my_ball = 0u32;
    let mut sp_long = 0u32;
    let mut sp_t = 0.0;
    let mut wobble = 0u32;
    let mut ai_wob = 0u32;
    let mut pass: Option<(usize, Option<usize>, Vec2, f32)> = None;
    let mut outc = [0u32; 5];
    let mut mind: f32 = 999.0;
    for _ in 0..(60.0 * 60.0 * 6.0) as usize {
        if let Some(o) = m.ball.owner { if m.players[o].team == 0 { let d = m.players[o].pos.distance(m.goal_pos(0)); if d < mind { mind = d; } } }
        let mv = bot.think(&m);
        let pad = bot.pad(mv);
        m.set_pad(0, pad);
        bot.tick();
        let prev = m.ball.xy();
        let prev_owner = m.ball.owner;
        let act = m.controllers[0].active;
        m.step(DT);
        if std::env::var("BOTLOG").is_ok() && prev_owner.is_some() && prev_owner == act && m.ball.owner != prev_owner {
            let a = act.unwrap();
            let p = &m.players[a];
            let near = m.on_pitch(1 - p.team).iter().map(|&j| m.players[j].pos.distance(p.pos)).fold(99.0, f32::min);
            println!("t {:6.1} z {:.2} rel {:.1} verloren: neu {:?} lt {:?} team {:?} d {:.2} bv {:.1} pv {:.1} gegner {:.1} int {:?} st {:?} pend {}  mv {:?}",
                m.tick as f32 * DT, m.ball.pos.z, (m.ball.vel.truncate() - p.vel).length(), m.ball.owner, m.ball.last_touch, m.ball.last_touch.map(|l| m.players[l].team), p.pos.distance(m.ball.xy()),
                m.ball.vel.length(), p.vel.length(), near, p.intent, p.state, m.pass_from.is_some(), mv);
        }
        if pass.is_none() {
            if let (Some(f), true) = (m.pass_from, m.ball.vel.length() > 2.0) {
                if m.ball.last_touch == Some(f) {
                    pass = Some((f, m.pass_target, m.ball.xy(), m.ball.vel.length()));
                }
            }
        } else if let Some((f, t, from, v0)) = pass {
            if m.ball.last_touch != Some(f) || matches!(m.phase, Phase::SetPiece { .. }) {
                let lt = m.ball.last_touch;
                let k = if matches!(m.phase, Phase::SetPiece { .. }) { 4 }
                    else if lt == t { 0 }
                    else if lt.map(|l| m.players[l].team) == Some(m.players[f].team) { 1 }
                    else { 2 };
                outc[k] += 1;
                if std::env::var("PASSLOG").is_ok() && k >= 2 {
                    let tp = t.map(|t| m.players[t].pos);
                    println!("Pass {} v0 {v0:.1} dist {:.1} -> Ziel {:?} bei {:?} | berührt von {:?} (Team {:?}) bei {:?} bv {:.1} human {}",
                        if k == 2 {"ABGEFANGEN"} else {"AUS"}, tp.map(|p| p.distance(from)).unwrap_or(0.0), t, tp, lt, lt.map(|l| m.players[l].team), m.ball.xy(), m.ball.vel.length(), m.players[f].team == 0);
                }
                pass = None;
            }
        }
        if m.half >= 2 || matches!(m.phase, Phase::HalfTime { .. } | Phase::FullTime { .. }) {
            break;
        }
        if let Some(o) = m.ball.owner {
            let po = &m.players[o];
            if po.vel.length() < 0.4 && m.ball.xy().distance(prev) > 0.02 && !matches!(po.state, PState::Kicking { .. }) && m.pass_from.is_none() {
                ai_wob += 1;
                if std::env::var("WOBLOG").is_ok() && ai_wob % 20 == 1 {
                    println!("wackeln: Spieler {o} int {:?} st {:?} d {:.2} bv {:?} pv {:?} ai_t {:.2}", po.intent, po.state, po.pos.distance(m.ball.xy()), m.ball.vel, po.vel, m.ai_timers[o]);
                }
            }
        }
        if let Some(a) = m.controllers[0].active {
            if m.ball.owner == Some(a) {
                my_ball += 1;
                // Ball "dreht" um stehenden Spieler?
                if m.players[a].vel.length() < 0.3 && m.ball.xy().distance(prev) > 0.03 {
                    wobble += 1;
                }
            }
        }
        if matches!(m.phase, Phase::SetPiece { .. }) {
            sp_t += DT;
            if std::env::var("SPLOG").is_ok() && (sp_t * 100.0) as i32 % 100 == 0 {
                let a = m.controllers[0].active;
                let tk = match m.phase { Phase::SetPiece { taker, .. } => taker, _ => None }; if let Some(t) = tk { println!("  tk anim {} tp {} lt {:?} bv {:.1}", m.touch_anim(t), m.touch_pending(t), m.ball.last_touch, m.ball.vel.length()); }
                println!("SP t{:.0} play {} setp {} active {:?} taker {:?} desig {:?} ball {:?} hc {:?} gt {}", sp_t, m.gfm.in_play, m.gfm.in_set_piece, a, match m.phase { Phase::SetPiece { taker, .. } => taker, _ => None }, m.gfm.designated, m.ball.pos, a.map(|a| (m.gfm.pl[a].hc.action_mode, m.gfm.pl[a].hc.gauge_ms, m.gfm.pl[a].hc.held)), m.body.time_ms);
            }
            // echte Standards (Wechsel, Anstoß nach Tor) dauern; „hängt“ erst ab 35 s
            if sp_t > 35.0 {
                println!("Standard hängt: {:?}", m.phase);
                sp_long += 1;
                sp_t = 0.0;
            }
        } else {
            sp_t = 0.0;
        }
    }
    let _ = sp_long;
    println!("Ball bewegt sich bei stehendem Besitzer: {:.1} s", ai_wob as f32 * DT);
    println!("Bewegungen: Schuss ok/verfehlt {}/{}  Annahme {}/{}  Mitnahme {}/{}", m.dbg[0], m.dbg[1], m.dbg[2], m.dbg[3], m.dbg[4], m.dbg[5]);
    println!("Nächster Abstand zum Tor mit Ball: {mind:.1} m");
    println!("Pässe: Ziel {} anderer Mitspieler {} Gegner {} Aus/Standard {}", outc[0], outc[1], outc[2], outc[4]);
    (m.teams[0].stats.clone(), m.teams[1].stats.clone(), [m.teams[0].score, m.teams[1].score], my_ball as f32 * DT, wobble + sp_long * 1000)
}

#[test]
fn bot_plays_a_half() {
    let (mut shots, mut ok) = (0, 0);
    for (kb, name) in [(true, "Tastatur"), (false, "Controller")].into_iter().skip(if std::env::var("SPLOG").is_ok() {1} else {0}) {
        for seed in [1u64, 2].into_iter().take(if std::env::var("BOTLOG").is_ok() {1} else {2}) {
            let (a, b, sc, t, wob) = play(kb, seed);
            let poss = a.possession_ticks as f32 / (a.possession_ticks + b.possession_ticks).max(1) as f32;
            println!(
                "{name} #{seed}: {}:{}  Besitz {:.0}%  am Ball {:.0}s  Pässe {}/{} ok {}/{}  Schüsse {}/{} aufs Tor {}/{}  Fouls {}/{}  Wackeln {wob}",
                sc[0], sc[1], poss * 100.0, t, a.passes, b.passes, a.passes_ok, b.passes_ok, a.shots, b.shots, a.on_target, b.on_target, a.fouls, b.fouls
            );
            assert!(wob < 1000, "Standard hängt");
            shots += a.shots;
            ok += a.passes_ok;
            assert!(t > 30.0, "Mensch hat den Ball auch mal");
        }
    }
    assert!(shots >= 1, "Mensch kommt zum Schuss");
    assert!(ok >= 40, "Pässe kommen an");
}
