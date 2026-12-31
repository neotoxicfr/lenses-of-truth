//! Lenses of Truth: watches the saves of the Zelda: Ocarina of Time remake (game run by Longshot) and shows live the progress of the most recent one.
//!
//! Read only by default: the tool reads the `progress.sav` files (`save` and `save-work` folders of %APPDATA%\Longshot
//! on Windows, of the launcher's profiles, of ~/.local/share/longshot/profiles on Linux, or of the folder chosen in the
//! settings) and writes nothing but its own settings file; with the edit setting on, a line ticked writes the save too
//! (`completer`, `Suivi::cocher`), game closed, after a copy.
//! What to do, and the save entry that tells whether it is done, comes from `catalogue.tsv`, written by the extraction tool
//! (outside this repository) from the game: names, facts and the ids that tell where to look in the save.
//!
//! This module reads the catalogue and the saves and follows the most recent one; two ways to show it: `lenses-of-truth` (a window)
//! and `lenses-of-truth-console` (text in the terminal).

pub mod maj;
pub mod rangement;
pub mod reseau;

use std::collections::{HashMap, HashSet};
use std::fs;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAGIC: u32 = 0x0102_0304;
const CLES_HASH: u32 = 0xA3DB_7114; // the Bool64bitKey section entry that gives where the 64-bit keys start
const SECTION_CLES: u32 = 32; // Bool64bitKey, last of the file's 33 sections

#[derive(PartialEq)]
pub enum Test {
    Bool(u32, u32),            // hash, default value: done when true
    Enum(u32, u32, u32),       // hash, default, final value: done at the last step
    Min(u32, u32, u32), // hash, default, threshold: at least that many (Gold Skulltula tokens, rupees)
    Parmi(u32, u32, Vec<u32>), // hash, default, values: a quest at one of these steps or later (a mask sold)
    Compte(usize, Vec<u32>), // N, flags: at least N of them set (the Nth of things the game does not tell apart)
    Gs(u64),                 // Gold Skulltula: its key, or the key + 2
    Cle(u64),
    Pas(Box<Test>), // « pas TEST » : le jeu demande parfois qu'une chose ne soit pas encore faite
    Ou(Vec<Test>), // « A/B » : le même objet suivi par deux cases (vu depuis deux cartes), l'une suffit
    Jamais,
}

pub struct Element {
    pub chapitre: usize,
    pub lieu: String,
    pub libelle: String,
    pub note: String,
    /// The same in English (catalogue columns 7 and 8; empty: the French is used)
    pub libelle_en: String,
    pub note_en: String,
    /// The game area where it happens (column 9; empty: the location). Story, side quests and trades are filed there in area mode.
    pub zone: String,
    /// The kind of item (column 10, a key of `GENRES`): an area is shown grouped by kind.
    pub genre: String,
    pub test: Test,
    /// What the game writes when it is done (column 11, see `completer`); empty: unknown, the line cannot be ticked.
    pub effets: String,
    /// What it gives, as a key of `rangement::RECOMPENSES` (column 12; empty: « other »).
    pub recompense: String,
    /// A chest's name by its place, French and English (columns 13 and 14), when its own says what it holds.
    pub endroit: [String; 2],
    /// What you need to do it: paths (one is enough), each a list of requirements
    /// (all needed), each a choice of tests. Empty: nothing to check.
    pub requis: Vec<Vec<Vec<Test>>>,
}

pub struct Catalogue {
    pub chapitres: Vec<String>,
    pub chapitres_en: Vec<String>,
    pub lieux: HashMap<String, String>,
    pub lieux_en: HashMap<String, String>,
    pub stats: HashMap<String, u32>,
    pub elements: Vec<Element>,
}

/// The kinds of items, in the order an area shows them: (key, French, English).
pub const GENRES: &[(&str, &str, &str)] = &[
    ("histoire", "Histoire", "Story"),
    ("quete", "Quêtes annexes", "Side quests"),
    ("jeu", "Mini-jeux", "Minigames"),
    ("echange", "Échanges", "Trades"),
    ("coffre", "Coffres", "Chests"),
    ("boss", "Boss", "Bosses"),
    ("coeur", "Fragments de cœur", "Pieces of Heart"),
    ("fee", "Grandes fées", "Great Fairies"),
    ("haricot", "Haricots magiques", "Magic beans"),
    ("spectre", "Gros Spectres", "Big Poes"),
    ("skulltula", "Skulltulas d'or", "Gold Skulltulas"),
];

impl Element {
    /// Rank of its kind in `GENRES` (an unknown kind goes last).
    pub fn rang_genre(&self) -> usize {
        GENRES
            .iter()
            .position(|g| g.0 == self.genre)
            .unwrap_or(GENRES.len())
    }
    /// The name of its kind, in the chosen language.
    pub fn nom_genre(&self) -> &'static str {
        GENRES.get(self.rang_genre()).map_or("?", |g| t(g.1, g.2))
    }
    /// The name where nothing beside it says its kind (the list of items just done): the catalogue's names of a
    /// chest, a Piece of Heart, a Heart Container, a Great Fairy, a magic bean, a Gold Skulltula or a trade are short
    /// (the kind's heading says the rest), so the word of their kind goes before them.
    pub fn nom_complet(&self) -> String {
        let mot = match self.genre.as_str() {
            "coffre" => t("Coffre", "Chest"),
            "boss" => t("Réceptacle de cœur", "Heart Container"),
            "coeur" => t("Fragment de cœur", "Piece of Heart"),
            "fee" => t("Grande fée", "Great Fairy"),
            "haricot" => t("Haricot magique", "Magic bean"),
            "skulltula" => t("Skulltula d'or", "Gold Skulltula"),
            "echange" => t("Échange", "Trade"),
            _ => return self.nom().to_string(),
        };
        format!("{mot}{}{}", t(" : ", ": "), self.nom())
    }
    /// The name, in the chosen language: a chest's is its place when what chests hold is hidden.
    pub fn nom(&self) -> &str {
        self.nom_si(coffres_ouverts())
    }
    fn nom_si(&self, contenu: bool) -> &str {
        let endroit = &self.endroit[anglais() as usize];
        if !contenu && self.genre == "coffre" && !endroit.is_empty() {
            endroit
        } else if anglais() && !self.libelle_en.is_empty() {
            &self.libelle_en
        } else {
            &self.libelle
        }
    }
    /// How to get it, in the chosen language.
    pub fn texte(&self) -> &str {
        if anglais() && !self.note_en.is_empty() {
            &self.note_en
        } else {
            &self.note
        }
    }
    /// The note in its three parts, in the chosen language: reward, conditions, detail (the catalogue writes
    /// « reward║conditions║detail »; a note without ║ is all detail). Each may be empty; a chest's reward is when what
    /// chests hold is hidden.
    pub fn parties(&self) -> [&str; 3] {
        self.parties_si(coffres_ouverts())
    }
    fn parties_si(&self, contenu: bool) -> [&str; 3] {
        let mut p = self.texte().splitn(3, '║');
        match (p.next(), p.next(), p.next()) {
            (Some(_), Some(c), Some(d)) if !contenu && self.genre == "coffre" => ["", c, d],
            (Some(r), Some(c), Some(d)) => [r, c, d],
            (Some(d), _, _) => ["", "", d],
            _ => ["", "", ""],
        }
    }
}

impl Catalogue {
    /// A chapter title, in the chosen language.
    pub fn chapitre(&self, i: usize) -> &str {
        let en = self
            .chapitres_en
            .get(i)
            .filter(|s| anglais() && !s.is_empty());
        en.or(self.chapitres.get(i)).map_or("?", |s| s.as_str())
    }
    /// A location name (catalogue key), in the chosen language.
    pub fn nom_lieu<'a>(&'a self, cle: &'a str) -> &'a str {
        match cle {
            "Story" => t("Histoire", "Story"),
            "SideQuests" => t("Quêtes annexes", "Side quests"),
            _ => {
                let en = self
                    .lieux_en
                    .get(cle)
                    .filter(|s| anglais() && !s.is_empty());
                en.or(self.lieux.get(cle)).map_or(cle, |s| s.as_str())
            }
        }
    }
}

/// The interface language: French (default) or English.
static ANGLAIS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn anglais() -> bool {
    ANGLAIS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Do chests say what they hold in the original game? Yes unless the « coffres=non » setting hides it (Progress's Show
/// what chests hold): not to know in advance, nor read the wrong thing with a randomizer.
static COFFRES_OUVERTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn coffres_ouverts() -> bool {
    COFFRES_OUVERTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Applies the « coffres » setting.
pub fn appliquer_coffres() {
    let oui = lire_reglage("coffres").as_deref() != Some("non");
    COFFRES_OUVERTS.store(oui, std::sync::atomic::Ordering::Relaxed);
}

/// The text in the chosen language.
pub fn t<'a>(fr: &'a str, en: &'a str) -> &'a str {
    if anglais() { en } else { fr }
}

/// Applies the « langue » setting: « fr », « en », or « auto » (missing): the Longshot launcher's language
/// (see `langue_auto_francaise`), else the system's (Windows, or LANG elsewhere). Returns the setting as stored.
pub fn appliquer_langue() -> String {
    let reglage = lire_reglage("langue").unwrap_or_else(|| "auto".into());
    let en = match reglage.as_str() {
        "fr" => false,
        "en" => true,
        _ => !langue_auto_francaise(),
    };
    ANGLAIS.store(en, std::sync::atomic::Ordering::Relaxed);
    reglage
}

/// « Auto »: does the Longshot launcher speak French, or failing that the system (Windows, or LANG elsewhere)?
/// The current launcher keeps its language in settings.json « uiLanguage » (null: the system's; its « language »
/// is the game's); the previous one in launcher-settings.json « language », which it leaves behind.
fn langue_auto_francaise() -> bool {
    let lanceur =
        dossier_lanceur().and_then(|d| match fs::read_to_string(d.join("settings.json")) {
            Ok(t) => champ_json(&t, "uiLanguage"),
            Err(_) => champ_json(
                &fs::read_to_string(d.join("launcher-settings.json")).ok()?,
                "language",
            ),
        });
    lanceur.map_or_else(francais_systeme, |l| l.starts_with("fr"))
}

/// The string value of a JSON text's « key » field (None when missing or not a string, null for instance).
fn champ_json(texte: &str, cle: &str) -> Option<String> {
    let apres = texte[texte.find(&format!("\"{cle}\""))? + cle.len() + 2..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    Some(apres[..apres.find('"')?].to_string())
}

#[cfg(windows)]
fn francais_systeme() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: Windows function with no argument, which returns a language id
    (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == 0x0c // LANG_FRENCH
}

#[cfg(not(windows))]
fn francais_systeme() -> bool {
    std::env::var("LANG").is_ok_and(|l| l.starts_with("fr"))
}

fn nombre<T: std::str::FromStr>(t: Option<&&str>) -> Result<T, String> {
    t.and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("nombre attendu : {:?}", t))
}

/// « H1,H2… ».
fn liste(t: Option<&&str>) -> Result<Vec<u32>, String> {
    t.unwrap_or(&"")
        .split(',')
        .map(|v| nombre(Some(&v)))
        .collect()
}

/// « bool H D », « enum H D END », « min H D N », « parmi H D V… », « count N H1,H2… », « gs ID », « cle ID » (anything else: never done).
fn lire_test(texte: &str) -> Result<Test, String> {
    // the catalogue is written in English (the Longshot launcher's); the French words of earlier ones still read
    if let Some(reste) = texte
        .strip_prefix("not ")
        .or_else(|| texte.strip_prefix("pas "))
    {
        return Ok(Test::Pas(Box::new(lire_test(reste)?)));
    }
    if texte.contains('/') {
        return Ok(Test::Ou(
            texte.split('/').map(lire_test).collect::<Result<_, _>>()?,
        ));
    }
    let t: Vec<&str> = texte.split(' ').collect();
    Ok(match t[0] {
        "bool" => Test::Bool(nombre(t.get(1))?, nombre(t.get(2))?),
        "enum" => Test::Enum(nombre(t.get(1))?, nombre(t.get(2))?, nombre(t.get(3))?),
        "min" => Test::Min(nombre(t.get(1))?, nombre(t.get(2))?, nombre(t.get(3))?),
        "count" => {
            let drapeaux = liste(t.get(2))?;
            let n = nombre(t.get(1))?;
            if n == 0 || n > drapeaux.len() {
                return Err(format!("count {n} : {} drapeaux", drapeaux.len()));
            }
            Test::Compte(n, drapeaux)
        }
        "gs" => Test::Gs(nombre(t.get(1))?),
        "key" | "cle" => Test::Cle(nombre(t.get(1))?),
        "oneof" | "parmi" => Test::Parmi(
            nombre(t.get(1))?,
            nombre(t.get(2))?,
            t.iter()
                .skip(3)
                .map(|v| nombre(Some(v)))
                .collect::<Result<_, _>>()?,
        ),
        _ => Test::Jamais,
    })
}

/// The catalogue built into the program (`catalogue.tsv` at the root of the repository, read at compile time).
pub const CATALOGUE: &str = include_str!("../catalogue.tsv");

/// Reads a catalogue; `origine` names it in error messages.
pub fn lire_catalogue(texte: &str, origine: &str) -> Result<Catalogue, String> {
    let mut c = Catalogue {
        chapitres: vec![],
        chapitres_en: vec![],
        lieux: HashMap::new(),
        lieux_en: HashMap::new(),
        stats: HashMap::new(),
        elements: vec![],
    };
    for (n, ligne) in texte.lines().enumerate() {
        let ch: Vec<&str> = ligne.split('\t').collect();
        let erreur = |e: String| format!("{} ligne {} : {}", origine, n + 1, e);
        match ch[0] {
            "" => {}
            "#chapter" | "#chapitre" => {
                c.chapitres.push(ch.get(2).unwrap_or(&"?").to_string());
                c.chapitres_en.push(ch.get(3).unwrap_or(&"").to_string());
            }
            "#place" | "#lieu" => {
                let cle = ch.get(1).unwrap_or(&"").to_string();
                c.lieux_en
                    .insert(cle.clone(), ch.get(3).unwrap_or(&"").to_string());
                c.lieux.insert(cle, ch.get(2).unwrap_or(&"").to_string());
            }
            "#stat" => {
                c.stats.insert(
                    ch.get(1).unwrap_or(&"").to_string(),
                    nombre(ch.get(2)).map_err(erreur)?,
                );
            }
            _ => {
                if ch.len() < 5 {
                    return Err(erreur("5 colonnes attendues".into()));
                }
                // 6th column: « path|path », path = « requirement;requirement », requirement = « test/test »
                let mut requis = vec![];
                for chemin in ch
                    .get(5)
                    .unwrap_or(&"")
                    .split('|')
                    .filter(|s| !s.is_empty())
                {
                    let mut exigences = vec![];
                    for exigence in chemin.split(';') {
                        exigences.push(
                            exigence
                                .split('/')
                                .map(lire_test)
                                .collect::<Result<Vec<_>, _>>()
                                .map_err(erreur)?,
                        );
                    }
                    requis.push(exigences);
                }
                // a Heart Container (a boss's) is the heart line with a reward of its own: a Piece of Heart's name says what it gives
                let boss = ch.get(9) == Some(&"heart")
                    && !ch[3].split('║').next().unwrap_or("").is_empty();
                c.elements.push(Element {
                    chapitre: nombre(ch.first()).map_err(erreur)?,
                    lieu: ch[1].into(),
                    libelle: ch[2].into(),
                    note: ch[3].into(),
                    libelle_en: ch.get(6).unwrap_or(&"").to_string(),
                    note_en: ch.get(7).unwrap_or(&"").to_string(),
                    zone: ch
                        .get(8)
                        .filter(|z| !z.is_empty())
                        .unwrap_or(&ch[1])
                        .to_string(),
                    genre: match *ch.get(9).unwrap_or(&"coffre") {
                        // the kinds in English (the launcher's catalogue), as `GENRES` keys them
                        "story" => "histoire",
                        "quest" => "quete",
                        "minigame" => "jeu",
                        "trade" => "echange",
                        "chest" => "coffre",
                        "heart" if boss => "boss",
                        "heart" => "coeur",
                        "fairy" => "fee",
                        "bean" => "haricot",
                        "poe" => "spectre",
                        autre => autre,
                    }
                    .to_string(),
                    test: lire_test(ch[4]).map_err(erreur)?,
                    effets: ch.get(10).unwrap_or(&"").to_string(),
                    recompense: ch.get(11).unwrap_or(&"").to_string(),
                    endroit: [12, 13].map(|i| ch.get(i).unwrap_or(&"").to_string()),
                    requis,
                });
            }
        }
    }
    if c.elements.is_empty() || c.chapitres.is_empty() {
        return Err(format!("{} : catalogue vide", origine));
    }
    Ok(c)
}

#[derive(Clone)]
pub struct Save {
    pub vals: HashMap<u32, u32>,
    pub cles: HashSet<u64>,
}

fn u32_a(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

/// The file: header (magic, version, data start), then (hash, value) pairs grouped in sections
/// (hash 0 = start of a section), then the list of 64-bit keys ended by 0. A file being written
/// or in another format gives None.
pub fn lire_save(d: &[u8]) -> Option<Save> {
    if u32_a(d, 0)? != MAGIC {
        return None;
    }
    let fin = u32_a(d, 8)? as usize;
    if fin > d.len() {
        return None;
    }
    let (mut vals, mut cles, mut section, mut debut_cles) =
        (HashMap::new(), HashSet::new(), u32::MAX, None);
    let mut o = 0x20;
    while o + 8 <= fin {
        let (h, v) = (u32_a(d, o)?, u32_a(d, o + 4)?);
        if h == 0 {
            section = v;
        } else if section == SECTION_CLES && h == CLES_HASH {
            debut_cles = Some(v as usize);
        } else {
            // the first pair of a hash is the one the game reads
            vals.entry(h).or_insert(v);
        }
        o += 8;
    }
    // the key list follows the table (a damaged file pointing inside it is not read) and ends with a 0 at the very end
    // of the file: a file cut before it, or whose list is still zeros, is still being written (None, read again later)
    let mut p = debut_cles.filter(|&p| p >= fin)?;
    loop {
        let fin_k = p.checked_add(8)?;
        let k = u64::from_le_bytes(d.get(p..fin_k)?.try_into().ok()?);
        p = fin_k;
        if k == 0 {
            break;
        }
        cles.insert(k);
    }
    (p == d.len()).then_some(Save { vals, cles })
}

/// The save `d` with item `e` done, as the game itself would have it: its effects (catalogue column 11, worked out from
/// the game's event flows and item table, the same as the Longshot launcher's) applied in order. Refused for an item done
/// already (there is no going back) or not feasible yet (the save would hold a state the game cannot reach). The result
/// must read back with the item done, else nothing comes out. The game keeps no checksum (FORMAT.md).
///
/// Effects, « ; » between them: `set H V`; `step H V O1,O2…` (a quest step, never backwards in the order O);
/// `from H V O…` (the following ones only if step H was before V at the start); `key K`; `stock S N CAP` (a counter
/// raised by N within CAP, or lowered for a negative N; CAP = `max:M` or `bag:H1=T1,H2=T2…[|base:B]`, the largest bag
/// held); `fill S CAP`; `piece P L M` (a Piece of Heart: four make a heart); `container L M`; `heal L M`;
/// `bottle OK1:ITEM1,… EMPTY FULL` (the first empty bottle filled; none empty: nothing filled);
/// `newbottle OK1:ITEM1,… HELD CONTENT` (one more bottle, holding CONTENT; all held already: refused);
/// `upgrade A1&A2,B1&B2…` (a bag's next size after the largest held, its flags set; the largest held: nothing);
/// `tally N H1,H2…` (flags set in order until N of them are); `need TEST` (refused unless the save meets TEST).
pub fn completer(d: &[u8], e: &Element) -> Result<Vec<u8>, String> {
    let s = lire_save(d).ok_or(t("sauvegarde illisible", "unreadable save"))?;
    if verifie(&e.test, &s) {
        return Err(t("cette ligne est déjà faite", "this line is done already").into());
    }
    if !faisable(e, &s) {
        return Err(t(
            "pas encore faisable dans cette sauvegarde",
            "not feasible yet in this save",
        )
        .into());
    }
    if e.effets.is_empty() {
        return Err(t(
            "ce que donne cette ligne n'est pas connu",
            "what this line gives is not known",
        )
        .into());
    }
    let illisible = || t("liste des clés illisible", "unreadable key list").to_string();
    // where each value sits in the table (the first pair of a hash wins, as the game reads it), and the key list
    let (fin, mut section, mut debut) = (
        (u32_a(d, 8).unwrap_or(0) as usize).min(d.len()),
        u32::MAX,
        None,
    );
    let mut place: HashMap<u32, usize> = HashMap::new();
    for o in (0x20..fin.saturating_sub(7)).step_by(8) {
        match (u32_a(d, o), u32_a(d, o + 4)) {
            (Some(0), Some(n)) => section = n,
            (Some(CLES_HASH), Some(v)) if section == SECTION_CLES => debut = Some(v as usize),
            (Some(h), Some(_)) if section != SECTION_CLES => {
                place.entry(h).or_insert(o + 4);
            }
            _ => {}
        }
    }
    // the list follows the table (a damaged file pointing inside it is refused) and ends the file: data after it would
    // move with each key added, its offsets left wrong
    let debut = debut
        .filter(|&p| p >= fin && p > 0 && p <= d.len())
        .ok_or_else(illisible)?;
    let (mut cles, mut p) = (vec![], debut);
    loop {
        let k = u64::from_le_bytes(
            d.get(p..p + 8)
                .ok_or_else(illisible)?
                .try_into()
                .map_err(|_| illisible())?,
        );
        p += 8;
        if k == 0 {
            break;
        }
        cles.push(k);
    }
    if p != d.len() {
        return Err(illisible());
    }
    let mut out = d[..debut].to_vec();
    let lire = |out: &[u8], h: u32| place.get(&h).and_then(|&o| u32_a(out, o)).unwrap_or(0);
    let poser = |out: &mut Vec<u8>, h: u32, v: u32| -> Result<(), String> {
        let o = *place.get(&h).ok_or_else(|| {
            format!(
                "{} {h}",
                t(
                    "valeur absente de la sauvegarde :",
                    "value missing from the save:"
                )
            )
        })?;
        out[o..o + 4].copy_from_slice(&v.to_le_bytes());
        Ok(())
    };
    let n = |x: Option<&&str>| -> Result<u32, String> {
        x.ok_or("?")?.parse().map_err(|_| "?".to_string())
    };
    let plafond = |out: &[u8], spec: &str| -> Result<u32, String> {
        if let Some(m) = spec.strip_prefix("max:") {
            return m.parse().map_err(|_| "?".to_string());
        }
        let spec = spec.strip_prefix("bag:").ok_or("?")?;
        let (sacs, base) = spec.split_once("|base:").unwrap_or((spec, "0"));
        let mut mieux = None;
        for b in sacs.split(',').filter(|b| !b.is_empty()) {
            let (h, taille) = b.split_once('=').ok_or("?")?;
            if lire(out, h.parse().map_err(|_| "?")?) != 0 {
                mieux = mieux.max(Some(taille.parse::<u32>().map_err(|_| "?")?));
            }
        }
        match mieux {
            Some(b) => Ok(b),
            None => base.parse().map_err(|_| "?".to_string()),
        }
    };
    let ordre = |x: Option<&&str>| -> Result<Vec<u32>, String> {
        x.ok_or("?")?
            .split(',')
            .map(|v| v.parse().map_err(|_| "?".to_string()))
            .collect()
    };
    let rang = |o: &[u32], v: u32| o.iter().position(|x| *x == v);
    let (mut actif, mut au_depart) = (true, HashMap::new());
    for op in e.effets.split(';').map(str::trim).filter(|o| !o.is_empty()) {
        let a: Vec<&str> = op.split(' ').collect();
        match a[0] {
            "from" => {
                let (h, v, o) = (n(a.get(1))?, n(a.get(2))?, ordre(a.get(3))?);
                let etait = *au_depart.entry(h).or_insert_with(|| lire(&out, h));
                actif = match (rang(&o, etait), rang(&o, v)) {
                    (Some(w), Some(c)) => w < c,
                    _ => true,
                };
            }
            "need" => {
                if !verifie(&lire_test(&a[1..].join(" "))?, &s) {
                    return Err(t(
                        "coche d'abord la ligne d'avant : celles-ci se font dans l'ordre",
                        "tick the line before this one first: these go in order",
                    )
                    .into());
                }
            }
            _ if !actif => {}
            "set" => poser(&mut out, n(a.get(1))?, n(a.get(2))?)?,
            "step" => {
                let (h, v, o) = (n(a.get(1))?, n(a.get(2))?, ordre(a.get(3))?);
                let avance = match (rang(&o, lire(&out, h)), rang(&o, v)) {
                    (Some(w), Some(c)) => w < c,
                    _ => true,
                };
                if avance {
                    poser(&mut out, h, v)?;
                }
            }
            "key" => {
                let k: u64 = a.get(1).ok_or("?")?.parse().map_err(|_| "?")?;
                if !cles.contains(&k) {
                    cles.push(k);
                }
            }
            "stock" => {
                let h = n(a.get(1))?;
                let par: i64 = a.get(2).ok_or("?")?.parse().map_err(|_| "?")?;
                let maintenant = i64::from(lire(&out, h));
                let haut = i64::from(plafond(&out, a.get(3).copied().unwrap_or("max:0"))?);
                let v = if par > 0 {
                    (maintenant + par).min(haut.max(maintenant))
                } else {
                    (maintenant + par).max(0)
                };
                poser(&mut out, h, v as u32)?;
            }
            "fill" => {
                let v = plafond(&out, a.get(2).copied().unwrap_or("max:0"))?;
                poser(&mut out, n(a.get(1))?, v)?;
            }
            "piece" => {
                let (q, l, m) = (n(a.get(1))?, n(a.get(2))?, n(a.get(3))?);
                if lire(&out, q).saturating_add(1) >= 4 {
                    let max = lire(&out, m).saturating_add(4);
                    poser(&mut out, q, 0)?;
                    poser(&mut out, m, max)?;
                    poser(&mut out, l, max)?;
                } else {
                    let v = lire(&out, q).saturating_add(1);
                    poser(&mut out, q, v)?;
                }
            }
            "container" => {
                let (l, m) = (n(a.get(1))?, n(a.get(2))?);
                let max = lire(&out, m).saturating_add(4);
                poser(&mut out, m, max)?;
                poser(&mut out, l, max)?;
            }
            "heal" => {
                let max = lire(&out, n(a.get(2))?);
                poser(&mut out, n(a.get(1))?, max)?;
            }
            "bottle" => {
                let (vide, plein) = (n(a.get(2))?, n(a.get(3))?);
                // no empty bottle: nothing filled, the rest still done (a Big Poe is sold, its bottle empties again)
                for paire in a.get(1).ok_or("?")?.split(',') {
                    let (ok, it) = paire.split_once(':').ok_or("?")?;
                    let (ok, it): (u32, u32) =
                        (ok.parse().map_err(|_| "?")?, it.parse().map_err(|_| "?")?);
                    if lire(&out, ok) != 0 && lire(&out, it) == vide {
                        poser(&mut out, it, plein)?;
                        break;
                    }
                }
            }
            "newbottle" => {
                let (nombre_tenu, contenu) = (n(a.get(2))?, n(a.get(3))?);
                let mut libre = None;
                for paire in a.get(1).ok_or("?")?.split(',') {
                    let (ok, it) = paire.split_once(':').ok_or("?")?;
                    let (ok, it): (u32, u32) =
                        (ok.parse().map_err(|_| "?")?, it.parse().map_err(|_| "?")?);
                    if lire(&out, ok) == 0 {
                        libre = Some((ok, it));
                        break;
                    }
                }
                let (ok, it) = libre.ok_or(t(
                    "toutes les bouteilles sont déjà là",
                    "every bottle is held already",
                ))?;
                poser(&mut out, ok, 1)?;
                poser(&mut out, it, contenu)?;
                let v = lire(&out, nombre_tenu).saturating_add(1);
                poser(&mut out, nombre_tenu, v)?;
            }
            "upgrade" => {
                let tailles = a
                    .get(1)
                    .ok_or("?")?
                    .split(',')
                    .map(|x| liste(Some(&x.replace('&', ",").as_str())))
                    .collect::<Result<Vec<_>, _>>()?;
                let suivante = tailles
                    .iter()
                    .rposition(|x| lire(&out, x[0]) != 0)
                    .map_or(0, |i| i + 1);
                for &h in tailles.get(suivante).into_iter().flatten() {
                    poser(&mut out, h, 1)?;
                }
            }
            "tally" => {
                let (voulus, drapeaux) = (n(a.get(1))? as usize, liste(a.get(2))?);
                let mis = drapeaux.iter().filter(|h| lire(&out, **h) != 0).count();
                let libres: Vec<u32> = drapeaux
                    .into_iter()
                    .filter(|h| lire(&out, *h) == 0)
                    .take(voulus.saturating_sub(mis))
                    .collect();
                for h in libres {
                    poser(&mut out, h, 1)?;
                }
            }
            autre => {
                return Err(format!(
                    "{} {autre}",
                    t("effet inconnu :", "unknown effect:")
                ));
            }
        }
    }
    // triée, comme le jeu l'écrit : une clé hors ordre est ignorée au chargement et perdue à la sauvegarde suivante
    cles.sort_unstable();
    for c in cles.iter().chain([&0]) {
        out.extend(c.to_le_bytes());
    }
    match lire_save(&out) {
        Some(s) if verifie(&e.test, &s) => Ok(out),
        _ => Err(t(
            "la modification ne se relit pas",
            "the change does not read back",
        )
        .into()),
    }
}

/// Writes `d` as a new file `NOM-progress.sav` in `dossier`, never over an existing one (`NOM-2-progress.sav`… then).
fn copie_neuve(dossier: &Path, nom: &str, d: &[u8]) -> Result<PathBuf, String> {
    use std::io::Write;
    for n in 1..100 {
        let p = dossier.join(if n == 1 {
            format!("{nom}-progress.sav")
        } else {
            format!("{nom}-{n}-progress.sav")
        });
        match fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => return f.write_all(d).map(|_| p).map_err(|x| x.to_string()),
            Err(x) if x.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(x) => return Err(x.to_string()),
        }
    }
    Err(t(
        "trop de copies du même nom",
        "too many copies of the same name",
    )
    .into())
}

/// Is the game running? It would write its own state over a save changed now. When it cannot be told, it is taken as
/// running: a refused edit is better than one the game writes over.
pub fn jeu_ouvert() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const SANS_FENETRE: u32 = 0x0800_0000; // CREATE_NO_WINDOW: no console flashes
        std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq longshot.exe", "/NH"])
            .creation_flags(SANS_FENETRE)
            .output()
            .map_or(true, |s| {
                !s.status.success()
                    || String::from_utf8_lossy(&s.stdout)
                        .to_lowercase()
                        .contains("longshot.exe")
            })
    }
    #[cfg(not(windows))]
    {
        // the game is « Longshot.x86_64 », or « Longshot.exe » under Proton: the name before its first dot, any case
        let Ok(procs) = fs::read_dir("/proc") else {
            return true;
        };
        procs.flatten().any(|p| {
            fs::read_to_string(p.path().join("comm")).is_ok_and(|c| {
                c.trim()
                    .split('.')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("longshot"))
            })
        })
    }
}

/// A slot, whatever copy of it was read: its folder with « save-work » read as « save » (the game writes the same
/// slot to both), so two profiles or accounts with a `slot_00` each stay apart.
pub(crate) fn identite_slot(p: &Path) -> String {
    let normalise = p.to_string_lossy().replace('\\', "/");
    let mut parts: Vec<&str> = normalise.split('/').collect();
    parts.pop(); // drop progress.sav
    for part in &mut parts {
        if *part == "save-work" {
            *part = "save";
        }
    }
    parts.join("/")
}

pub fn fait(e: &Element, s: &Save) -> bool {
    verifie(&e.test, s)
}

/// Feasible now: one of the paths whose every requirement is met by the save (nothing to check: feasible).
pub fn faisable(e: &Element, s: &Save) -> bool {
    e.requis.is_empty()
        || e.requis
            .iter()
            .any(|chemin| chemin.iter().all(|ex| ex.iter().any(|t| verifie(t, s))))
}

fn verifie(t: &Test, s: &Save) -> bool {
    match t {
        Test::Bool(h, d) => *s.vals.get(h).unwrap_or(d) != 0,
        Test::Enum(h, d, f) => s.vals.get(h).unwrap_or(d) == f,
        Test::Min(h, d, n) => s.vals.get(h).unwrap_or(d) >= n,
        Test::Parmi(h, d, v) => v.contains(s.vals.get(h).unwrap_or(d)),
        Test::Compte(n, l) => {
            l.iter()
                .filter(|h| s.vals.get(h).is_some_and(|v| *v != 0))
                .count()
                >= *n
        }
        Test::Gs(k) => s.cles.contains(k) || s.cles.contains(&(k + 2)),
        Test::Cle(k) => s.cles.contains(k),
        Test::Pas(t) => !verifie(t, s),
        Test::Ou(v) => v.iter().any(|t| verifie(t, s)),
        Test::Jamais => false,
    }
}

/// The Longshot launcher's folder (the one with launcher-settings.json): the « lanceur » setting, else
/// LONGSHOT_LAUNCHER_HOME, else its default place: %LOCALAPPDATA%\LongshotLauncher on Windows,
/// $XDG_DATA_HOME/longshot/launcher (~/.local/share/longshot/launcher) on Linux. A portable launcher is not found:
/// its save folder is chosen in the settings.
pub fn dossier_lanceur() -> Option<PathBuf> {
    lire_reglage("lanceur")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LONGSHOT_LAUNCHER_HOME").map(PathBuf::from))
        // Windows: where an installed launcher keeps its data (the launcher's home::resolve), the usual case
        .or_else(|| {
            cfg!(windows)
                .then(|| std::env::var_os("LOCALAPPDATA"))
                .flatten()
                .map(|d| PathBuf::from(d).join("LongshotLauncher"))
        })
        .or_else(|| donnees_longshot().map(|d| d.join("launcher")))
}

/// Linux: the folder where Longshot and its launcher keep their data, $XDG_DATA_HOME/longshot
/// (~/.local/share/longshot). Windows: none (%APPDATA%\Longshot and LONGSHOT_LAUNCHER_HOME instead).
fn donnees_longshot() -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .map(|d| d.join("longshot"))
}

/// The folders that hold the profiles (profiles\<profile>\saves, profile.json): the launcher's own
/// « profiles » folder, and on Linux $XDG_DATA_HOME/longshot/profiles, where the launcher and the game
/// run on its own keep them.
fn dossiers_profils() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = dossier_lanceur()
        .map(|l| l.join("profiles"))
        .into_iter()
        .chain(donnees_longshot().map(|d| d.join("profiles")))
        .collect();
    out.dedup();
    out
}

/// The colour of the launcher's current profile (launcher-settings.json « currentProfile », « default » when it
/// names none, then profiles\<profile>\profile.json « color »), which the launcher gives to the frame of its pages.
pub fn couleur_profil() -> Option<[u8; 3]> {
    let profil = dossier_lanceur()
        .and_then(|l| fs::read_to_string(l.join("launcher-settings.json")).ok())
        .and_then(|t| champ_json(&t, "currentProfile"))
        .unwrap_or_else(|| "default".into());
    let couleur = dossiers_profils().iter().find_map(|d| {
        champ_json(
            &fs::read_to_string(d.join(&profil).join("profile.json")).ok()?,
            "color",
        )
    })?;
    let v = u32::from_str_radix(couleur.trim_start_matches('#'), 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// The slots' progress.sav files, in the save folder and in the one where the game works during a session:
/// those of %APPDATA%\Longshot (Windows, game run without the launcher) and those of each profile
/// (<profiles folder>\<profile>\saves, see `dossiers_profils`).
pub fn candidats() -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("Longshot"))
        .into_iter()
        .collect();
    for dossier in dossiers_profils() {
        for profil in fs::read_dir(dossier).into_iter().flatten().flatten() {
            bases.push(profil.path().join("saves"));
        }
    }
    let mut out = vec![];
    for (base, sous) in bases
        .iter()
        .flat_map(|b| ["save", "save-work"].map(|s| (b, s)))
    {
        for profil in fs::read_dir(base.join(sous))
            .into_iter()
            .flatten()
            .flatten()
        {
            for slot in fs::read_dir(profil.path()).into_iter().flatten().flatten() {
                let p = slot.path().join("progress.sav");
                if slot.file_name().to_string_lossy().starts_with("slot_") && p.is_file() {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// When the game saved this slot, as a sortable number: the date it writes in the slot's caption.sav
/// (CaptionData.Date, local time). The files' own dates cannot tell: when the game starts, the launcher copies every
/// slot into save-work, so the last one copied looked like the latest save.
pub fn date_vignette(progress: &Path) -> Option<u64> {
    use std::io::Read;
    const DATE: [u32; 6] = [
        0x9811_A3F7, // CaptionData.Date.Year
        0xDFD8_40D3, // .Month
        0xBD46_F485, // .Day
        0x23F3_D75E, // .Hour
        0x2785_3BF7, // .Minute
        0x5EE5_0BED, // .Second
    ];
    let mut d = vec![];
    fs::File::open(progress.with_file_name("caption.sav"))
        .ok()?
        .take(4096) // header and table (640 bytes); the rest is the picture
        .read_to_end(&mut d)
        .ok()?;
    if u32_a(&d, 0)? != MAGIC {
        return None;
    }
    let fin = (u32_a(&d, 8)? as usize).min(d.len());
    let mut v = [None; 6];
    for o in (0x20..fin.saturating_sub(7)).step_by(8) {
        if let Some(i) = DATE.iter().position(|&h| Some(h) == u32_a(&d, o)) {
            v[i] = u32_a(&d, o + 4);
        }
    }
    let [a, mo, j, h, mi, s] = v.map(|x| x.map(u64::from));
    Some(((((a? * 13 + mo?) * 32 + j?) * 24 + h?) * 60 + mi?) * 60 + s?)
}

pub fn date(p: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The magic meter from its maximum (PlayerStatus.MPMax): 240 at the first Great Fairy, more with double magic.
pub fn magie(max: u32) -> &'static str {
    match max {
        0 => t("pas encore", "not yet"),
        1..=240 => t("oui", "yes"),
        _ => t("double", "double"),
    }
}

pub fn il_y_a(quand: SystemTime) -> String {
    let s = SystemTime::now()
        .duration_since(quand)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let texte = match s {
        0..=59 => format!("{} {} s{}", t("il y a", ""), s, t("", " ago")),
        60..=3599 => format!("{} {} min{}", t("il y a", ""), s / 60, t("", " ago")),
        3600..=86399 => format!(
            "{} {} h {:02}{}",
            t("il y a", ""),
            s / 3600,
            s / 60 % 60,
            t("", " ago")
        ),
        _ => format!(
            "{} {} {}{}",
            t("il y a", ""),
            s / 86400,
            t("j", "d"),
            t("", " ago")
        ),
    };
    texte.trim().to_string()
}

/// « Slot 1 »: the slot as the game numbers it (slot_00 = the first one).
pub fn numero_slot(p: &Path) -> String {
    let dossier = p
        .parent()
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match dossier
        .strip_prefix("slot_")
        .and_then(|n| n.parse::<u32>().ok())
    {
        Some(n) => format!("{} {}", t("Emplacement", "Slot"), n + 1),
        None => dossier,
    }
}

/// A `date_vignette` number as « 29/11/2026 20:56 » (French) or « 2026-11-29 20:56 » (English).
pub fn texte_date(v: u64) -> String {
    let (mi, h, j) = (v / 60 % 60, v / 3600 % 24, v / 86400 % 32);
    let (mo, a) = (v / 86400 / 32 % 13, v / 86400 / 32 / 13);
    if anglais() {
        format!("{a}-{mo:02}-{j:02} {h:02}:{mi:02}")
    } else {
        format!("{j:02}/{mo:02}/{a} {h:02}:{mi:02}")
    }
}

/// « Slot 1 (current game) »: the slot (slot_00 = the first one), and the folder where the game wrote it.
pub fn nom_slot(p: &Path) -> String {
    let slot = numero_slot(p);
    let travail = p.components().any(|c| c.as_os_str() == "save-work");
    format!(
        "{} ({})",
        slot,
        if travail {
            t("partie en cours", "game in progress")
        } else {
            t("sauvegarde", "saved game")
        }
    )
}

pub fn lieu_du_jeu(p: &Path, cat: &Catalogue) -> Option<String> {
    let cap = fs::read(p.with_file_name("caption.sav")).ok()?;
    let brut = cap.get(684..748)?;
    let nom =
        String::from_utf8_lossy(&brut[..brut.iter().position(|&b| b == 0).unwrap_or(brut.len())])
            .into_owned();
    // the location key (its name shows in the chosen language, through Catalogue::nom_lieu)
    let _ = cat;
    Some(nom).filter(|n| !n.is_empty())
}

/// An item just done. No time: the save's date is when the game saved, not when the item was done.
pub struct Recent {
    pub element: usize, // rank in the catalogue: the text follows the chosen language
}

impl Recent {
    /// « Name (location) », in the chosen language.
    pub fn texte(&self, cat: &Catalogue) -> String {
        let e = &cat.elements[self.element];
        format!("{} ({})", e.nom_complet(), cat.nom_lieu(&e.lieu))
    }
}

/// The slots' progress.sav files (slot_* folders) under a folder chosen by hand, down to 4 levels below:
/// one can give a launcher profile's « saves » folder, « save », an account's folder, or the folder that holds « save » (%APPDATA%\Longshot on Windows).
pub fn progress_dans(dossier: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut a_voir = vec![(dossier.to_path_buf(), 0)];
    while let Some((d, n)) = a_voir.pop() {
        if d.file_name()
            .is_some_and(|f| f.to_string_lossy().starts_with("slot_"))
            && d.join("progress.sav").is_file()
        {
            out.push(d.join("progress.sav"));
            continue;
        }
        if n < 4 {
            a_voir.extend(
                fs::read_dir(&d)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| e.path().is_dir())
                    .map(|e| (e.path(), n + 1)),
            );
        }
    }
    out
}

/// The settings file: next to the executable if one is there (a portable copy), always so on Windows; elsewhere in
/// $XDG_CONFIG_HOME/lenses-of-truth (~/.config/lenses-of-truth), since a packaged program (/usr/bin, an AppImage)
/// sits in a folder it cannot write to.
fn fichier_reglages() -> Option<PathBuf> {
    const NOM: &str = "lenses-of-truth-reglages.txt";
    let a_cote = std::env::current_exe().ok()?.with_file_name(NOM);
    if cfg!(windows) || a_cote.is_file() {
        return Some(a_cote);
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join("lenses-of-truth").join(NOM))
        .or(Some(a_cote))
}

/// A setting (« name=value » line of the settings file), if present and not empty.
pub fn lire_reglage(nom: &str) -> Option<String> {
    let texte = fs::read_to_string(fichier_reglages()?).ok()?;
    let valeur = texte
        .lines()
        .find_map(|l| l.strip_prefix(nom)?.strip_prefix('='))?
        .trim();
    (!valeur.is_empty()).then(|| valeur.to_string())
}

/// Stores a setting (empty value: forget it), without touching the file's other lines.
pub fn ecrire_reglage(nom: &str, valeur: &str) -> Result<(), String> {
    let f = fichier_reglages().ok_or("dossier de l'exécutable introuvable")?;
    let ancien = fs::read_to_string(&f).unwrap_or_default();
    let mut lignes: Vec<String> = ancien
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(n, _)| n != nom))
        .map(String::from)
        .collect();
    if !valeur.is_empty() {
        lignes.push(format!("{}={}", nom, valeur));
    }
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{} : {}", d.display(), e))?;
    }
    fs::write(&f, lignes.join("\n") + "\n").map_err(|e| format!("{} : {}", f.display(), e))
}

/// The save folder stored in the settings (« dossier=PATH » line), if any.
pub fn lire_reglage_dossier() -> Option<PathBuf> {
    lire_reglage("dossier").map(PathBuf::from)
}

/// Stores the save folder (None: back to finding it on its own).
pub fn ecrire_reglage_dossier(dossier: Option<&Path>) -> Result<(), String> {
    ecrire_reglage(
        "dossier",
        &dossier.map(|d| d.display().to_string()).unwrap_or_default(),
    )
}

/// The catalogue given with --catalogue (to try a modified one), else the one built into the program.
pub fn charger_catalogue(donne: Option<PathBuf>) -> Result<Catalogue, String> {
    match donne {
        Some(chemin) => {
            let texte =
                fs::read_to_string(&chemin).map_err(|e| format!("{} : {}", chemin.display(), e))?;
            lire_catalogue(&texte, &chemin.display().to_string())
        }
        None => lire_catalogue(CATALOGUE, "catalogue.tsv"),
    }
}

/// A save slot entry shown in the slot picker (local or fetched from a remote server).
#[derive(Clone, Debug)]
pub struct Emplacement {
    pub cle: String,
    pub chemin: PathBuf,
    pub date: Option<u64>,
    pub lieu: Option<String>,
}

/// The save shown: its file, when it was written, what it holds and what is done (one boolean per item).
pub struct Etat {
    pub chemin: PathBuf,
    pub quand: SystemTime,
    pub save: Save,
    pub faits: Vec<bool>,
    pub lieu: Option<String>, // where Link is, from the caption.sav of the same slot
}

/// Follows the most recent save (or the given one, or a remote server): `tick` reads it again when it changes and notes what was just done.
pub struct Suivi {
    pub cat: Catalogue,
    pub actuel: Option<Etat>,
    pub recents: Vec<Recent>,
    /// The save folder chosen in the settings (else: found on its own, `candidats`).
    pub dossier: Option<PathBuf>,
    /// The slot chosen at the top of the window (« slot » setting, `identite_slot`), else the most recent one.
    pub slot: Option<String>,
    fixe: Option<PathBuf>,
    avant: HashMap<String, Vec<bool>>, // per slot: what was done at the last read
    vu: Option<(PathBuf, SystemTime, u64)>,
    dates: HashMap<PathBuf, u64>, // per slot: the caption's last date read, while the game rewrites it
    client: Option<reseau::Client>,
    rev_reseau: u64,
}

/// `date_vignette`, but a caption.sav the game is rewriting (there, unreadable) keeps the date last read for it: the
/// slot does not drop below the others for one round. Only a missing caption.sav has no date.
fn date_retenue(dates: &mut HashMap<PathBuf, u64>, p: &Path) -> Option<u64> {
    match date_vignette(p) {
        Some(d) => {
            dates.insert(p.to_path_buf(), d);
            Some(d)
        }
        None if p.with_file_name("caption.sav").is_file() => dates.get(p).copied(),
        None => None,
    }
}

impl Suivi {
    pub fn new(cat: Catalogue, fixe: Option<PathBuf>) -> Self {
        Suivi {
            cat,
            actuel: None,
            recents: vec![],
            dossier: lire_reglage_dossier(),
            slot: lire_reglage("slot"),
            fixe,
            avant: HashMap::new(),
            vu: None,
            dates: HashMap::new(),
            client: None,
            rev_reseau: 0,
        }
    }

    /// Switches between remote network mode (`Some((addr, token))`) and local mode (`None`).
    pub fn connecter(&mut self, cible: Option<(String, String)>) {
        self.actuel = None;
        self.vu = None;
        self.rev_reseau = 0;
        self.client = cible
            .filter(|(a, _)| !a.trim().is_empty())
            .map(|(a, j)| reseau::Client::demarrer(a, j, self.slot.clone()));
    }

    /// The active network client, if in remote mode.
    pub fn distant(&self) -> Option<&reseau::Client> {
        self.client.as_ref()
    }

    /// Updates the chosen slot filter (for both local and remote modes).
    pub fn definir_slot(&mut self, slot: Option<String>) {
        self.slot = slot.clone();
        if let Some(c) = &self.client {
            c.definir_slot(slot);
        }
    }

    /// Ticks item `k` in the save shown, game closed, giving what the game gives (`completer`); there is no going
    /// back. `montre` is the save shown when the line was clicked: if another one is shown now, nothing is done. The
    /// slot and its twin in the other folder (save, save-work) get the same result: both are read and copied to the
    /// « lenses-of-truth-copies » folder next to the settings (a copy never replaces another) before either is replaced,
    /// each through a temporary file. A failure after the first replacement says which file changed. Says where the
    /// copies went.
    pub fn cocher(&mut self, k: usize, montre: &Path) -> Result<String, String> {
        if self.client.is_some() {
            return Err(t(
                "le mode réseau est en lecture seule",
                "network mode is read only",
            )
            .into());
        }
        if jeu_ouvert() {
            return Err(t(
                "Ferme le jeu avant de modifier la sauvegarde : il écrirait la sienne par-dessus.",
                "Close the game before changing the save: it would write its own over it.",
            )
            .into());
        }
        let e = self.actuel.as_ref().ok_or("?")?;
        if e.chemin != montre {
            return Err(t(
                "la sauvegarde affichée a changé depuis le clic",
                "the save shown changed since the click",
            )
            .into());
        }
        let element = self.cat.elements.get(k).ok_or("?")?;
        let apres = completer(&fs::read(&e.chemin).map_err(|x| x.to_string())?, element)?;
        let copies = fichier_reglages()
            .ok_or("?")?
            .with_file_name("lenses-of-truth-copies");
        fs::create_dir_all(&copies).map_err(|x| x.to_string())?;
        let quand = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        // the slot as shown, and its twin in the other folder (save <-> save-work), each once
        let jumeau: PathBuf = e
            .chemin
            .components()
            .map(|c| match c.as_os_str().to_str() {
                Some("save") => std::ffi::OsStr::new("save-work"),
                Some("save-work") => std::ffi::OsStr::new("save"),
                _ => c.as_os_str(),
            })
            .collect();
        let mut cibles = vec![e.chemin.clone()];
        if jumeau != e.chemin && jumeau.is_file() {
            cibles.push(jumeau);
        }
        // 1. every file read and copied before any is replaced
        for p in &cibles {
            let avant = fs::read(p).map_err(|x| x.to_string())?;
            let slot = p
                .parent()
                .and_then(|d| d.file_name())
                .map_or("slot".into(), |n| n.to_string_lossy());
            let travail = if p.components().any(|c| c.as_os_str() == "save-work") {
                "save-work"
            } else {
                "save"
            };
            copie_neuve(&copies, &format!("{quand}-{slot}-{travail}"), &avant)?;
        }
        // 2. then each replaced; the cached reading is dropped as soon as one file changed
        let mut changes: Vec<String> = vec![];
        for p in &cibles {
            let tmp = p.with_extension("sav.lenses");
            if let Err(x) = fs::write(&tmp, &apres).and_then(|_| fs::rename(&tmp, p)) {
                let _ = fs::remove_file(&tmp);
                if changes.is_empty() {
                    return Err(x.to_string());
                }
                self.vu = None;
                return Err(format!(
                    "{} {} ; {} {} : {x}",
                    t("modifiée :", "changed:"),
                    changes.join(", "),
                    t("pas modifiée :", "not changed:"),
                    p.display()
                ));
            }
            self.vu = None;
            changes.push(p.display().to_string());
        }
        Ok(format!(
            "{} {}",
            t(
                "Sauvegarde modifiée ; copie d'avant dans",
                "Save changed; the copy from before is in"
            ),
            copies.display()
        ))
    }

    /// The progress.sav files followed: those of the chosen slot (both copies, save and save-work) when it is still
    /// there, else every slot found (the folder chosen in the settings, else `candidats`).
    fn fichiers(&self) -> Vec<PathBuf> {
        let tous = match &self.dossier {
            Some(d) => progress_dans(d),
            None => candidats(),
        };
        let Some(slot) = &self.slot else { return tous };
        let siens: Vec<PathBuf> = tous
            .iter()
            .filter(|p| identite_slot(p) == *slot)
            .cloned()
            .collect();
        if siens.is_empty() { tous } else { siens }
    }

    /// Every slot found, the most recent first: key for `slot`, most recent copy, date the game wrote, and location.
    pub fn emplacements(&self) -> Vec<Emplacement> {
        if let Some(client) = &self.client {
            return client.emplacements();
        }
        let mut out: Vec<Emplacement> = vec![];
        let tous = match &self.dossier {
            Some(d) => progress_dans(d),
            None => candidats(),
        };
        for p in tous {
            let (cle, d) = (identite_slot(&p), date_vignette(&p));
            match out.iter_mut().find(|e| e.cle == cle) {
                Some(e) if d > e.date => {
                    e.lieu = lieu_du_jeu(&p, &self.cat);
                    e.chemin = p;
                    e.date = d;
                }
                Some(_) => {}
                None => {
                    let lieu = lieu_du_jeu(&p, &self.cat);
                    out.push(Emplacement {
                        cle,
                        chemin: p,
                        date: d,
                        lieu,
                    });
                }
            }
        }
        out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.chemin.cmp(&b.chemin)));
        out
    }

    fn appliquer_save(
        &mut self,
        cle: String,
        chemin: PathBuf,
        quand: SystemTime,
        save: Save,
        lieu: Option<String>,
    ) {
        let faits: Vec<bool> = self.cat.elements.iter().map(|e| fait(e, &save)).collect();
        if let Some(prec) = self.avant.get(&cle) {
            for (k, (&f, &g)) in faits.iter().zip(prec).enumerate() {
                if f && !g {
                    self.recents.push(Recent { element: k });
                }
            }
            self.recents.drain(..self.recents.len().saturating_sub(20));
        }
        self.avant.insert(cle, faits.clone());
        self.actuel = Some(Etat {
            chemin,
            quand,
            save,
            faits,
            lieu,
        });
    }

    /// Reads again if the most recent save changed; true if the display must change. A file the game is still
    /// writing (unreadable) is read at the next round; the previous state stays on screen.
    pub fn tick(&mut self) -> bool {
        if let Some(client) = &self.client {
            let Some(recu) = client.prendre_si_nouveau(&mut self.rev_reseau) else {
                return false;
            };
            match recu {
                Some(s) => {
                    self.appliquer_save(s.cle, s.chemin, s.quand, s.save, s.lieu);
                    return true;
                }
                None => {
                    return self.actuel.take().is_some();
                }
            }
        }
        let plus_recent = match &self.fixe {
            Some(p) => date(p).map(|d| (p.clone(), d)),
            None => self
                .fichiers()
                .into_iter()
                .filter_map(|p| date(&p).map(|d| (p, d)))
                // the date the game wrote first (see `date_vignette`), then the file's: the save-work copy of a slot
                // wins over its save
                .max_by_key(|(p, (t, _))| (date_retenue(&mut self.dates, p), *t)),
        };
        let Some((p, (t, taille))) = plus_recent else {
            let avait = self.actuel.take().is_some();
            self.vu = None;
            return avait;
        };
        if self.vu.as_ref() == Some(&(p.clone(), t, taille)) {
            return false;
        }
        let Some(save) = fs::read(&p).ok().as_deref().and_then(lire_save) else {
            // another file that cannot be read yet: what was read from the previous one goes, it is not this save
            if self.actuel.as_ref().is_some_and(|e| e.chemin != p) {
                self.actuel = None;
                self.vu = None;
                return true;
            }
            return false;
        };
        self.vu = Some((p.clone(), t, taille));
        let lieu = lieu_du_jeu(&p, &self.cat);
        let cle = identite_slot(&p);
        self.appliquer_save(cle, p, t, save, lieu);
        true
    }

    /// A save value named by a « #stat » line of the catalogue (0 if missing).
    pub fn stat(&self, nom: &str) -> u32 {
        let Some(e) = &self.actuel else { return 0 };
        self.cat
            .stats
            .get(nom)
            .and_then(|h| e.save.vals.get(h))
            .copied()
            .unwrap_or(0)
    }

    /// The current chapter: the first one whose story is not finished.
    pub fn en_cours(&self) -> usize {
        let n = self.cat.chapitres.len();
        let Some(e) = &self.actuel else { return 0 };
        (0..n)
            .find(|&i| {
                self.cat
                    .elements
                    .iter()
                    .zip(&e.faits)
                    .any(|(x, &f)| x.chapitre == i && x.lieu == "Story" && !f)
            })
            .unwrap_or(n - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a line needs fits on one line of the window, said as Progress says it.
    #[test]
    fn un_besoin_tient_sur_une_ligne() {
        let c = charger_catalogue(None).unwrap();
        for e in &c.elements {
            for note in [&e.note, &e.note_en] {
                let besoins = note.split('║').nth(1).unwrap_or("");
                assert!(besoins.chars().count() <= 43, "{besoins}");
            }
        }
    }

    /// The same chest seen from two maps (« A/B »): either field makes it done ; « pas X » is the opposite of X.
    #[test]
    fn deux_cases_pour_un_objet_et_la_negation() {
        let s = Save {
            vals: HashMap::from([(1, 0), (2, 1)]),
            cles: HashSet::new(),
        };
        assert!(verifie(&lire_test("bool 1 0/bool 2 0").unwrap(), &s));
        assert!(!verifie(&lire_test("bool 1 0/bool 3 0").unwrap(), &s));
        assert!(verifie(&lire_test("pas bool 1 0").unwrap(), &s));
        assert!(!verifie(&lire_test("pas bool 2 0").unwrap(), &s));
    }

    /// The current launcher's settings.json: « uiLanguage » is read, null gives none, the game's « language » is not taken.
    #[test]
    fn champ_json_lit_la_langue_du_lanceur() {
        let t = "{\n  \"language\": \"fr\",\n  \"uiLanguage\": null\n}";
        assert_eq!(champ_json(t, "uiLanguage"), None);
        assert_eq!(champ_json(t, "language").as_deref(), Some("fr"));
        let t = "{\"language\":\"fr\",\"uiLanguage\" : \"en-US\"}";
        assert_eq!(champ_json(t, "uiLanguage").as_deref(), Some("en-US"));
        assert_eq!(champ_json(t, "absent"), None);
    }

    /// A folder chosen by hand: the progress.sav files of slot_* folders are found at any reasonable depth.
    #[test]
    fn progress_dans_trouve_les_emplacements() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-progress");
        let _ = fs::remove_dir_all(&base);
        for d in [
            "saves/save/compte/slot_00",
            "saves/save-work/compte/slot_03",
            "saves/save/compte/autre",
        ] {
            fs::create_dir_all(base.join(d)).unwrap();
            fs::write(base.join(d).join("progress.sav"), b"x").unwrap();
        }
        let mut trouves: Vec<String> = progress_dans(&base)
            .iter()
            .map(|p| {
                p.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        trouves.sort();
        assert_eq!(trouves, ["slot_00", "slot_03"]);
        assert!(progress_dans(&base.join("absent")).is_empty());
        fs::remove_dir_all(&base).unwrap();
    }

    /// The catalogue's requirements: one path is enough, each requirement must be met, one test of the choice per requirement.
    #[test]
    fn faisable_suit_les_chemins() {
        let save = Save {
            vals: HashMap::from([(1, 1), (2, 0)]),
            cles: HashSet::new(),
        };
        let mut e = Element {
            chapitre: 0,
            lieu: String::new(),
            libelle: String::new(),
            note: String::new(),
            libelle_en: String::new(),
            note_en: String::new(),
            zone: String::new(),
            genre: String::new(),
            test: Test::Jamais,
            effets: String::new(),
            recompense: String::new(),
            endroit: Default::default(),
            requis: vec![],
        };
        assert!(faisable(&e, &save));
        e.requis = vec![vec![vec![Test::Bool(2, 0)]]];
        assert!(!faisable(&e, &save));
        e.requis
            .push(vec![vec![Test::Bool(2, 0), Test::Bool(1, 0)]]);
        assert!(faisable(&e, &save));
    }

    /// Items that open one another: the desert takes the Longshot, its temple the Requiem of Spirit, then the Silver
    /// Gauntlets, then the Mirror Shield, each line opening with the one it names. The Poe chest by Lake Hylia waits
    /// for the water to come back.
    #[test]
    fn le_desert_et_le_lac_attendent_leur_dernier_objet() {
        const EPEE: u32 = 2061733467; // IsGet.Weapon_Sword_Master
        const EAU: u32 = 2180302517; // HavePlayedEvent.Dm_LakeHrl_0020
        // Gerudo Pass, Fairy Bow, Deku Stick, Boomerang, Hookshot, Zelda's Lullaby, Song of Time
        let avant = [
            EPEE, 241329351, 1777084606, 3303152322, 2135745421, 4288212312, 29491202, 62080270,
        ];
        // Longshot, Requiem of Spirit, Silver Gauntlets, Mirror Shield
        let objets = [950969275, 2150250152, 2279968227, 1978224194];
        let c = charger_catalogue(None).unwrap();
        let ligne = |lieu: &str, nom: &str| {
            let mut l = c
                .elements
                .iter()
                .filter(|e| e.lieu == lieu && e.libelle_en == nom);
            let e = l.next().unwrap();
            assert!(l.next().is_none(), "{nom} twice in {lieu}");
            e
        };
        let avec = |champs: &[u32]| Save {
            vals: champs.iter().map(|&h| (h, 1)).collect(),
            cles: HashSet::new(),
        };
        for (lieu, nom, dernier) in [
            ("HountedWasteland", "Small Building in the Desert", 1),
            ("HountedWasteland", "Small Building's Basement", 1),
            ("DesertColossus", "Silver Gauntlets", 2),
            ("SpiritTemple", "Boss Key", 3),
            ("SpiritTemple", "Twinrova", 4),
        ] {
            let e = ligne(lieu, nom);
            for n in 0..=objets.len() {
                let s = avec(&[&avant[..], &objets[..n]].concat());
                assert_eq!(faisable(e, &s), n >= dernier, "{nom} with {n} of the items");
            }
        }
        let esprit = ligne("LakeHylia", "Southwest Poe");
        assert!(!faisable(esprit, &avec(&[EPEE])), "the lake is drained");
        assert!(faisable(esprit, &avec(&[EPEE, EAU])), "the water is back");
    }

    /// « At least N »: 50 Gold Skulltula tokens, 100 rupees to pay; a missing entry takes its default value.
    #[test]
    fn min_compte_un_seuil() {
        let save = Save {
            vals: HashMap::from([(7, 49)]),
            cles: HashSet::new(),
        };
        assert!(!verifie(&lire_test("min 7 0 50").unwrap(), &save));
        assert!(verifie(&lire_test("min 7 0 49").unwrap(), &save));
        assert!(!verifie(&lire_test("min 8 0 1").unwrap(), &save));
    }

    /// « One of these steps »: a mask counts once its quest has reached the sale, not when it is only borrowed.
    #[test]
    fn parmi_suit_l_etape_d_une_quete() {
        let vendu = lire_test("parmi 7 1 30 40 50").unwrap();
        let a = |v| Save {
            vals: HashMap::from([(7, v)]),
            cles: HashSet::new(),
        };
        assert!(!verifie(&vendu, &a(20)), "borrowed only");
        assert!(verifie(&vendu, &a(30)) && verifie(&vendu, &a(50)));
        assert!(!verifie(
            &vendu,
            &Save {
                vals: HashMap::new(),
                cles: HashSet::new()
            }
        ));
    }

    /// A save cut before the 0 that ends its key list is still being written: not read (the last state stays shown).
    #[test]
    fn une_sauvegarde_coupee_n_est_pas_lue() {
        let mut d = vec![0u8; 0x20];
        d[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        for (h, v) in [(0, SECTION_CLES), (CLES_HASH, 0x38), (5, 1)] {
            d.extend_from_slice(&h.to_le_bytes());
            d.extend_from_slice(&v.to_le_bytes());
        }
        let fin = d.len() as u32;
        d[8..12].copy_from_slice(&fin.to_le_bytes());
        assert!(lire_save(&d).is_none(), "no key list at all");
        d.extend_from_slice(&7u64.to_le_bytes());
        assert!(lire_save(&d).is_none(), "a key, no end");
        d.extend_from_slice(&0u64.to_le_bytes());
        let s = lire_save(&d).expect("complete");
        assert!(s.cles.contains(&7) && s.vals.get(&5) == Some(&1));
        // the file at its full size but its key list still zeros: the list would look empty, every key-based line
        // undone, then done again at the next read
        let mut vide = d.clone();
        vide[0x38..].fill(0);
        assert!(lire_save(&vide).is_none(), "key list still zeros");
    }

    /// A hash twice in the table: the first pair is the one read (as the game reads it).
    #[test]
    fn la_premiere_paire_d_un_hash_est_celle_qui_compte() {
        let mut d = vec![0u8; 0x20];
        d[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        for (h, v) in [(0, SECTION_CLES), (CLES_HASH, 0x40), (5, 1), (5, 2)] {
            d.extend_from_slice(&h.to_le_bytes());
            d.extend_from_slice(&v.to_le_bytes());
        }
        let fin = d.len() as u32;
        d[8..12].copy_from_slice(&fin.to_le_bytes());
        d.extend_from_slice(&0u64.to_le_bytes());
        assert_eq!(lire_save(&d).expect("complete").vals.get(&5), Some(&1));
    }

    /// Two copies under the same name in the same instant: the second gets its own file, the first is kept.
    #[test]
    fn une_copie_n_en_remplace_jamais_une_autre() {
        let dossier = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("essai-copies");
        let _ = fs::remove_dir_all(&dossier);
        fs::create_dir_all(&dossier).unwrap();
        let a = copie_neuve(&dossier, "1-slot_00-save", b"avant").unwrap();
        let b = copie_neuve(&dossier, "1-slot_00-save", b"apres").unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(&a).unwrap(), b"avant");
        assert_eq!(fs::read(&b).unwrap(), b"apres");
        let _ = fs::remove_dir_all(&dossier);
    }

    /// A save whose quest `q` is at step `v` (test helper).
    fn lu_quete(d: &[u8], q: u32, v: u32) -> Vec<u8> {
        let mut d = d.to_vec();
        let o = (0x20..d.len() - 7)
            .step_by(8)
            .find(|&o| u32_a(&d, o) == Some(q))
            .unwrap();
        d[o + 4..o + 8].copy_from_slice(&v.to_le_bytes());
        d
    }

    /// Ticking a line gives what the game gives, in order, and reads back; done, not feasible or unknown: refused.
    #[test]
    fn cocher_donne_ce_que_le_jeu_donne() {
        // header, Bool section (one flag), Enum section (one quest), key section (the list's offset), then the list
        let (drapeau, quete) = (0x1111_1111, 0x2222_2222);
        let mut d = vec![0u8; 0x20];
        d[..4].copy_from_slice(&MAGIC.to_le_bytes());
        let table = [
            (0, 0),
            (drapeau, 0),
            (0, 6),
            (quete, 5),
            (0, SECTION_CLES),
            (CLES_HASH, 0),
        ];
        let fin = 0x20 + table.len() * 8;
        for (h, v) in table {
            d.extend(u32::to_le_bytes(h));
            d.extend(u32::to_le_bytes(if h == CLES_HASH {
                fin as u32
            } else {
                v
            }));
        }
        d[8..12].copy_from_slice(&(fin as u32).to_le_bytes());
        for k in [7u64, 42 + 2, 0] {
            d.extend(k.to_le_bytes());
        }
        let lu = |d: &[u8]| lire_save(d).unwrap();
        let ligne = |test: String, besoins: &str, effets: String| {
            lire_catalogue(
                &format!(
                    "#chapitre\t0\tUn\tOne\n0\tField\tL\t\t{test}\t{besoins}\t\t\t\t\t{effets}\n"
                ),
                "essai",
            )
            .unwrap()
            .elements
            .remove(0)
        };
        // what the game gives: a flag, a quest step moved on, two keys (the list stays sorted, as the game writes it)
        let e = ligne(
            format!("bool {drapeau} 0"),
            "",
            format!("set {drapeau} 1 ; step {quete} 9 5,9 ; key 50 ; key 3"),
        );
        let fait = completer(&d, &e).unwrap();
        let s = lu(&fait);
        assert_eq!((s.vals[&drapeau], s.vals[&quete]), (1, 9));
        let liste: Vec<u64> = fait[fin..]
            .chunks(8)
            .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(liste, [3, 7, 44, 50, 0]);
        // no going back, nothing before it is feasible, nothing when what it gives is unknown
        assert!(completer(&fait, &e).is_err(), "done already");
        let pas_encore = ligne(
            format!("bool {drapeau} 0"),
            "bool 858993459 0",
            format!("set {drapeau} 1"),
        );
        assert!(completer(&d, &pas_encore).is_err(), "not feasible yet");
        assert!(completer(&d, &ligne(format!("bool {drapeau} 0"), "", String::new())).is_err());
        // a quest step never goes backwards, and a change that does not read back is refused
        let arriere = ligne(
            format!("bool {drapeau} 0"),
            "",
            format!("step {quete} 5 5,9 ; set {drapeau} 1"),
        );
        assert_eq!(
            lu(&completer(&lu_quete(&d, quete, 9), &arriere).unwrap()).vals[&quete],
            9
        );
        let rien = ligne(
            format!("bool {drapeau} 0"),
            "",
            format!("step {quete} 9 5,9"),
        );
        assert!(
            completer(&d, &rien).is_err(),
            "the line still reads not done"
        );
    }

    /// A save holding `vals` and no key (test helper).
    fn save_de(vals: &[(u32, u32)]) -> Vec<u8> {
        let fin = 0x20 + (vals.len() + 3) * 8;
        let mut d = vec![0u8; 0x20];
        d[..4].copy_from_slice(&MAGIC.to_le_bytes());
        d[8..12].copy_from_slice(&(fin as u32).to_le_bytes());
        let cles = [(0, SECTION_CLES), (CLES_HASH, fin as u32), (0, 33)];
        for (h, v) in vals.iter().chain(&cles) {
            d.extend(h.to_le_bytes());
            d.extend(v.to_le_bytes());
        }
        d.extend(0u64.to_le_bytes());
        d
    }

    /// The catalogue's line called `nom` in English, of kind `genre`.
    fn du_catalogue<'a>(c: &'a Catalogue, genre: &str, nom: &str) -> &'a Element {
        c.elements
            .iter()
            .find(|e| e.genre == genre && e.libelle_en == nom)
            .unwrap_or_else(|| panic!("{nom}"))
    }

    /// The ten Big Poes: the game sets none of their flags, only the Poe Collector's points (100 a poe) say how many
    /// were sold. Ticked, they go in order, and a poe ticked then sold counts once.
    #[test]
    fn les_gros_spectres_se_comptent_aux_points_du_collectionneur() {
        const POINTS: u32 = 3812654318;
        let c = charger_catalogue(None).unwrap();
        let poes: Vec<&Element> = c.elements.iter().filter(|e| e.genre == "spectre").collect();
        assert_eq!(poes.len(), 10);
        let Test::Ou(voies) = &poes[9].test else {
            panic!("points or flags")
        };
        let Test::Compte(10, drapeaux) = &voies[1] else {
            panic!("all ten flags")
        };
        let faits = |s: &Save| poes.iter().filter(|e| fait(e, s)).count();
        for vendus in [0, 1, 7, 10] {
            let s = Save {
                vals: HashMap::from([(POINTS, vendus * 100)]),
                cles: HashSet::new(),
            };
            assert_eq!(faits(&s), vendus as usize);
        }
        // one sold, all that a poe needs held: the third is refused, the second ticks, and the sale that follows adds none
        let mut vals: Vec<(u32, u32)> = vec![(POINTS, 100), (3718673355, 0)];
        vals.extend(drapeaux.iter().map(|&h| (h, 0)));
        for ex in poes[1].requis[0].iter() {
            match ex[0] {
                Test::Bool(h, _) => vals.push((h, 1)),
                Test::Enum(h, _, fini) => vals.push((h, fini)),
                _ => panic!("a requirement of another kind"),
            }
        }
        for bouteille in [2101927798, 517805642, 3087823016, 3837899260] {
            vals.push((bouteille, 0));
        }
        let d = save_de(&vals);
        assert!(faisable(poes[2], &lire_save(&d).unwrap()));
        assert!(completer(&d, poes[2]).is_err(), "out of order");
        let mut s = lire_save(&completer(&d, poes[1]).unwrap()).unwrap();
        assert_eq!((faits(&s), s.vals[&POINTS]), (2, 100));
        s.vals.insert(POINTS, 200);
        assert_eq!(faits(&s), 2);
    }

    #[test]
    fn un_compte_impossible_est_refuse_a_la_lecture() {
        for t in ["count 0 1,2", "count 3 1,2", "count 1 ", "count 1 1,x"] {
            assert!(lire_test(t).is_err(), "{t}");
        }
        assert!(lire_test("count 2 1,2").is_ok());
    }

    /// A finished game can keep its last two quest steps short of their end, and nothing ever ends the Lens's quest.
    #[test]
    fn la_fin_du_jeu_et_le_monocle_se_lisent_a_leur_drapeau() {
        let c = charger_catalogue(None).unwrap();
        let s = Save {
            vals: HashMap::from([(3029741550, 1), (2145559986, 1)]), // IsGameClear, IsGet.Armor_GlassTruth
            cles: HashSet::new(),
        };
        for (genre, nom) in [
            ("histoire", "Light and Darkness"),
            ("histoire", "Escaping Ganondorf's Collapsing Castle"),
            ("quete", "Getting the Lenses of Truth"),
        ] {
            assert!(fait(du_catalogue(&c, genre, nom), &s), "{nom}");
        }
    }

    /// A chest is done once opened, whatever Link owns (a randomizer gives its item elsewhere).
    #[test]
    fn un_coffre_se_lit_a_sa_seule_ouverture() {
        let c = charger_catalogue(None).unwrap();
        // the items of the big chests (IsGet.*): slingshot, sword, bomb bag, boomerang, hookshot, bow, hammer, iron boots,
        // longshot, Lens, hover boots, silver gauntlets, mirror shield, Ice Arrows, golden gauntlets
        let objets = [
            247607009, 1079872015, 2789154349, 2135745421, 4288212312, 1777084606, 1915219928,
            1604423910, 950969275, 2145559986, 285853984, 2279968227, 1978224194, 1552887961,
            1056005828,
        ];
        let s = Save {
            vals: objets.map(|h| (h, 1)).into(),
            cles: HashSet::new(),
        };
        for e in c.elements.iter().filter(|e| e.genre == "coffre") {
            assert!(!fait(e, &s), "{}", e.libelle_en);
        }
        for h in objets {
            assert!(
                c.elements
                    .iter()
                    .any(|e| e.effets.contains(&format!("set {h} 1"))),
                "{h}"
            );
        }
    }

    /// With what chests hold hidden, a chest gives neither its reward nor a name that says it; the other lines are as ever.
    #[test]
    fn un_coffre_cache_ne_dit_pas_ce_qu_il_contient() {
        let c = charger_catalogue(None).unwrap();
        let arc = du_catalogue(&c, "coffre", "Fairy Bow");
        assert_eq!(arc.nom_si(true), arc.libelle);
        assert_eq!(arc.nom_si(false), arc.endroit[0]);
        assert!(!arc.endroit[0].is_empty() && !arc.endroit[1].is_empty());
        for e in &c.elements {
            let ([r, n, d], [cr, cn, cd]) = (e.parties_si(true), e.parties_si(false));
            assert_eq!((n, d), (cn, cd));
            assert_eq!(cr, if e.genre == "coffre" { "" } else { r });
            assert!(e.genre == "coffre" || e.nom_si(false) == e.nom_si(true));
        }
    }

    /// A bottle given takes the first free slot; a bag won is the next size, filled; nothing past the last one.
    #[test]
    fn une_bouteille_et_un_sac_gagnes_sont_donnes() {
        let c = lire_catalogue(
            "#chapitre\t0\tUn\tOne\n\
             0\tF\tB\t\tbool 1 0\t\t\t\t\t\tset 1 1 ; newbottle 11:12,21:22 30 7\n\
             0\tF\tS\t\tbool 1 0\t\t\t\t\t\tset 1 1 ; upgrade 41&42,51&52 ; fill 60 bag:51=30,41=20\n",
            "essai",
        )
        .unwrap();
        let apres = |vals: &[(u32, u32)], k: usize| {
            completer(&save_de(vals), &c.elements[k]).map(|d| lire_save(&d).unwrap().vals)
        };
        let bouteilles = |a, b| [(1, 0), (11, a), (12, 9), (21, b), (22, 0), (30, a + b)];
        let v = apres(&bouteilles(1, 0), 0).unwrap();
        assert_eq!((v[&12], v[&21], v[&22], v[&30]), (9, 1, 7, 2));
        assert!(apres(&bouteilles(1, 1), 0).is_err(), "no slot left");
        let sacs = |a, b| [(1, 0), (41, a), (42, a), (51, b), (52, b), (60, 3)];
        for (avant, attendu) in [
            ((0, 0), (1, 0, 20)),
            ((1, 0), (1, 1, 30)),
            ((1, 1), (1, 1, 30)),
        ] {
            let v = apres(&sacs(avant.0, avant.1), 1).unwrap();
            assert_eq!((v[&42], v[&52], v[&60]), attendu);
        }
    }

    /// Every effect of the catalogue is one `completer` knows.
    #[test]
    fn les_effets_du_catalogue_sont_connus() {
        let c = charger_catalogue(None).unwrap();
        for e in &c.elements {
            for op in e.effets.split(';').map(str::trim).filter(|o| !o.is_empty()) {
                let connus = [
                    "from",
                    "set",
                    "step",
                    "key",
                    "stock",
                    "fill",
                    "piece",
                    "container",
                    "heal",
                    "bottle",
                    "newbottle",
                    "upgrade",
                    "tally",
                    "need",
                ];
                assert!(connus.contains(&op.split(' ').next().unwrap()), "{op}");
                if let Some(test) = op.strip_prefix("need ") {
                    assert!(lire_test(test).is_ok_and(|t| t != Test::Jamais), "{op}");
                }
            }
        }
    }

    /// The same slot read from « save » or « save-work » is one slot; two profiles are two.
    #[test]
    fn un_slot_par_profil() {
        let a = Path::new("p/profiles/default/saves/save/acc/slot_00/progress.sav");
        let b = Path::new("p/profiles/default/saves/save-work/acc/slot_00/progress.sav");
        let c = Path::new("p/profiles/autre/saves/save/acc/slot_00/progress.sav");
        assert_eq!(identite_slot(a), identite_slot(b));
        assert_ne!(identite_slot(a), identite_slot(c));
    }

    /// Writes `dossier`/caption.sav holding only its date (year, month, day, hour, minute, second); its `date_vignette`.
    fn ecrire_vignette(dossier: &Path, date: [u32; 6]) -> Option<u64> {
        fs::create_dir_all(dossier).unwrap();
        let mut d = vec![0u8; 0x20];
        d[..4].copy_from_slice(&MAGIC.to_le_bytes());
        let paires = [
            (0x2785_3BF7, date[4]),
            (0x9811_A3F7, date[0]),
            (0xDFD8_40D3, date[1]),
            (0xBD46_F485, date[2]),
            (0x23F3_D75E, date[3]),
            (0x5EE5_0BED, date[5]),
        ];
        for (h, v) in paires {
            d.extend(u32::to_le_bytes(h));
            d.extend(u32::to_le_bytes(v));
        }
        let fin = d.len() as u32;
        d[8..12].copy_from_slice(&fin.to_le_bytes());
        fs::write(dossier.join("caption.sav"), d).unwrap();
        date_vignette(&dossier.join("progress.sav"))
    }

    /// The bosses' Heart Containers are a kind of their own (after the chests), each giving a container; the Pieces
    /// of Heart stay apart.
    #[test]
    fn les_receptacles_font_le_groupe_boss() {
        let c = charger_catalogue(None).unwrap();
        let boss: Vec<&Element> = c.elements.iter().filter(|e| e.genre == "boss").collect();
        assert_eq!(boss.len(), 8);
        for e in &boss {
            assert!(
                e.effets.contains("container "),
                "{}: {}",
                e.libelle_en,
                e.effets
            );
        }
        assert_eq!(GENRES[boss[0].rang_genre() - 1].0, "coffre");
    }

    /// An area lists its lines' names kind by kind: two of a kind there never have the same one, in either language.
    /// Borrowing a mask at the Happy Mask Shop and paying for it both read « Keaton Mask », as if it counted twice.
    #[test]
    fn deux_lignes_d_une_meme_liste_n_ont_jamais_le_meme_nom() {
        let c = charger_catalogue(None).unwrap();
        let mut vus = std::collections::HashSet::new();
        for e in &c.elements {
            let liste = if e.lieu == "Story" { &e.lieu } else { &e.zone };
            for (langue, nom) in [("fr", &e.libelle), ("en", &e.libelle_en)] {
                assert!(
                    vus.insert((langue, liste, &e.genre, nom.to_lowercase())),
                    "{langue}: {nom} twice in {liste}"
                );
            }
        }
    }

    /// Every Piece of Heart line gives exactly one Piece of Heart when ticked, minigame rewards included (Fishing Pond
    /// and the Lab Diving Test are given by the minigame's code, not by a scene).
    #[test]
    fn chaque_fragment_de_coeur_en_donne_un() {
        let c = charger_catalogue(None).unwrap();
        let fragments: Vec<&Element> = c.elements.iter().filter(|e| e.genre == "coeur").collect();
        assert!(fragments.len() >= 36);
        for e in fragments {
            let n = e
                .effets
                .split(';')
                .filter(|o| o.trim().starts_with("piece "))
                .count();
            assert_eq!(n, 1, "{}: {}", e.libelle_en, e.effets);
        }
    }

    /// The slot list has each slot once (its save and save-work copies together), the most recent first; a chosen
    /// slot is the only one followed, and one no longer there gives way to all of them.
    #[test]
    fn choisir_un_emplacement() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-choix");
        let _ = fs::remove_dir_all(&base);
        for (dossier, date) in [
            ("save/acc/slot_00", [2026, 11, 28, 20, 0, 0]),
            ("save-work/acc/slot_00", [2026, 11, 29, 21, 5, 0]),
            ("save/acc/slot_05", [2026, 11, 29, 9, 0, 0]),
        ] {
            let d = base.join(dossier);
            ecrire_vignette(&d, date);
            fs::write(d.join("progress.sav"), b"").unwrap();
        }
        let mut s = Suivi::new(charger_catalogue(None).unwrap(), None);
        s.dossier = Some(base.clone());
        s.slot = None;
        let liste = s.emplacements();
        assert_eq!(liste.len(), 2);
        assert!(
            liste[0]
                .chemin
                .ends_with("save-work/acc/slot_00/progress.sav")
        );
        assert!(liste[1].chemin.ends_with("save/acc/slot_05/progress.sav"));
        assert_eq!(s.fichiers().len(), 3);
        s.slot = Some(liste[1].cle.clone());
        assert_eq!(s.fichiers(), [liste[1].chemin.clone()]);
        s.slot = Some("ailleurs".into());
        assert_eq!(s.fichiers().len(), 3);
        if !anglais() {
            assert_eq!(texte_date(liste[0].date.unwrap()), "29/11/2026 21:05");
        }
    }

    /// The latest save is the one the game dated last in caption.sav, not the last file copied by the launcher.
    #[test]
    fn date_vignette_ordonne_les_sauvegardes() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-vignette");
        let ecrire = |slot: &str, date: [u32; 6]| ecrire_vignette(&base.join(slot), date);
        let soir = ecrire("slot_00", [2026, 11, 28, 23, 29, 2]);
        let avant = ecrire("slot_05", [2026, 11, 28, 23, 14, 18]);
        let lendemain = ecrire("slot_01", [2026, 11, 29, 0, 0, 1]);
        assert!(soir.is_some() && soir > avant && lendemain > soir);
        assert_eq!(date_vignette(&base.join("absent/progress.sav")), None);
        // a caption.sav being rewritten (unreadable for a moment) keeps the date last read; a missing one has none
        let mut dates = HashMap::new();
        let p = base.join("slot_00/progress.sav");
        assert_eq!(date_retenue(&mut dates, &p), soir);
        fs::write(base.join("slot_00/caption.sav"), b"").unwrap();
        assert_eq!(date_retenue(&mut dates, &p), soir);
        assert_eq!(
            date_retenue(&mut dates, &base.join("absent/progress.sav")),
            None
        );
    }
}
