//! The shop's opening hours, and what Coucou tells a customer who writes while it is closed or asks
//! when it opens. Monday to Friday 8h30–11h45 and 13h30–18h; Saturday and Sunday closed. Some
//! Fridays the owner travels and the shop opens only in the morning, until 11h30: Coucou asks him
//! on Wednesday (two days before) and keeps his answer in `horario.json`.
//!
//! Nothing here is private: the hours are on the shop's door. The functions are pure (a date and a
//! time in, a text out) so they are tested without a clock.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MORNING: (u32, u32) = (8 * 60 + 30, 11 * 60 + 45);
const AFTERNOON: (u32, u32) = (13 * 60 + 30, 18 * 60);
/// On a short Friday the shop closes here, with no afternoon.
const SHORT_FRIDAY_END: u32 = 11 * 60 + 30;

/// A calendar day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: u32,
    pub month: u32,
    pub day: u32,
}

impl Day {
    pub fn new(year: u32, month: u32, day: u32) -> Day {
        Day { year, month, day }
    }

    /// "2026-12-11": the key of the state file.
    pub fn key(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// "11/12".
    pub fn short(&self) -> String {
        format!("{:02}/{:02}", self.day, self.month)
    }

    /// Days since 1970-01-01 (the civil calendar).
    fn number(&self) -> i64 {
        let (y, m, d) = (i64::from(self.year), i64::from(self.month), i64::from(self.day));
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn from_number(n: i64) -> Day {
        let z = n + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        Day { year: y as u32, month: m as u32, day: d as u32 }
    }

    /// 0 = Monday … 6 = Sunday.
    pub fn weekday(&self) -> u32 {
        // 1970-01-01 was a Thursday.
        (self.number() + 3).rem_euclid(7) as u32
    }

    pub fn plus(&self, days: i64) -> Day {
        Day::from_number(self.number() + days)
    }
}

/// What the owner told Coucou, kept between runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Fridays when the shop opens only in the morning, "2026-12-11".
    #[serde(default)]
    pub short_fridays: Vec<String>,
    /// Fridays the owner was already asked about.
    #[serde(default)]
    pub asked: Vec<String>,
    /// Fridays the owner already answered.
    #[serde(default)]
    pub answered: Vec<String>,
}

impl State {
    pub fn is_short(&self, day: Day) -> bool {
        day.weekday() == 4 && self.short_fridays.contains(&day.key())
    }

    /// Keeps the last 10 entries of each list.
    pub fn trimmed(mut self) -> State {
        for list in [&mut self.short_fridays, &mut self.asked, &mut self.answered] {
            list.sort();
            list.dedup();
            let extra = list.len().saturating_sub(10);
            list.drain(..extra);
        }
        self
    }
}

fn path() -> PathBuf {
    crate::settings::local_dir().join("horario.json")
}

pub fn load() -> State {
    std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(state: &State) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&state.clone().trimmed()).map_err(|e| e.to_string())?;
    std::fs::write(path(), text).map_err(|e| e.to_string())
}

/// The spans of the day, in minutes since midnight.
fn spans(day: Day, state: &State) -> Vec<(u32, u32)> {
    match day.weekday() {
        0..=3 => vec![MORNING, AFTERNOON],
        4 if state.is_short(day) => vec![(MORNING.0, SHORT_FRIDAY_END)],
        4 => vec![MORNING, AFTERNOON],
        _ => Vec::new(),
    }
}

pub fn is_open(day: Day, minute: u32, state: &State) -> bool {
    spans(day, state).iter().any(|(from, to)| minute >= *from && minute < *to)
}

/// "8h30", "13h30", "18h".
pub fn clock(minute: u32) -> String {
    let (h, m) = (minute / 60, minute % 60);
    if m == 0 {
        format!("{h}h")
    } else {
        format!("{h}h{m:02}")
    }
}

fn weekday_name(wd: u32) -> &'static str {
    ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"][wd as usize % 7]
}

/// When the shop opens next: "hoje às 13h30", "amanhã às 8h30", "segunda às 8h30".
fn next_opening(day: Day, minute: u32, state: &State) -> String {
    for ahead in 0..8 {
        let d = day.plus(ahead);
        for (from, _) in spans(d, state) {
            if ahead > 0 || from > minute {
                let when = match ahead {
                    0 => "hoje".to_string(),
                    1 => "amanhã".to_string(),
                    _ => weekday_name(d.weekday()).to_string(),
                };
                return format!("{when} às {}", clock(from));
            }
        }
    }
    "em breve".into()
}

/// What a customer who writes while the shop is closed reads; None when it is open.
pub fn closed_notice(day: Day, minute: u32, state: &State) -> Option<String> {
    if is_open(day, minute, state) {
        return None;
    }
    let lunch = day.weekday() < 5 && minute >= MORNING.1 && minute < AFTERNOON.0 && !state.is_short(day);
    let next = next_opening(day, minute, state);
    let closed = if lunch {
        "Opa! A loja está no almoço agora 😊".to_string()
    } else if state.is_short(day) && minute >= SHORT_FRIDAY_END {
        "Opa! Hoje a loja funcionou só de manhã e já fechou 😊".to_string()
    } else {
        "Opa! A loja está fechada agora 😊".to_string()
    };
    Some(format!("{closed} A gente volta {next}. Pode ir mandando o que você precisa que eu já deixo anotado e a gente vê assim que abrir!"))
}

/// The hours, for a customer who asks. The next Friday is told when it is a short one.
pub fn hours_text(today: Day, state: &State) -> String {
    let regular = format!("{} às {} e {} às {}", clock(MORNING.0), clock(MORNING.1), clock(AFTERNOON.0), clock(AFTERNOON.1));
    let friday = (0..7).map(|n| today.plus(n)).find(|d| d.weekday() == 4);
    match friday.filter(|f| state.is_short(*f)) {
        Some(f) => format!(
            "A gente atende de segunda a quinta das {regular}. Sexta ({}) é só de manhã, das {} às {}. Sábado e domingo a loja fica fechada.",
            f.short(),
            clock(MORNING.0),
            clock(SHORT_FRIDAY_END)
        ),
        None => format!("A gente atende de segunda a sexta das {regular}. Sábado e domingo a loja fica fechada."),
    }
}

/// A customer asks when the shop is open.
pub fn asks_hours(text: &str) -> bool {
    let t = super::orders::plain(text.trim());
    ["horario", "que horas abre", "que horas fecha", "ate que horas", "esta aberto", "estao abertos", "abre hoje", "abre amanha", "abrem hoje", "abrem amanha", "funciona hoje", "funcionam hoje", "abre sabado", "abre domingo", "abrem sabado", "abertos hoje", "aberta hoje", "fecha que horas", "abre que horas", "abre as", "abrem as"]
        .iter()
        .any(|w| t.contains(w))
}

/// The Friday this week's question is about: today if it is Friday, else the next one.
pub fn upcoming_friday(today: Day) -> Day {
    today.plus(i64::from((4 + 7 - today.weekday()) % 7))
}

/// Wednesday from 9h through Thursday before 18h: the time to ask the owner about Friday, two
/// days ahead.
pub fn time_to_ask(today: Day, minute: u32) -> bool {
    match today.weekday() {
        2 => minute >= 9 * 60,
        3 => minute < 18 * 60,
        _ => false,
    }
}

/// How the owner answers "vai viajar na sexta?": Some(true) yes, Some(false) no, None neither.
pub fn parse_trip_answer(text: &str) -> Option<bool> {
    let t = super::orders::plain(text.trim());
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let first = *words.first()?;
    if words.len() > 6 {
        return None;
    }
    if matches!(first, "nao" | "n" | "naum") || t.contains("nao vou") || t.contains("nao viajo") {
        return Some(false);
    }
    if matches!(first, "sim" | "s" | "vou" | "viajo" | "yes" | "isso") || t.contains("vou sim") {
        return Some(true);
    }
    None
}

/// What the owner is sent when the Friday is a short one: the confirmation, then the text for the
/// WhatsApp status (Coucou cannot post a status; the owner does it).
pub fn short_friday_texts(friday: Day) -> (String, String) {
    let confirm = format!(
        "✈️ Coucou: anotado, sexta ({}) a loja fecha às {}. Quem perguntar o horário recebe isso, e quem escrever depois das {} vê que a loja fechou. Te mando o texto pro status na próxima mensagem.",
        friday.short(),
        clock(SHORT_FRIDAY_END),
        clock(SHORT_FRIDAY_END)
    );
    let status = format!(
        "📢 Aviso: sexta ({}) a loja atende só de manhã, até às {}. De segunda a quinta o horário é normal: {} às {} e {} às {}.",
        friday.short(),
        clock(SHORT_FRIDAY_END),
        clock(MORNING.0),
        clock(MORNING.1),
        clock(AFTERNOON.0),
        clock(AFTERNOON.1)
    );
    (confirm, status)
}

/// The question to the owner, on Wednesday.
pub fn trip_question(friday: Day) -> String {
    format!("✈️ Coucou: vai viajar na sexta ({})? Responde *sim* ou *não* aqui. Se for, eu aviso quem perguntar que a loja fecha às {} e te mando o texto pro status.", friday.short(), clock(SHORT_FRIDAY_END))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_knows_the_weekday() {
        assert_eq!(Day::new(2026, 12, 7).weekday(), 0, "7 Dec 2026 is a Monday");
        assert_eq!(Day::new(2026, 12, 11).weekday(), 4);
        assert_eq!(Day::new(2026, 12, 7).plus(25), Day::new(2027, 1, 1));
        assert_eq!(Day::new(2028, 2, 28).plus(2), Day::new(2028, 3, 1), "leap year");
        assert_eq!(upcoming_friday(Day::new(2026, 12, 9)), Day::new(2026, 12, 11));
        assert_eq!(upcoming_friday(Day::new(2026, 12, 11)), Day::new(2026, 12, 11));
        assert_eq!(upcoming_friday(Day::new(2026, 12, 12)), Day::new(2026, 12, 18));
    }

    #[test]
    fn the_shop_is_open_in_its_hours_and_the_notice_says_when_it_is_back() {
        let none = State::default();
        let mon = Day::new(2026, 12, 7);
        assert!(is_open(mon, 8 * 60 + 30, &none) && is_open(mon, 11 * 60 + 44, &none) && is_open(mon, 13 * 60 + 30, &none));
        assert!(!is_open(mon, 8 * 60 + 29, &none) && !is_open(mon, 11 * 60 + 45, &none) && !is_open(mon, 18 * 60, &none));
        assert_eq!(closed_notice(mon, 10 * 60, &none), None);
        let lunch = closed_notice(mon, 12 * 60, &none).unwrap();
        assert!(lunch.contains("almoço") && lunch.contains("hoje às 13h30"), "{lunch}");
        let night = closed_notice(mon, 19 * 60, &none).unwrap();
        assert!(night.contains("fechada") && night.contains("amanhã às 8h30"), "{night}");
        let early = closed_notice(mon, 7 * 60, &none).unwrap();
        assert!(early.contains("hoje às 8h30"), "{early}");
        let fri = Day::new(2026, 12, 11);
        let weekend = closed_notice(fri, 19 * 60, &none).unwrap();
        assert!(weekend.contains("segunda às 8h30"), "{weekend}");
        assert!(closed_notice(Day::new(2026, 12, 12), 10 * 60, &none).unwrap().contains("segunda às 8h30"), "Saturday is closed");
    }

    #[test]
    fn a_short_friday_closes_at_half_past_eleven_with_no_afternoon() {
        let fri = Day::new(2026, 12, 11);
        let state = State { short_fridays: vec![fri.key()], ..State::default() };
        assert!(is_open(fri, 11 * 60 + 29, &state) && !is_open(fri, 11 * 60 + 30, &state) && !is_open(fri, 14 * 60, &state));
        let late = closed_notice(fri, 14 * 60, &state).unwrap();
        assert!(late.contains("só de manhã") && late.contains("segunda às 8h30"), "{late}");
        assert!(is_open(Day::new(2026, 12, 18), 14 * 60, &state), "another Friday is normal");
        let hours = hours_text(Day::new(2026, 12, 9), &state);
        assert!(hours.contains("Sexta (11/12) é só de manhã") && hours.contains("11h30"), "{hours}");
        assert!(hours_text(Day::new(2026, 12, 9), &State::default()).contains("segunda a sexta"));
    }

    #[test]
    fn asking_the_hours_and_the_owners_answers_are_read_by_the_code() {
        for q in ["qual o horário de vocês?", "vocês estão abertos hoje?", "abre sábado?", "até que horas fica aberto", "Que horas abre?"] {
            assert!(asks_hours(q), "{q}");
        }
        for not in ["quanto custa 10 cópias", "bom dia", "tem papel couchê?"] {
            assert!(!asks_hours(not), "{not}");
        }
        assert_eq!(parse_trip_answer("Sim"), Some(true));
        assert_eq!(parse_trip_answer("vou sim"), Some(true));
        assert_eq!(parse_trip_answer("Não"), Some(false));
        assert_eq!(parse_trip_answer("nao vou"), Some(false));
        assert_eq!(parse_trip_answer("depois eu vejo isso, tô ocupado agora com um cliente"), None);
        assert_eq!(parse_trip_answer("pode imprimir"), None);
        assert!(time_to_ask(Day::new(2026, 12, 9), 9 * 60) && !time_to_ask(Day::new(2026, 12, 9), 8 * 60));
        assert!(time_to_ask(Day::new(2026, 12, 10), 10 * 60) && !time_to_ask(Day::new(2026, 12, 10), 18 * 60));
        assert!(!time_to_ask(Day::new(2026, 12, 8), 10 * 60) && !time_to_ask(Day::new(2026, 12, 11), 10 * 60));
        let (confirm, status) = short_friday_texts(Day::new(2026, 12, 11));
        assert!(confirm.contains("11/12") && status.contains("11h30") && status.contains("8h30 às 11h45"), "{confirm} {status}");
    }

    #[test]
    fn the_state_keeps_the_last_fridays_only() {
        let many: Vec<String> = (1..=14).map(|d| format!("2026-{:02}-01", d.min(12))).collect();
        let state = State { short_fridays: many, ..State::default() }.trimmed();
        assert!(state.short_fridays.len() <= 10);
    }
}
