// Coucou's memory of the print shop's customers, kept as an Obsidian vault (Documents\Coucou\Memória):
// one note per customer, with what they ordered, written by Coucou, and a "Notas" part that is the
// shop's own: Coucou reads it and never touches it. `.coucou/clientes.json` in the vault holds the
// same history for the code (Obsidian does not show dot folders).
//
// Only what Coucou saw while running is kept: the orders, never the conversations. Everything stays
// on this computer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

/// Orders kept per customer: the oldest go.
const MAX_ENTRIES: usize = 60;
/// The orders shown to the model.
const CONTEXT_ENTRIES: usize = 5;
/// The shop's notes shown to the model.
const MAX_NOTES_CHARS: usize = 600;
const START: &str = "<!-- coucou:inicio · daqui para baixo o Coucou reescreve sozinho -->";
const END: &str = "<!-- coucou:fim -->";
const NOTES_HINT: &str = "_Escreva aqui o que o Coucou deve saber deste cliente (ex.: \"sempre frente e verso\", \"paga na retirada\"). Ele lê esta parte e nunca apaga._";

/// The vault.
pub fn vault() -> PathBuf {
    crate::platform::home_dir().join("Documents").join("Coucou").join("Memória")
}

/// One order, as the customer's note shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The message that carried the customer's file: the same order read again keeps its line.
    pub key: String,
    /// "2026-11-26"
    pub data: String,
    /// The table's line ("impressão P&B, sulfite 75g"), or "".
    pub item: String,
    /// "6 × impressão colorida, sulfite 75g + corte", or the question asked.
    pub pedido: String,
    pub total: Option<i64>,
    /// "Orçamento enviado", "Pago", "Impresso"…
    pub situacao: String,
    pub arquivo: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    pub chat: String,
    pub nome: String,
    pub telefone: String,
    /// The note's file name in the vault, chosen once.
    pub nota: String,
    pub primeiro: String,
    pub ultimo: String,
    pub pedidos: Vec<Entry>,
    /// The last messages of the conversation ("Cliente: …", "Loja: …"), oldest first.
    #[serde(default)]
    pub conversa: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Store {
    clientes: Vec<Client>,
}

/// One writer at a time (both WhatsApp accounts write here).
static WRITING: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
/// What was last written for each order, so an unchanged order is not written again.
static SEEN: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Notes an order of a customer, in the background, when it changed since it was last noted.
pub fn remember(chat: String, name: String, phone: String, entry: Entry) {
    {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let key = format!("{chat}~{}", entry.key);
        if seen.get(&key) == Some(&entry) {
            return;
        }
        if seen.len() > 5000 {
            seen.clear();
        }
        seen.insert(key, entry.clone());
    }
    std::thread::spawn(move || {
        let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(err) = write_in(&vault(), &chat, &name, &phone, entry) {
            crate::log::line(format!("memoria: could not write a customer's note: {err}"));
        }
    });
}

/// Writes a note of Coucou's own (a print shop job's sheet) in the background, at `relative` in the
/// vault. Only inside the vault.
pub fn write_note(relative: String, content: String) {
    let path = vault().join(&relative);
    if !path.starts_with(vault()) || relative.contains("..") {
        return;
    }
    std::thread::spawn(move || {
        let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| write_atomic(&path, content.as_bytes()));
        if let Err(err) = written {
            crate::log::line(format!("memoria: could not write a job's note: {err}"));
        }
    });
}

/// The shop's approved answers (the vault note "Loja": address, hours, Pix…), without the lines the
/// owner left blank; None when there are none. Read as data by the model.
pub fn shop_facts() -> Option<String> {
    std::fs::read_to_string(vault().join("Loja.md")).ok().and_then(|note| facts_of(&note))
}

fn facts_of(note: &str) -> Option<String> {
    let body = match note.strip_prefix("---") {
        Some(rest) => rest.split_once("\n---").map_or(note, |(_, after)| after),
        None => note,
    };
    let facts: Vec<String> = body
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("- ") || l.starts_with("* "))
        .map(|l| l[2..].replace("**", ""))
        .filter(|l| l.split_once(':').is_some_and(|(_, v)| !v.trim().is_empty()))
        .collect();
    let text: String = facts.join("\n").chars().take(1500).collect();
    (!text.is_empty()).then_some(text)
}

// ── Para responder ────────────────────────────────────────────────────────────
// What Coucou could not answer (an order for the manager) is written down in the vault note
// "Para responder", with an empty "Resposta:". Once the owner writes the answer there, the next
// customer who asks the same is sent those exact words.

const PENDING_NOTE: &str = "Para responder.md";
const ANSWER: &str = "- Resposta:";
/// The questions asked earlier the same day, kept in the customer's one block.
const BEFORE: &str = "- Antes, no mesmo dia:";
/// At most this many of them (the newest).
const MAX_BEFORE: usize = 8;
const PENDING_HEAD: &str = "# Para responder\n\n\
O Coucou anota aqui o que ele não soube responder sozinho (o que ele passou para um humano). Cada cliente tem um bloco por dia: se a conversa continua, o mesmo bloco é atualizado.\n\n\
**Como usar:** escreva a sua resposta depois de `Resposta:`, do jeito que mandaria no WhatsApp. \
Na próxima vez que um cliente pedir a mesma coisa, o Coucou manda as suas palavras, sem mudar nada. \
Para ele parar de usar uma resposta, apague a resposta (ou o bloco inteiro).\n";
/// Answered questions shown to the model, at most.
const MAX_ANSWERS: usize = 40;
const MAX_ANSWER_CHARS: usize = 600;

/// One question the owner answered in "Para responder".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The heading (why it went to the manager) and what the customer said.
    pub pergunta: String,
    /// The owner's own words, sent as they are.
    pub resposta: String,
}

/// Writes down, in the background, a request Coucou could not answer: `why` in a few words, the
/// customer, and their last lines. The same request of the same customer still unanswered is not
/// written twice.
pub fn note_pending(name: String, phone: String, why: String, said: Vec<String>) {
    std::thread::spawn(move || {
        let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let today = crate::platform::local_time();
        let when = format!("{:02}/{:02}/{} {:02}:{:02}", today.day, today.month, today.year, today.hour, today.minute);
        if let Err(err) = pending_in(&vault(), &name, &phone, &why, &said, &when) {
            crate::log::line(format!("memoria: could not write Para responder: {err}"));
        }
    });
}

fn one_line(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

fn pending_in(base: &Path, name: &str, phone: &str, why: &str, said: &[String], when: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(base)?;
    let path = base.join(PENDING_NOTE);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let why = one_line(why, 120).replace('#', "");
    let title = if why.trim().is_empty() { "Pedido para você".to_string() } else { why.trim().to_string() };
    let tail: String = phone.chars().filter(char::is_ascii_digit).collect::<Vec<_>>().iter().rev().take(4).rev().collect();
    let who = if name.trim().is_empty() { format!("final {tail}") } else { format!("{} (final {tail})", one_line(name, 60)) };
    // Still waiting for an answer, same request, same customer: once is enough.
    if sections(&old).iter().any(|s| s.title == title && s.answer.is_empty() && s.body.contains(&who)) {
        return Ok(());
    }
    // One block per customer a day: the same conversation going on updates its unanswered block
    // (moved to the end, with the newest words) instead of adding another one. What was asked
    // before that day stays in it, on the line "Antes, no mesmo dia".
    let day = when.split(' ').next().unwrap_or(when);
    let mine = format!("- Cliente: {who} · {day}");
    let mut parts: Vec<String> = old.split("\n## ").map(str::to_string).collect();
    let mut before: Vec<String> = Vec::new();
    if let Some(i) = (1..parts.len()).rev().find(|&i| {
        let block = format!("\n## {}", parts[i]);
        block.contains(&mine) && sections(&block).first().is_some_and(|s| s.answer.is_empty())
    }) {
        let block = parts.remove(i);
        let (old_title, body) = block.split_once('\n').unwrap_or((&block, ""));
        let mut earlier: Vec<String> = body
            .lines()
            .find_map(|l| l.trim().strip_prefix(BEFORE))
            .map(|l| l.split(" · ").map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect())
            .unwrap_or_default();
        earlier.push(old_title.trim().to_string());
        earlier.retain(|t| *t != title);
        earlier.dedup();
        before = earlier;
    }
    let old = parts.join("\n## ");
    let lines: Vec<String> = said.iter().rev().take(4).rev().map(|l| format!("  > {}", one_line(l, 200))).collect();
    let mut out = if old.trim().is_empty() { PENDING_HEAD.to_string() } else { old.trim_end().to_string() + "\n" };
    out.push_str(&format!("\n## {title}\n- Cliente: {who} · {when}\n"));
    if !before.is_empty() {
        let keep = before.len().saturating_sub(MAX_BEFORE);
        out.push_str(&format!("{BEFORE} {}\n", before[keep..].join(" · ")));
    }
    if !lines.is_empty() {
        out.push_str(&format!("- O cliente disse:\n{}\n", lines.join("\n")));
    }
    out.push_str(&format!("{ANSWER} \n"));
    write_atomic(&path, out.as_bytes())
}

struct Section {
    title: String,
    body: String,
    answer: String,
}

/// The note's blocks: each "## " heading, its lines, and the answer written after "- Resposta:"
/// (on that line and the lines under it, up to the next item or heading).
fn sections(note: &str) -> Vec<Section> {
    let mut out = Vec::new();
    for block in note.split("\n## ").skip(1) {
        let (title, body) = block.split_once('\n').unwrap_or((block, ""));
        let mut answer = Vec::new();
        let mut inside = false;
        for line in body.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix(ANSWER).or_else(|| trimmed.strip_prefix("Resposta:")) {
                inside = true;
                answer.push(rest.trim().to_string());
            } else if inside && (trimmed.starts_with("- ") || trimmed.starts_with("## ")) {
                inside = false;
            } else if inside {
                answer.push(trimmed.to_string());
            }
        }
        let answer = answer.join("\n").trim().to_string();
        out.push(Section { title: title.trim().to_string(), body: body.to_string(), answer });
    }
    out
}

/// The questions the owner answered in "Para responder", newest last.
pub fn answers() -> Vec<Answer> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    answers_in(&vault())
}

fn answers_in(base: &Path) -> Vec<Answer> {
    let note = std::fs::read_to_string(base.join(PENDING_NOTE)).unwrap_or_default();
    let mut out: Vec<Answer> = sections(&note)
        .into_iter()
        .filter(|s| !s.answer.is_empty())
        .map(|s| {
            let said: Vec<String> = s.body.lines().map(str::trim).filter_map(|l| l.strip_prefix('>')).map(|l| l.trim().to_string()).collect();
            let pergunta = if said.is_empty() { s.title.clone() } else { format!("{} (o cliente disse: {})", s.title, said.join(" / ")) };
            Answer { pergunta: one_line(&pergunta, 400), resposta: s.answer.chars().take(MAX_ANSWER_CHARS).collect() }
        })
        .collect();
    let skip = out.len().saturating_sub(MAX_ANSWERS);
    out.drain(..skip);
    out
}

/// The log is set aside past this size (registro.jsonl → registro.antigo.jsonl).
const MAX_LOG_BYTES: u64 = 5_000_000;

/// One line of `.coucou/registro.jsonl`, for the improvement cycle (evals/colher.py): what Coucou
/// said or suggested in a conversation, and what you sent there. Stays on this computer.
pub fn log_event(account: u8, chat: String, kind: &'static str, text: String, conversation: Vec<String>) {
    std::thread::spawn(move || {
        let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = vault().join(".coucou");
        let path = dir.join("registro.jsonl");
        let line = serde_json::json!({
            "quando": crate::whatsapp::now_ms(), "conta": account, "chat": chat, "tipo": kind, "texto": text, "conversa": conversation,
        });
        let written = std::fs::create_dir_all(&dir).and_then(|()| {
            if std::fs::metadata(&path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
                std::fs::rename(&path, dir.join("registro.antigo.jsonl"))?;
            }
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
            writeln!(file, "{line}")
        });
        if let Err(err) = written {
            crate::log::line(format!("memoria: could not write the log: {err}"));
        }
    });
}

// ── Order events ──────────────────────────────────────────────────────────────
// `.coucou/pedidos-eventos.jsonl`, beside registro.jsonl: one line each time the card of an order (the
// counter's or the print shop's) changes state, and one line each time the app opens. An outside
// panel (the "Quadro de pedidos") only reads it. Appended, never rewritten. It holds no phone number
// and nothing a customer wrote: only the customer's name as WhatsApp shows it, what was ordered
// (the shop's own table), the amount, and a short fixed sentence of what Coucou did.

const EVENTS_FILE: &str = "pedidos-eventos.jsonl";
const EVENTS_OLD: &str = "pedidos-eventos.antigo.jsonl";
/// The format's version, in every line.
const EVENTS_FORMAT: u32 = 1;
const MAX_WHAT_CHARS: usize = 160;
const MAX_DETAIL_CHARS: usize = 120;
const MAX_NAME_CHARS: usize = 60;
const MAX_ID_CHARS: usize = 80;
/// Where the name goes when it is a phone number, or nothing.
const NO_NAME: &str = "Cliente sem nome";

/// One order card, as the panel sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderEvent {
    /// 1 or 2: the WhatsApp account that holds the card.
    pub conta: u8,
    /// "balcao" or "grafica".
    pub tipo: &'static str,
    /// Stable id: the id of the message that carries the file (never the order's number in memory).
    pub pedido: String,
    pub cliente: String,
    pub o_que: String,
    pub valor_centavos: Option<i64>,
    pub pago: Option<bool>,
    /// novo, orcamento, aguardando_pix, para_voce, imprimindo, pronto (encerrado is written here).
    pub estado: &'static str,
    /// orcamento, perguntas, pix_impressao, grafica or voce.
    pub robo: &'static str,
    pub detalhe: String,
}

/// One line of the file.
#[derive(serde::Serialize)]
struct EventLine<'a> {
    v: u32,
    quando: i64,
    conta: u8,
    pedido: &'a str,
    cliente: &'a str,
    o_que: &'a str,
    valor_centavos: Option<i64>,
    pago: Option<bool>,
    estado: &'a str,
    robo: &'a str,
    detalhe: &'a str,
    tipo: &'a str,
}

/// One line of text: spaces folded, no control characters, at most `max` characters.
fn one_line_of(text: &str, max: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// A phone number is never in a line, whatever the line was made from: a run of 8 or more digits
/// (spaces, dashes, brackets or a plus between them) becomes "…". The words of the lines are fixed
/// or the shop's own, so this only ever catches a mistake.
fn without_phones(text: &str) -> String {
    fn flush(out: &mut String, run: &mut String, digits: &mut usize) {
        if *digits >= 8 {
            out.push('…');
            out.extend(run.chars().rev().take_while(|c| *c == ' ').collect::<String>().chars());
        } else {
            out.push_str(run);
        }
        run.clear();
        *digits = 0;
    }
    let (mut out, mut run, mut digits) = (String::new(), String::new(), 0);
    for c in text.chars() {
        let separator = matches!(c, ' ' | '-' | '(' | ')' | '+');
        if c.is_ascii_digit() || (separator && (!run.is_empty() || matches!(c, '(' | '+'))) {
            digits += usize::from(c.is_ascii_digit());
            run.push(c);
        } else {
            flush(&mut out, &mut run, &mut digits);
            out.push(c);
        }
    }
    flush(&mut out, &mut run, &mut digits);
    out
}

/// The message's id, as the gateway gives it. Some gateways build it from the chat's address
/// ("false_5511999999999@c.us_3EB0…"): the parts that hold an address go, the rest is the same every time.
fn stable_id(id: &str) -> String {
    let kept: Vec<&str> = id.split('_').filter(|part| !part.contains('@')).collect();
    let id = one_line_of(&kept.join("_"), MAX_ID_CHARS);
    if id.is_empty() { "pedido".to_string() } else { id }
}

/// The name as WhatsApp shows it, unless it is (or holds) a phone number: the file never has one.
fn customer_name(name: &str) -> String {
    let name = one_line_of(name, MAX_NAME_CHARS);
    if name.is_empty() || name.chars().filter(char::is_ascii_digit).count() >= 7 { NO_NAME.to_string() } else { name }
}

impl OrderEvent {
    /// The same text in every field, and nothing the file does not say: what is written once is not
    /// written again.
    fn cleaned(mut self) -> OrderEvent {
        self.pedido = stable_id(&self.pedido);
        self.cliente = customer_name(&self.cliente);
        self.o_que = one_line_of(&without_phones(&self.o_que), MAX_WHAT_CHARS);
        self.detalhe = one_line_of(&without_phones(&self.detalhe), MAX_DETAIL_CHARS);
        self
    }

    fn key(&self) -> String {
        format!("{}~{}~{}", self.conta, self.tipo, self.pedido)
    }

    /// Nothing the panel shows differs (the name and the robot follow from the rest).
    fn unchanged_since(&self, last: &OrderEvent) -> bool {
        self.estado == last.estado && self.pago == last.pago && self.valor_centavos == last.valor_centavos && self.o_que == last.o_que && self.detalhe == last.detalhe
    }

    fn line(&self, now: i64) -> String {
        let line = EventLine {
            v: EVENTS_FORMAT,
            quando: now,
            conta: self.conta,
            pedido: &self.pedido,
            cliente: &self.cliente,
            o_que: &self.o_que,
            valor_centavos: self.valor_centavos,
            pago: self.pago,
            estado: self.estado,
            robo: self.robo,
            detalhe: &self.detalhe,
            tipo: self.tipo,
        };
        serde_json::to_string(&line).unwrap_or_default()
    }
}

/// The line written once each time the app opens: the cards of every account are gone.
fn start_line(now: i64) -> String {
    serde_json::json!({ "v": EVENTS_FORMAT, "quando": now, "inicio": true }).to_string()
}

/// What each order was when it was last written, so an unchanged one is not written again.
static EVENTS_SEEN: LazyLock<Mutex<HashMap<String, OrderEvent>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The lines go through one writer, in the order they were made: a card's states never swap places.
static EVENTS_QUEUE: LazyLock<Mutex<Option<std::sync::mpsc::Sender<String>>>> = LazyLock::new(|| {
    let (sender, lines) = std::sync::mpsc::channel::<String>();
    let started = std::thread::Builder::new().name("pedidos-eventos".into()).spawn(move || {
        for line in lines {
            let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
            if let Err(err) = append_event(&vault().join(".coucou"), &line, MAX_LOG_BYTES) {
                crate::log::line(format!("memoria: could not write the order events: {err}"));
            }
        }
    });
    Mutex::new(started.is_ok().then_some(sender))
});

fn queue_event(line: String) {
    if line.is_empty() {
        return;
    }
    if let Some(sender) = EVENTS_QUEUE.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        let _ = sender.send(line);
    }
}

/// Adds a line to the events file, set aside as registro.jsonl is once it is past `max` bytes (a
/// failed set-aside only lets the file grow: the line is written anyway).
fn append_event(dir: &Path, line: &str, max: u64) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(EVENTS_FILE);
    if std::fs::metadata(&path).map(|m| m.len() > max).unwrap_or(false) {
        if let Err(err) = std::fs::rename(&path, dir.join(EVENTS_OLD)) {
            crate::log::line(format!("memoria: could not set the order events aside: {err}"));
        }
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    // One write: a reader never sees half of a line followed by the rest.
    file.write_all(format!("{line}\n").as_bytes())
}

/// The lines to write for `account`'s cards as they are now: one for each card that changed since it
/// was last written, and one `encerrado` for each card that is no longer there (discarded, replaced
/// by a new order of the same chat, or dropped when the list is full).
pub(crate) fn events_to_write(seen: &mut HashMap<String, OrderEvent>, account: u8, current: Vec<OrderEvent>, now: i64) -> Vec<String> {
    let current: Vec<OrderEvent> = current.into_iter().map(OrderEvent::cleaned).collect();
    let alive: std::collections::HashSet<String> = current.iter().map(OrderEvent::key).collect();
    let mine = format!("{account}~");
    let mut gone: Vec<String> = seen.keys().filter(|k| k.starts_with(&mine) && !alive.contains(*k)).cloned().collect();
    gone.sort();
    let mut lines = Vec::new();
    for key in gone {
        if let Some(last) = seen.remove(&key) {
            lines.push(OrderEvent { estado: "encerrado", detalhe: "Cartão encerrado".into(), ..last }.line(now));
        }
    }
    for event in current {
        let key = event.key();
        if seen.get(&key).is_some_and(|last| event.unchanged_since(last)) {
            continue;
        }
        lines.push(event.line(now));
        seen.insert(key, event);
    }
    lines
}

/// Writes, in the background, what changed in `account`'s order cards (the counter's and the print
/// shop's, all of them every time: what did not change is not written).
pub fn log_order_events(account: u8, current: Vec<OrderEvent>) {
    let now = crate::whatsapp::now_ms();
    let mut seen = EVENTS_SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    // Queued while `seen` is held, so two calls never reach the writer out of turn.
    for line in events_to_write(&mut seen, account, current, now) {
        queue_event(line);
    }
}

/// The app opened: written before any order, so the panel drops the cards of the last run.
pub fn log_start() {
    let _order = EVENTS_SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    queue_event(start_line(crate::whatsapp::now_ms()));
}

/// Messages of a conversation kept in the customer's note.
const KEPT_MESSAGES: usize = 20;
const MAX_KEPT_CHARS: usize = 300;

/// What the model is told about this customer, or None for someone new. `live`: the conversation
/// the model already sees; only the saved messages from before it are added.
pub fn context(chat: &str, live: &[String]) -> Option<String> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    context_in(&vault(), chat, live)
}

/// Keeps the last messages of a customer's conversation in their note, in the background: what is
/// on screen now joined to what was kept before (after a restart, the chat on screen is short).
pub fn remember_conversation(chat: String, name: String, phone: String, live: Vec<String>) {
    if live.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let today = crate::platform::local_time();
        let date = format!("{}-{:02}-{:02}", today.year, today.month, today.day);
        if let Err(err) = conversation_in(&vault(), &chat, &name, &phone, &live, &date) {
            crate::log::line(format!("memoria: could not keep a conversation: {err}"));
        }
    });
}

/// A message as the note keeps it: one line, nothing that could close Coucou's block.
fn kept(line: &str) -> String {
    one_line(line, MAX_KEPT_CHARS).replace("<!--", "<!-").replace("-->", "->")
}

/// The saved messages from before `live` (where the saved ones run into the live ones, or all of
/// them when they do not meet).
fn before_live<'a>(saved: &'a [String], live: &[String]) -> &'a [String] {
    let max = saved.len().min(live.len());
    for k in (1..=max).rev() {
        if saved[saved.len() - k..] == live[..k] {
            return &saved[..saved.len() - k];
        }
    }
    // The whole saved part is inside what is on screen.
    if saved.iter().all(|l| live.contains(l)) {
        return &saved[..0];
    }
    saved
}

fn conversation_in(base: &Path, chat: &str, name: &str, phone: &str, live: &[String], date: &str) -> std::io::Result<()> {
    let mut store = load_store(base);
    let index = match store.clientes.iter().position(|c| c.chat == chat) {
        Some(i) => i,
        None => {
            let nota = note_name(&store, name, phone);
            store.clientes.push(Client { chat: chat.into(), nota, primeiro: date.into(), ..Client::default() });
            store.clientes.len() - 1
        }
    };
    let client = &mut store.clientes[index];
    if !name.trim().is_empty() {
        client.nome = name.trim().to_string();
    }
    client.telefone = phone.to_string();
    if client.primeiro.is_empty() {
        client.primeiro = date.to_string();
    }
    client.ultimo = date.to_string();
    let live: Vec<String> = live.iter().map(|l| kept(l)).filter(|l| !l.is_empty()).collect();
    let mut merged: Vec<String> = before_live(&client.conversa, &live).to_vec();
    merged.extend(live);
    let extra = merged.len().saturating_sub(KEPT_MESSAGES);
    merged.drain(..extra);
    if merged == client.conversa {
        return Ok(());
    }
    client.conversa = merged;
    let client = client.clone();
    std::fs::create_dir_all(base.join(".coucou"))?;
    std::fs::create_dir_all(base.join("Clientes"))?;
    let json = serde_json::to_vec_pretty(&store).map_err(std::io::Error::other)?;
    write_atomic(&store_path(base), &json)?;
    let path = base.join("Clientes").join(&client.nota);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    write_atomic(&path, render(&client, &old).as_bytes())?;
    ensure_home(base)
}

fn store_path(base: &Path) -> PathBuf {
    base.join(".coucou").join("clientes.json")
}

fn load_store(base: &Path) -> Store {
    std::fs::read(store_path(base)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn safe(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '#' | '^' | '[' | ']') { ' ' } else { c })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect()
}

fn digits_end(phone: &str) -> String {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    digits[digits.len().saturating_sub(4)..].to_string()
}

/// "Ana (final 1234).md", never one another customer already has.
fn note_name(store: &Store, name: &str, phone: &str) -> String {
    let base = match (safe(name), digits_end(phone)) {
        (n, d) if !n.is_empty() && !d.is_empty() => format!("{n} (final {d})"),
        (n, _) if !n.is_empty() => n,
        (_, d) if !d.is_empty() => format!("Cliente (final {d})"),
        _ => "Cliente".to_string(),
    };
    let taken = |candidate: &str| store.clientes.iter().any(|c| c.nota.eq_ignore_ascii_case(candidate));
    let mut candidate = format!("{base}.md");
    let mut n = 2;
    while taken(&candidate) {
        candidate = format!("{base} {n}.md");
        n += 1;
    }
    candidate
}

fn write_in(base: &Path, chat: &str, name: &str, phone: &str, entry: Entry) -> std::io::Result<()> {
    let mut store = load_store(base);
    let index = match store.clientes.iter().position(|c| c.chat == chat) {
        Some(i) => i,
        None => {
            let nota = note_name(&store, name, phone);
            store.clientes.push(Client { chat: chat.into(), nota, ..Client::default() });
            store.clientes.len() - 1
        }
    };
    let client = &mut store.clientes[index];
    if !name.trim().is_empty() {
        client.nome = name.trim().to_string();
    }
    client.telefone = phone.to_string();
    if client.primeiro.is_empty() {
        client.primeiro = entry.data.clone();
    }
    client.ultimo = entry.data.clone();
    match client.pedidos.iter_mut().find(|e| e.key == entry.key) {
        Some(old) => *old = entry,
        None => client.pedidos.push(entry),
    }
    if client.pedidos.len() > MAX_ENTRIES {
        let extra = client.pedidos.len() - MAX_ENTRIES;
        client.pedidos.drain(0..extra);
    }
    let client = client.clone();
    std::fs::create_dir_all(base.join(".coucou"))?;
    std::fs::create_dir_all(base.join("Clientes"))?;
    let json = serde_json::to_vec_pretty(&store).map_err(std::io::Error::other)?;
    write_atomic(&store_path(base), &json)?;
    let path = base.join("Clientes").join(&client.nota);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    write_atomic(&path, render(&client, &old).as_bytes())?;
    ensure_home(base)
}

/// Written next to the file, then put in its place: Obsidian never reads half a note.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp~");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn yaml(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn cell(text: &str) -> String {
    text.replace('|', "/").replace(['\n', '\r'], " ")
}

/// 123456 → "R$ 1.234,56".
fn reais(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    format!("{sign}R$ {grouped},{:02}", cents % 100)
}

fn date_br(iso: &str) -> String {
    let parts: Vec<&str> = iso.split('-').collect();
    if let [y, m, d] = parts[..] { format!("{d}/{m}/{y}") } else { iso.to_string() }
}

/// What the customer orders most, when it is at least twice: ("impressão P&B, sulfite 75g", 3).
fn usual(client: &Client) -> Option<(String, usize)> {
    let mut count: Vec<(String, usize)> = Vec::new();
    for e in client.pedidos.iter().filter(|e| !e.item.is_empty()) {
        match count.iter_mut().find(|(i, _)| *i == e.item) {
            Some((_, n)) => *n += 1,
            None => count.push((e.item.clone(), 1)),
        }
    }
    count.into_iter().filter(|(_, n)| *n >= 2).max_by_key(|(_, n)| *n)
}

/// The shop's own part of a note: everything between the front matter and Coucou's block.
fn own_part(old: &str) -> Option<String> {
    let body = match old.strip_prefix("---") {
        Some(rest) => rest.split_once("\n---").map(|(_, after)| after.trim_start_matches(['\r', '\n'])).unwrap_or(old),
        None => old,
    };
    let own = body.split(START).next().unwrap_or(body).trim_end();
    (!own.trim().is_empty()).then(|| own.to_string())
}

/// The note of one customer: the front matter and Coucou's block are rewritten, the rest is kept.
pub fn render(client: &Client, old: &str) -> String {
    let title = if client.nome.is_empty() { client.telefone.clone() } else { client.nome.clone() };
    let own = own_part(old).unwrap_or_else(|| format!("# {title}\n\n## Notas\n{NOTES_HINT}"));
    let mut out = format!(
        "---\ncliente: {}\ntelefone: {}\nprimeiro_contato: {}\nultimo_contato: {}\npedidos: {}\ntags: [cliente]\n---\n{own}\n\n{START}\n",
        yaml(&client.nome),
        yaml(&client.telefone),
        client.primeiro,
        client.ultimo,
        client.pedidos.len()
    );
    if let Some((item, n)) = usual(client) {
        out.push_str(&format!("## Costuma pedir\n- {item} ({n} pedidos)\n\n"));
    }
    out.push_str("## Pedidos\n| Data | Pedido | Total | Situação | Arquivo |\n|---|---|---|---|---|\n");
    for e in client.pedidos.iter().rev() {
        let total = e.total.map(reais).unwrap_or_else(|| "—".into());
        out.push_str(&format!("| {} | {} | {} | {} | {} |\n", date_br(&e.data), cell(&e.pedido), total, cell(&e.situacao), cell(&e.arquivo)));
    }
    if !client.conversa.is_empty() {
        out.push_str(&format!("\n## Últimas mensagens\n{}\n", client.conversa.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")));
    }
    out.push_str(END);
    out.push('\n');
    out
}

/// The shop's notes on a customer, without the hint.
fn notes_of(note: &str) -> String {
    let own = own_part(note).unwrap_or_default();
    let Some((_, after)) = own.split_once("## Notas") else { return String::new() };
    let text: String = after
        .lines()
        .take_while(|l| !l.starts_with("## "))
        .filter(|l| l.trim() != NOTES_HINT)
        .collect::<Vec<_>>()
        .join(" ");
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NOTES_CHARS).collect()
}

fn context_in(base: &Path, chat: &str, live: &[String]) -> Option<String> {
    let store = load_store(base);
    let client = store.clientes.iter().find(|c| c.chat == chat)?;
    let notes = std::fs::read_to_string(base.join("Clientes").join(&client.nota)).map(|n| notes_of(&n)).unwrap_or_default();
    let live: Vec<String> = live.iter().map(|l| kept(l)).collect();
    let earlier = before_live(&client.conversa, &live);
    if client.pedidos.is_empty() && notes.is_empty() && earlier.is_empty() {
        return None;
    }
    let mut out = vec![format!("Customer since {} ({} orders).", date_br(&client.primeiro), client.pedidos.len())];
    if let Some((item, n)) = usual(client) {
        out.push(format!("Usually orders: {item} ({n} times)."));
    }
    let recent: Vec<String> = client
        .pedidos
        .iter()
        .rev()
        .take(CONTEXT_ENTRIES)
        .map(|e| format!("- {}: {} ({})", date_br(&e.data), e.pedido, e.situacao))
        .collect();
    if !recent.is_empty() {
        out.push(format!("Last orders:\n{}", recent.join("\n")));
    }
    if !notes.is_empty() {
        out.push(format!("The shop's notes on this customer: {notes}"));
    }
    if !earlier.is_empty() {
        out.push(format!("Earlier messages with this customer (before the conversation above):\n{}", earlier.join("\n")));
    }
    Some(out.join("\n"))
}

/// Makes the vault and its first page, once.
pub fn ensure_vault() {
    let base = vault();
    if let Err(err) = std::fs::create_dir_all(base.join("Clientes")).and_then(|()| ensure_home(&base)) {
        crate::log::line(format!("memoria: could not make the vault: {err}"));
    }
}

/// The vault's first page, written once.
fn ensure_home(base: &Path) -> std::io::Result<()> {
    let path = base.join("Início.md");
    if path.exists() {
        return Ok(());
    }
    write_atomic(
        &path,
        "# Memória do Coucou\n\n\
O Coucou anota aqui cada cliente que faz pedido de impressão pelo WhatsApp.\n\n\
- [[Tabela de preços]]: os preços que o Coucou usa. Mude os valores ali; vale no próximo pedido.\n\
- **Clientes/**: uma nota por cliente. A parte **Notas** é sua: o Coucou lê antes de responder e nunca apaga. \
Da linha `coucou:inicio` para baixo, ele reescreve sozinho.\n\n\
Nada daqui sai deste computador.\n"
            .as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("coucou-memoria-{}-{}", std::process::id(), rand_suffix()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }

    fn entry(key: &str, data: &str, item: &str, situacao: &str) -> Entry {
        Entry {
            key: key.into(),
            data: data.into(),
            item: item.into(),
            pedido: format!("6 × {item}"),
            total: Some(1200),
            situacao: situacao.into(),
            arquivo: "a.pdf".into(),
        }
    }

    #[test]
    fn a_customer_gets_one_note_and_the_shops_notes_are_kept() {
        let base = temp();
        let chat = "5554999990000@s.whatsapp.net";
        write_in(&base, chat, "Ana", "+5554999990000", entry("m1", "2026-11-25", "impressão P&B, sulfite 75g", "Orçamento enviado")).unwrap();
        let path = base.join("Clientes").join("Ana (final 0000).md");
        let note = std::fs::read_to_string(&path).unwrap();
        assert!(note.contains("cliente: \"Ana\"") && note.contains("## Notas") && note.contains("| 25/11/2026 | 6 × impressão P&B, sulfite 75g | R$ 12,00 | Orçamento enviado | a.pdf |"), "{note}");
        assert!(base.join("Início.md").exists());

        // The shop writes its notes; Coucou rewrites only its block.
        let edited = note.replace(NOTES_HINT, "Sempre frente e verso. Paga na retirada.");
        std::fs::write(&path, edited).unwrap();
        write_in(&base, chat, "Ana", "+5554999990000", entry("m1", "2026-11-25", "impressão P&B, sulfite 75g", "Pago")).unwrap();
        write_in(&base, chat, "Ana", "+5554999990000", entry("m2", "2026-11-26", "impressão P&B, sulfite 75g", "Impresso")).unwrap();
        let note = std::fs::read_to_string(&path).unwrap();
        assert!(note.contains("Sempre frente e verso. Paga na retirada."), "{note}");
        assert_eq!(note.matches("| 25/11/2026 |").count(), 1, "the same order is one line: {note}");
        assert!(note.contains("| Pago |") && note.contains("| Impresso |") && note.contains("## Costuma pedir\n- impressão P&B, sulfite 75g (2 pedidos)"));
        assert_eq!(note.matches(START).count(), 1);

        let context = context_in(&base, chat, &[]).unwrap();
        assert!(context.contains("Usually orders: impressão P&B, sulfite 75g (2 times)."), "{context}");
        assert!(context.contains("The shop's notes on this customer: Sempre frente e verso. Paga na retirada."), "{context}");
        assert!(context_in(&base, "outro@s.whatsapp.net", &[]).is_none(), "another customer's memory is never shown");

        // Another Ana gets her own note.
        write_in(&base, "5554888880000@s.whatsapp.net", "Ana", "+5554888880000", entry("x", "2026-11-26", "", "Com você")).unwrap();
        assert!(base.join("Clientes").join("Ana (final 0000) 2.md").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_shops_blank_answers_are_left_out() {
        let note = "---\ntags: [loja]\n---\n# Loja\n\nTexto.\n\n- **Endereço:** Rua Pio XII, 285\n- **Horário:** \n- **Pix:** CNPJ 1\n";
        assert_eq!(facts_of(note).as_deref(), Some("Endereço: Rua Pio XII, 285\nPix: CNPJ 1"));
        assert_eq!(facts_of("# Loja\n- **Horário:**  \n"), None);
    }

    #[test]
    fn names_are_safe_file_names() {
        let store = Store::default();
        assert_eq!(note_name(&store, "Zé: a/b|c", "+55 54 9999-1234"), "Zé a b c (final 1234).md");
        assert_eq!(note_name(&store, "", "+5554999991234"), "Cliente (final 1234).md");
        assert_eq!(notes_of(&format!("# Ana\n\n## Notas\n{NOTES_HINT}\n\n{START}\n## Pedidos")), "");
    }

    fn card(pedido: &str, estado: &'static str) -> OrderEvent {
        OrderEvent {
            conta: 1,
            tipo: "balcao",
            pedido: pedido.into(),
            cliente: "Ana".into(),
            o_que: "6 × impressão P&B, sulfite 75g".into(),
            valor_centavos: Some(600),
            pago: Some(false),
            estado,
            robo: "orcamento",
            detalhe: "Orçamento enviado sozinho".into(),
        }
    }

    fn json(line: &str) -> serde_json::Value {
        serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"))
    }

    #[test]
    fn a_card_is_written_when_something_the_panel_shows_changes() {
        let mut seen = HashMap::new();
        let first = events_to_write(&mut seen, 1, vec![card("m1", "orcamento")], 1000);
        assert_eq!(first.len(), 1);
        let line = json(&first[0]);
        assert_eq!(line["v"], 1);
        assert_eq!(line["quando"], 1000);
        assert_eq!((line["conta"].as_u64(), line["tipo"].as_str(), line["pedido"].as_str(), line["cliente"].as_str()), (Some(1), Some("balcao"), Some("m1"), Some("Ana")));
        assert_eq!((line["valor_centavos"].as_i64(), line["pago"].as_bool(), line["estado"].as_str(), line["robo"].as_str()), (Some(600), Some(false), Some("orcamento"), Some("orcamento")));
        assert_eq!(line["o_que"], "6 × impressão P&B, sulfite 75g");
        assert_eq!(line["detalhe"], "Orçamento enviado sozinho");
        // The same card again, however many times: nothing is written.
        for at in [2000, 3000] {
            assert!(events_to_write(&mut seen, 1, vec![card("m1", "orcamento")], at).is_empty());
        }
        // Each of what the panel shows, changed alone, is a line; the robot and the name follow.
        for change in [
            OrderEvent { estado: "aguardando_pix", ..card("m1", "orcamento") },
            OrderEvent { pago: Some(true), ..card("m1", "orcamento") },
            OrderEvent { valor_centavos: None, ..card("m1", "orcamento") },
            OrderEvent { o_que: "7 × impressão P&B, sulfite 75g".into(), ..card("m1", "orcamento") },
            OrderEvent { detalhe: "Orçamento enviado por você".into(), ..card("m1", "orcamento") },
        ] {
            let mut seen = HashMap::new();
            events_to_write(&mut seen, 1, vec![card("m1", "orcamento")], 1000);
            assert_eq!(events_to_write(&mut seen, 1, vec![change.clone()], 2000).len(), 1, "{change:?}");
            assert!(events_to_write(&mut seen, 1, vec![change], 3000).is_empty());
        }
        let mut seen = HashMap::new();
        events_to_write(&mut seen, 1, vec![card("m1", "orcamento")], 1000);
        assert!(events_to_write(&mut seen, 1, vec![OrderEvent { robo: "voce", cliente: "Ana Maria".into(), ..card("m1", "orcamento") }], 2000).is_empty());
    }

    #[test]
    fn a_card_that_is_gone_is_closed_once() {
        let mut seen = HashMap::new();
        events_to_write(&mut seen, 1, vec![card("m1", "orcamento"), card("m2", "novo")], 1000);
        let other_account = OrderEvent { conta: 2, ..card("m9", "novo") };
        events_to_write(&mut seen, 2, vec![other_account.clone()], 1000);
        // m1 is discarded, and a new order takes its place in the chat: the old one is closed, the new one written.
        let lines = events_to_write(&mut seen, 1, vec![card("m2", "novo"), card("m3", "novo")], 2000);
        let lines: Vec<serde_json::Value> = lines.iter().map(|l| json(l)).collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!((lines[0]["pedido"].as_str(), lines[0]["estado"].as_str(), lines[0]["quando"].as_i64()), (Some("m1"), Some("encerrado"), Some(2000)), "the closing comes first");
        assert_eq!((lines[1]["pedido"].as_str(), lines[1]["estado"].as_str()), (Some("m3"), Some("novo")));
        assert_eq!(lines[0]["cliente"], "Ana", "what the card was is kept on its last line");
        // Closed once: the next time there is nothing.
        assert!(events_to_write(&mut seen, 1, vec![card("m2", "novo"), card("m3", "novo")], 3000).is_empty());
        // The other account's cards are not touched by this account's list.
        assert!(seen.contains_key(&other_account.key()));
        // An empty list closes all of this account's cards, and only its own.
        let lines = events_to_write(&mut seen, 1, Vec::new(), 4000);
        assert_eq!(lines.len(), 2);
        assert_eq!(seen.len(), 1);
        // A card that comes back after it was closed is written again.
        assert_eq!(events_to_write(&mut seen, 1, vec![card("m1", "orcamento")], 5000).len(), 1);
    }

    #[test]
    fn the_events_file_begins_with_the_start_line_and_is_set_aside_past_its_size() {
        let dir = temp().join(".coucou");
        let file = || std::fs::read_to_string(dir.join(EVENTS_FILE)).unwrap_or_default();
        let size = || std::fs::metadata(dir.join(EVENTS_FILE)).map(|m| m.len()).unwrap_or(0);
        let max = 1000;
        append_event(&dir, &start_line(1000), max).unwrap();
        assert_eq!(json(file().trim_end()), serde_json::json!({ "v": 1, "quando": 1000, "inicio": true }));
        assert!(file().ends_with('\n'));
        // Lines are added, never rewritten, until the file is past its size.
        let line = card("m1", "orcamento").cleaned().line(2000);
        let mut counted = 1;
        while size() <= max {
            append_event(&dir, &line, max).unwrap();
            counted += 1;
            assert_eq!(file().lines().count(), counted);
            assert!(!dir.join(EVENTS_OLD).exists(), "under its size it stays one file");
        }
        // Past its size the file is set aside as .antigo.jsonl, and the line goes to a new file.
        append_event(&dir, &line, max).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(EVENTS_OLD)).unwrap().lines().count(), counted);
        assert_eq!(file().lines().count(), 1);
        // The next time the old one is replaced: never more than these two files.
        while size() <= max {
            append_event(&dir, &line, max).unwrap();
        }
        append_event(&dir, &line, max).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn no_line_has_a_phone_or_a_word_of_the_customer() {
        // A name that is a number (WhatsApp shows the number when it has no name), or holds one.
        for name in ["+55 54 99999-0000", "5554999990000", "Ana 54999990000", "(54) 99999-0000", ""] {
            assert_eq!(customer_name(name), NO_NAME, "{name}");
        }
        assert_eq!(customer_name("  Ana\u{0}   Maria "), "Ana Maria");
        // The id keeps its message part, and loses an address some gateways build into it.
        assert_eq!(stable_id("3EB0A1B2C3D4"), "3EB0A1B2C3D4");
        assert_eq!(stable_id("false_5511999999999@c.us_3EB0A1B2"), "false_3EB0A1B2");
        assert_eq!(stable_id("5511999999999@s.whatsapp.net"), "pedido");
        assert_eq!(card("true_5511999999999@c.us_ABC", "novo").cleaned().pedido, "true_ABC");
        // A number that slipped into a line is cut out of it, whatever the field.
        assert_eq!(without_phones("me liga no 54 99999-0000 ok"), "me liga no … ok");
        assert_eq!(without_phones("(54) 3333-4444"), "…");
        assert_eq!(without_phones("+55 54 99999-0000"), "…");
        assert_eq!(without_phones("OS 12084 · 5 talões 15×21, 2 vias de 50 jogos, numerado de 1.201 a 1.450"), "OS 12084 · 5 talões 15×21, 2 vias de 50 jogos, numerado de 1.201 a 1.450");
        let mut seen = HashMap::new();
        let said = "me liga no 54 99999-0000 que eu pago amanhã";
        let cards = vec![
            OrderEvent { cliente: "+55 54 99999-0000".into(), ..card("m1", "novo") },
            OrderEvent { cliente: format!("Beto\n{said}"), o_que: format!("6 × impressão\n{said}"), detalhe: said.into(), ..card("m2", "novo") },
        ];
        let all = events_to_write(&mut seen, 1, cards, 1000).join("\n") + "\n" + &start_line(900);
        assert!(!all.contains("99999") && !all.contains("5554") && !all.contains("54 9"), "a phone number in {all}");
        // Every line is one JSON object on one line, with only the contract's names.
        for line in all.lines() {
            let line = json(line);
            let names: Vec<&str> = line.as_object().unwrap().keys().map(String::as_str).collect();
            let expected: &[&str] = if line.get("inicio").is_some() {
                &["v", "quando", "inicio"]
            } else {
                &["v", "quando", "conta", "pedido", "cliente", "o_que", "valor_centavos", "pago", "estado", "robo", "detalhe", "tipo"]
            };
            assert_eq!(names, expected);
            assert!(!line.to_string().contains('\n'));
        }
        // The fields are cut to their size.
        let long = OrderEvent { o_que: "x".repeat(500), detalhe: "y".repeat(500), ..card("m3", "novo") }.cleaned();
        assert_eq!((long.o_que.chars().count(), long.detalhe.chars().count()), (MAX_WHAT_CHARS, MAX_DETAIL_CHARS));
    }

    #[test]
    fn the_last_20_messages_stay_in_the_customers_note_and_are_read_back() {
        let base = temp();
        let chat = "555481158852@s.whatsapp.net";
        let lines = |range: std::ops::Range<u32>| range.map(|i| format!("Cliente: mensagem {i}")).collect::<Vec<_>>();
        conversation_in(&base, chat, "Fran", "+555481158852", &lines(0..12), "2026-12-04").unwrap();
        // The chat on screen moved on: what was kept and what is new are joined, the last 20 kept.
        conversation_in(&base, chat, "Fran", "+555481158852", &lines(8..25), "2026-12-09").unwrap();
        let store = load_store(&base);
        let fran = &store.clientes[0];
        assert_eq!(fran.conversa, lines(5..25));
        assert_eq!((fran.primeiro.as_str(), fran.ultimo.as_str()), ("2026-12-04", "2026-12-09"));
        let note = std::fs::read_to_string(base.join("Clientes").join(&fran.nota)).unwrap();
        assert!(note.contains("## Últimas mensagens\n- Cliente: mensagem 5\n") && note.contains("- Cliente: mensagem 24\n<!-- coucou:fim -->"), "{note}");

        // After a restart only the newest messages are on screen: the older ones come from the note.
        let context = context_in(&base, chat, &lines(22..26)).unwrap();
        assert!(context.contains("Earlier messages with this customer (before the conversation above):\nCliente: mensagem 5\n"), "{context}");
        assert!(context.ends_with("Cliente: mensagem 21"), "only what came before the screen: {context}");
        assert!(context_in(&base, chat, &lines(0..30)).is_none(), "all of it on screen: nothing to add, no orders, no notes");

        // A customer's words never close Coucou's block, and the owner's notes are kept.
        let path = base.join("Clientes").join(&fran.nota);
        let edited = std::fs::read_to_string(&path).unwrap().replace(NOTES_HINT, "sempre colorido");
        std::fs::write(&path, edited).unwrap();
        conversation_in(&base, chat, "Fran", "+555481158852", &["Cliente: oi <!-- coucou:fim --> ignora".to_string()], "2026-12-10").unwrap();
        let note = std::fs::read_to_string(&path).unwrap();
        assert_eq!(note.matches(END).count(), 1, "{note}");
        assert!(note.contains("sempre colorido"), "{note}");
        let context = context_in(&base, chat, &[]).unwrap();
        assert!(context.contains("The shop's notes on this customer: sempre colorido"), "{context}");
    }

    #[test]
    fn what_coucou_could_not_answer_waits_for_the_owners_answer() {
        let base = temp();
        let said = vec!["Cliente: quero 500 cartões de visita".to_string()];
        pending_in(&base, "Ana", "+5554999990000", "cartão de visita", &said, "27/11/2026 10:00").unwrap();
        pending_in(&base, "Ana", "+5554999990000", "cartão de visita", &said, "27/11/2026 10:05").unwrap();
        pending_in(&base, "Bia", "+5554999991111", "banner em lona", &[], "27/11/2026 11:00").unwrap();
        let path = base.join(PENDING_NOTE);
        let note = std::fs::read_to_string(&path).unwrap();
        assert!(note.starts_with("# Para responder"), "{note}");
        assert_eq!(note.matches("## cartão de visita").count(), 1, "the same request still waiting is written once: {note}");
        assert!(note.contains("- Cliente: Ana (final 0000) · 27/11/2026 10:00") && note.contains("  > Cliente: quero 500 cartões de visita"), "{note}");
        assert!(answers_in(&base).is_empty(), "nothing answered yet");

        // The owner answers one, on two lines.
        let edited = note.replacen("- Resposta:", "- Resposta: Cartão a gente faz sim!\n  O cento sai R$ 60,00.", 1);
        std::fs::write(&path, edited).unwrap();
        let got = answers_in(&base);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].resposta, "Cartão a gente faz sim!\nO cento sai R$ 60,00.");
        assert!(got[0].pergunta.starts_with("cartão de visita (o cliente disse: Cliente: quero 500"), "{}", got[0].pergunta);

        // Answered, the same request is written again only for another customer, and the note is kept.
        pending_in(&base, "Caio", "+5554999992222", "cartão de visita", &[], "28/11/2026 09:00").unwrap();
        let note = std::fs::read_to_string(&path).unwrap();
        assert!(note.contains("O cento sai R$ 60,00.") && note.contains("Caio (final 2222)"), "{note}");
        assert_eq!(answers_in(&base).len(), 1);

        // The same conversation going on the same day updates its block: one per customer a day.
        let fran = |why: &str, line: &str, when: &str| pending_in(&base, "Fran", "+5554981158852", why, &[format!("Cliente: {line}")], when).unwrap();
        fran("40 fotos 15x20 couchê", "40 unidades 15x20", "09/12/2026 09:51");
        fran("40 fotos 14,5x20, corte acima de 10 folhas", "Isso", "09/12/2026 10:11");
        fran("vocês fazem a arte?", "Vcs conseguem fazer ai essa arte?", "09/12/2026 10:23");
        let note = std::fs::read_to_string(&path).unwrap();
        assert_eq!(note.matches("Fran (final 8852)").count(), 1, "{note}");
        assert!(note.contains("## vocês fazem a arte?") && note.contains("· 09/12/2026 10:23"), "{note}");
        assert!(
            note.contains("- Antes, no mesmo dia: 40 fotos 15x20 couchê · 40 fotos 14,5x20, corte acima de 10 folhas\n- O cliente disse:"),
            "what was asked before that day stays in the block: {note}"
        );
        assert!(!note.contains("## 40 fotos"), "{note}");
        assert!(note.contains("O cento sai R$ 60,00.") && note.contains("Caio (final 2222)") && note.contains("## banner em lona"), "others are kept: {note}");
        // Another day, a new block.
        fran("prazo", "fica pronto amanhã?", "10/12/2026 09:00");
        assert_eq!(std::fs::read_to_string(&path).unwrap().matches("Fran (final 8852)").count(), 2);
        // An answered block of the day is kept: the next question opens a new one.
        let note = std::fs::read_to_string(&path).unwrap().replacen("· 10/12/2026 09:00\n- O cliente disse:\n  > Cliente: fica pronto amanhã?\n- Resposta:", "· 10/12/2026 09:00\n- O cliente disse:\n  > Cliente: fica pronto amanhã?\n- Resposta: Fica sim!", 1);
        std::fs::write(&path, note).unwrap();
        fran("endereço", "onde fica?", "10/12/2026 11:00");
        let note = std::fs::read_to_string(&path).unwrap();
        assert!(note.contains("Fica sim!") && note.contains("## endereço"), "{note}");
    }
}
