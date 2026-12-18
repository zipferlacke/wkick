//! Ereignisse, die an UI/Audio/Netzwerk gemeldet werden.
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum GameEvent {
    Whistle {
        kind: &'static str,
    },
    Kick {
        power: f32,
        x: f32,
        y: f32,
        /// für Kommentar: wer, was, zu wem, wie weit vom Tor
        team: u8,
        player: String,
        kind: &'static str,
        receiver: Option<String>,
        goal_dist: f32,
    },
    Bounce {
        v: f32,
    },
    /// Trick (Übersteiger, Hackenpass …)
    Trick {
        team: u8,
        player: String,
        name: String,
    },
    /// Finte (Pass-/Schussbewegung abgebrochen)
    Feint {
        team: u8,
        player: String,
    },
    Post,
    Bar,
    Net,
    Splash {
        x: f32,
        y: f32,
        v: f32,
    },
    Goal {
        team: u8,
        scorer: String,
        minute: u32,
        own_goal: bool,
    },
    Save {
        team: u8,
        keeper: String,
        caught: bool,
    },
    Foul {
        team: u8,
        player: String,
        victim: String,
        penalty: bool,
        advantage: bool,
    },
    Card {
        team: u8,
        player: String,
        color: &'static str,
    },
    Injury {
        team: u8,
        player: String,
        idx: usize,
        severity: &'static str,
    },
    Offside {
        team: u8,
        player: String,
    },
    SetPiece {
        kind: &'static str,
        team: u8,
    },
    Sub {
        team: u8,
        off: String,
        on: String,
    },
    SubQueued {
        team: u8,
        off: String,
        on: String,
    },
    Slip {
        player: String,
    },
    HalfTime,
    SecondHalf,
    FullTime {
        score: [u8; 2],
    },
    AddedTime {
        minutes: u32,
    },
    Message {
        text: String,
    },
    /// Spiel unterbrochen (streaker | pyro), überspringbar
    Interruption {
        kind: &'static str,
        seconds: f32,
    },
    Resume {
        skipped: bool,
    },
    /// Standard aufgestellt (GF-Teleport): Darstellung blendet kurz ab (Kameraschnitt)
    CameraCut,
}
