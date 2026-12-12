//! Network mode: share Longshot saves read-only from the machine running the game (`Serveur`) and follow them live
//! from another machine (`Client`) over TCP, with no external dependencies.
//!
//! Framed binary protocol (`LOT1` + 1-byte type + 4-byte LE length + payload):
//! - `REQ_AUTH` (0): must be the first frame on every connection, carrying the server's random pairing token
//!   (compared in constant time). Frames without a valid token receive no answer and the connection is closed.
//! - `REQ_ETAT` (1): client sends optional opaque slot key and last `etag`; server replies with `RESP_ETAT` (1),
//!   omitting `progress.sav` bytes when `etag` still matches. Full local paths are never sent.

use crate::{
    Catalogue, Emplacement, Save, candidats, couleur_profil, date, date_vignette, identite_slot,
    lieu_du_jeu, lire_save, progress_dans, t,
};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Default TCP port for Lenses of Truth network mode.
pub const PORT_DEFAUT: u16 = 24742;

const MAGIQUE: &[u8; 4] = b"LOT1";
const TAILLE_MAX: usize = 4 * 1024 * 1024;
const CLIENTS_MAX: usize = 16;
const TIMEOUT_LECTURE: Duration = Duration::from_secs(5);
const TIMEOUTS_INACTIFS_MAX: u8 = 3; // close idle connections after 3 consecutive read timeouts (15 s)

const REQ_AUTH: u8 = 0;
const REQ_ETAT: u8 = 1;

const RESP_ETAT: u8 = 1;
const RESP_OK: u8 = 2;
const RESP_ERR: u8 = 3;

const FLAG_SAVE: u8 = 1 << 0;
const FLAG_OCTETS: u8 = 1 << 1;
const FLAG_COULEUR: u8 = 1 << 2;

/// Normalises a client target address: adds `PORT_DEFAUT` when no port is given.
/// Accepts `host`, `host:port`, `ipv4`, `ipv4:port`, `[ipv6]`, `[ipv6]:port`, or bare `ipv6`.
pub fn normaliser_adresse(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() {
        return String::new();
    }
    if let Some(reste) = s.strip_prefix('[') {
        if reste.contains("]:") {
            s.to_string()
        } else {
            format!("{s}:{PORT_DEFAUT}")
        }
    } else if s.matches(':').count() == 1 {
        s.to_string()
    } else if s.contains(':') {
        // bare IPv6 without brackets
        format!("[{s}]:{PORT_DEFAUT}")
    } else {
        format!("{s}:{PORT_DEFAUT}")
    }
}

/// Normalises a server bind address: empty -> `0.0.0.0:PORT_DEFAUT`, port only (`24742` or `:24742`) -> `0.0.0.0:PORT`,
/// host without port -> `host:PORT_DEFAUT`.
pub fn normaliser_ecoute(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() {
        return format!("0.0.0.0:{PORT_DEFAUT}");
    }
    if s.parse::<u16>().is_ok() {
        return format!("0.0.0.0:{s}");
    }
    if let Some(port) = s.strip_prefix(':') {
        return format!("0.0.0.0:{port}");
    }
    normaliser_adresse(s)
}

/// Best-effort local LAN IPv4 address (no packet is sent: UDP `connect` only queries the OS routing table).
pub fn adresse_locale() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then(|| ip.to_string())
}

/// Generates a random 128-bit pairing token (32 lowercase hex characters) using the OS CSPRNG.
pub fn generer_jeton() -> Result<String, String> {
    let mut octets = [0u8; 16];
    remplir_aleatoire(&mut octets)?;
    let mut out = String::with_capacity(octets.len() * 2);
    for b in octets {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

#[cfg(windows)]
fn remplir_aleatoire(dest: &mut [u8]) -> Result<(), String> {
    use std::ffi::c_void;
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(h: *mut c_void, buf: *mut u8, len: u32, flags: u32) -> i32;
    }
    // SAFETY: `dest` is a valid mutable byte slice of length `dest.len()`; null algorithm handle is required with
    // `BCRYPT_USE_SYSTEM_PREFERRED_RNG`.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            dest.as_mut_ptr(),
            dest.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("BCryptGenRandom: 0x{status:08x}"))
    }
}

#[cfg(not(windows))]
fn remplir_aleatoire(dest: &mut [u8]) -> Result<(), String> {
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(dest))
        .map_err(|e| format!("/dev/urandom : {e}"))
}

/// Constant-time byte-slice comparison for pairing tokens.
fn egal_temps_constant(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    let max = a.len().max(b.len());
    for i in 0..max {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

// ---------------------------------------------------------------------------
// Wire framing & binary helpers
// ---------------------------------------------------------------------------

fn ecrire_trame<W: Write>(w: &mut W, genre: u8, corps: &[u8]) -> std::io::Result<()> {
    let mut entete = [0u8; 9];
    entete[0..4].copy_from_slice(MAGIQUE);
    entete[4] = genre;
    entete[5..9].copy_from_slice(&(corps.len() as u32).to_le_bytes());
    w.write_all(&entete)?;
    w.write_all(corps)?;
    w.flush()
}

fn lire_trame<R: Read>(r: &mut R) -> std::io::Result<(u8, Vec<u8>)> {
    let mut entete = [0u8; 9];
    r.read_exact(&mut entete)?;
    if &entete[0..4] != MAGIQUE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "protocole inconnu",
        ));
    }
    let genre = entete[4];
    let taille = u32::from_le_bytes(entete[5..9].try_into().unwrap()) as usize;
    if taille > TAILLE_MAX {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "message trop grand",
        ));
    }
    let mut corps = vec![0u8; taille];
    r.read_exact(&mut corps)?;
    Ok((genre, corps))
}

fn pousser_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let n = b.len().min(u16::MAX as usize);
    out.extend_from_slice(&(n as u16).to_le_bytes());
    out.extend_from_slice(&b[..n]);
}

struct Lecteur<'a>(&'a [u8]);

impl<'a> Lecteur<'a> {
    fn u8(&mut self) -> Option<u8> {
        let (&b, reste) = self.0.split_first()?;
        self.0 = reste;
        Some(b)
    }

    fn u16(&mut self) -> Option<u16> {
        let (a, reste) = self.0.split_at_checked(2)?;
        self.0 = reste;
        Some(u16::from_le_bytes(a.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        let (a, reste) = self.0.split_at_checked(4)?;
        self.0 = reste;
        Some(u32::from_le_bytes(a.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        let (a, reste) = self.0.split_at_checked(8)?;
        self.0 = reste;
        Some(u64::from_le_bytes(a.try_into().ok()?))
    }

    fn octets(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, reste) = self.0.split_at_checked(n)?;
        self.0 = reste;
        Some(a)
    }

    fn str(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        let b = self.octets(n)?;
        Some(String::from_utf8_lossy(b).into_owned())
    }
}

fn vers_ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().min(u64::MAX as u128) as u64)
}

fn depuis_ms(ms: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(ms)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Non-zero FNV-1a 64-bit hash used as an ETag so unchanged saves are not sent again.
fn calculer_etag(cle: &str, chemin: &str, quand_ms: u64, taille: u64, lieu: Option<&str>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mix(cle.as_bytes());
    mix(chemin.as_bytes());
    mix(&quand_ms.to_le_bytes());
    mix(&taille.to_le_bytes());
    if let Some(l) = lieu {
        mix(l.as_bytes());
    }
    if h == 0 { 1 } else { h }
}

/// Sanitised slot path sent over the wire: only `save[-work]/slot_XX/progress.sav`, never the user's directory path.
fn chemin_public(p: &Path) -> String {
    let dossier = if p.components().any(|c| c.as_os_str() == "save-work") {
        "save-work"
    } else {
        "save"
    };
    let slot = p
        .parent()
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "slot".to_string());
    let fichier = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "progress.sav".to_string());
    format!("{dossier}/{slot}/{fichier}")
}

/// Opaque slot key sent over the wire: distinguishes two profiles with the same `slot_00` without leaking local paths.
fn cle_publique(p: &Path) -> String {
    let id = identite_slot(p);
    let slot = p
        .parent()
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "slot".to_string());
    format!("{slot}#{:016x}", fnv1a(id.as_bytes()))
}

// ---------------------------------------------------------------------------
// Server (runs on the machine with Longshot; strictly read-only)
// ---------------------------------------------------------------------------

struct EtatServeur {
    dossier: Option<PathBuf>,
    fixe: Option<PathBuf>,
    dates: HashMap<PathBuf, u64>,
}

/// Read-only TCP server that exposes local Longshot saves to authenticated remote Lenses of Truth clients.
pub struct Serveur {
    adresse: SocketAddr,
    jeton: String,
    arret: Arc<AtomicBool>,
    clients: Arc<AtomicUsize>,
    etat: Arc<Mutex<EtatServeur>>,
}

impl Serveur {
    /// Starts listening on `ecoute` (e.g. `"0.0.0.0:24742"` or `"24742"`).
    /// If `jeton` is `None`, a random 128-bit pairing token is generated.
    pub fn demarrer(
        ecoute: &str,
        cat: Catalogue,
        dossier: Option<PathBuf>,
        fixe: Option<PathBuf>,
        jeton: Option<String>,
    ) -> Result<Self, String> {
        let jeton = match jeton
            .map(|j| j.trim().to_string())
            .filter(|j| !j.is_empty())
        {
            Some(j) => j,
            None => generer_jeton()?,
        };
        Self::demarrer_avec_timeout(ecoute, cat, dossier, fixe, jeton, TIMEOUT_LECTURE)
    }

    fn demarrer_avec_timeout(
        ecoute: &str,
        cat: Catalogue,
        dossier: Option<PathBuf>,
        fixe: Option<PathBuf>,
        jeton: String,
        timeout_lecture: Duration,
    ) -> Result<Self, String> {
        let cible = normaliser_ecoute(ecoute);
        let listener = TcpListener::bind(&cible).map_err(|e| format!("{cible} : {e}"))?;
        let adresse = listener.local_addr().map_err(|e| e.to_string())?;
        let _ = listener.set_nonblocking(true);
        let arret = Arc::new(AtomicBool::new(false));
        let clients = Arc::new(AtomicUsize::new(0));
        let etat = Arc::new(Mutex::new(EtatServeur {
            dossier,
            fixe,
            dates: HashMap::new(),
        }));
        let cat = Arc::new(cat);
        let jeton_partage = Arc::new(jeton.clone());
        let (arret_t, clients_t, etat_t) = (arret.clone(), clients.clone(), etat.clone());
        std::thread::spawn(move || {
            while !arret_t.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((flux, _)) => {
                        if clients_t.load(Ordering::Relaxed) >= CLIENTS_MAX {
                            drop(flux);
                            continue;
                        }
                        let (arret_c, clients_c, etat_c, cat_c, jeton_c) = (
                            arret_t.clone(),
                            clients_t.clone(),
                            etat_t.clone(),
                            cat.clone(),
                            jeton_partage.clone(),
                        );
                        clients_c.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            gerer_client(
                                flux,
                                &arret_c,
                                &etat_c,
                                &cat_c,
                                &jeton_c,
                                timeout_lecture,
                            );
                            clients_c.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        });
        Ok(Self {
            adresse,
            jeton,
            arret,
            clients,
            etat,
        })
    }

    pub fn adresse(&self) -> SocketAddr {
        self.adresse
    }

    pub fn jeton(&self) -> &str {
        &self.jeton
    }

    pub fn clients(&self) -> usize {
        self.clients.load(Ordering::Relaxed)
    }

    pub fn maj_dossier(&self, dossier: Option<PathBuf>) {
        if let Ok(mut e) = self.etat.lock() {
            e.dossier = dossier;
        }
    }

    pub fn arreter(&self) {
        self.arret.store(true, Ordering::Relaxed);
    }
}

impl Drop for Serveur {
    fn drop(&mut self) {
        self.arreter();
    }
}

fn gerer_client(
    mut flux: TcpStream,
    arret: &AtomicBool,
    etat: &Mutex<EtatServeur>,
    cat: &Catalogue,
    jeton_attendu: &str,
    timeout_lecture: Duration,
) {
    let _ = flux.set_nonblocking(false);
    let _ = flux.set_nodelay(true);
    let _ = flux.set_read_timeout(Some(timeout_lecture));
    let _ = flux.set_write_timeout(Some(timeout_lecture));

    // First frame must authenticate with the pairing token; invalid or missing token gets no reply.
    let Ok((genre, corps)) = lire_trame(&mut flux) else {
        return;
    };
    if genre != REQ_AUTH {
        return;
    }
    let mut r = Lecteur(&corps);
    let Some(jeton_recu) = r.str() else {
        return;
    };
    if !egal_temps_constant(jeton_recu.as_bytes(), jeton_attendu.as_bytes()) {
        return;
    }
    if ecrire_trame(&mut flux, RESP_OK, &[]).is_err() {
        return;
    }

    let mut inactifs: u8 = 0;
    while !arret.load(Ordering::Relaxed) {
        let (genre, corps) = match lire_trame(&mut flux) {
            Ok(t) => {
                inactifs = 0;
                t
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                inactifs += 1;
                if inactifs >= TIMEOUTS_INACTIFS_MAX {
                    break;
                }
                continue;
            }
            Err(_) => break,
        };
        let Some((resp_genre, resp_corps)) = traiter_requete(genre, &corps, etat, cat) else {
            break;
        };
        if ecrire_trame(&mut flux, resp_genre, &resp_corps).is_err() {
            break;
        }
    }
}

fn traiter_requete(
    genre: u8,
    corps: &[u8],
    etat: &Mutex<EtatServeur>,
    cat: &Catalogue,
) -> Option<(u8, Vec<u8>)> {
    if genre != REQ_ETAT {
        return Some(erreur_trame("requête inconnue"));
    }
    let mut r = Lecteur(corps);
    let slot_str = r.str()?;
    let etag_client = r.u64()?;
    let slot_filtre = (!slot_str.is_empty()).then_some(slot_str.as_str());

    // Copy config & cached caption dates under the lock, then perform all disk I/O without holding it.
    let (dossier, fixe, mut dates) = {
        let e = etat.lock().ok()?;
        (e.dossier.clone(), e.fixe.clone(), e.dates.clone())
    };

    let tous = match &fixe {
        Some(p) => vec![p.clone()],
        None => match &dossier {
            Some(d) => progress_dans(d),
            None => candidats(),
        },
    };

    let mut emplacements: Vec<Emplacement> = vec![];
    for p in &tous {
        let cle = cle_publique(p);
        let d = date_retenue_copie(&mut dates, p);
        match emplacements.iter_mut().find(|e| e.cle == cle) {
            Some(e) if d > e.date => {
                e.lieu = lieu_du_jeu(p, cat);
                e.chemin = PathBuf::from(chemin_public(p));
                e.date = d;
            }
            Some(_) => {}
            None => {
                let lieu = lieu_du_jeu(p, cat);
                emplacements.push(Emplacement {
                    cle,
                    chemin: PathBuf::from(chemin_public(p)),
                    date: d,
                    lieu,
                });
            }
        }
    }
    emplacements.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.chemin.cmp(&b.chemin)));

    let recent = if let Some(p) = &fixe {
        date(p).map(|(t, taille)| (p.clone(), t, taille))
    } else {
        let fichiers = match slot_filtre {
            Some(slot) => {
                let siens: Vec<PathBuf> = tous
                    .iter()
                    .filter(|p| cle_publique(p) == slot)
                    .cloned()
                    .collect();
                if siens.is_empty() { tous } else { siens }
            }
            None => tous,
        };
        fichiers
            .into_iter()
            .filter_map(|p| date(&p).map(|(t, taille)| (p, t, taille)))
            .max_by_key(|(p, t, _)| (date_retenue_copie(&mut dates, p), *t))
    };

    let couleur = couleur_profil();
    let save_info = recent.and_then(|(p, t, taille)| {
        let cle = cle_publique(&p);
        let chemin = chemin_public(&p);
        let quand_ms = vers_ms(t);
        let lieu = lieu_du_jeu(&p, cat);
        let etag = calculer_etag(&cle, &chemin, quand_ms, taille, lieu.as_deref());
        if etag == etag_client && etag_client != 0 {
            Some((etag, cle, chemin, quand_ms, lieu, None))
        } else {
            let octets = std::fs::read(&p).ok()?;
            // Validate before sending so a half-written save is never pushed to clients
            lire_save(&octets)?;
            Some((etag, cle, chemin, quand_ms, lieu, Some(octets)))
        }
    });

    // Briefly re-lock only to persist newly read caption dates
    if let Ok(mut e) = etat.lock() {
        e.dates.extend(dates);
    }

    let mut flags = 0u8;
    if couleur.is_some() {
        flags |= FLAG_COULEUR;
    }
    if let Some((_, _, _, _, _, ref octets)) = save_info {
        flags |= FLAG_SAVE;
        if octets.is_some() {
            flags |= FLAG_OCTETS;
        }
    }
    let mut out = Vec::with_capacity(256);
    out.push(flags);
    if let Some([r, g, b]) = couleur {
        out.extend_from_slice(&[r, g, b]);
    }
    if let Some((etag, cle, chemin, quand_ms, lieu, octets)) = save_info {
        out.extend_from_slice(&etag.to_le_bytes());
        pousser_str(&mut out, &cle);
        pousser_str(&mut out, &chemin);
        out.extend_from_slice(&quand_ms.to_le_bytes());
        pousser_str(&mut out, lieu.as_deref().unwrap_or(""));
        if let Some(bytes) = octets {
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(&bytes);
        }
    }
    let n = emplacements.len().min(u16::MAX as usize);
    out.extend_from_slice(&(n as u16).to_le_bytes());
    for emp in emplacements.iter().take(n) {
        pousser_str(&mut out, &emp.cle);
        pousser_str(&mut out, &emp.chemin.to_string_lossy());
        pousser_str(&mut out, emp.lieu.as_deref().unwrap_or(""));
        out.extend_from_slice(&emp.date.unwrap_or(0).to_le_bytes());
    }
    Some((RESP_ETAT, out))
}

fn date_retenue_copie(dates: &mut HashMap<PathBuf, u64>, p: &Path) -> Option<u64> {
    match date_vignette(p) {
        Some(d) => {
            dates.insert(p.to_path_buf(), d);
            Some(d)
        }
        None if p.with_file_name("caption.sav").is_file() => dates.get(p).copied(),
        None => None,
    }
}

fn erreur_trame(msg: &str) -> (u8, Vec<u8>) {
    let mut out = Vec::new();
    pousser_str(&mut out, msg);
    (RESP_ERR, out)
}

// ---------------------------------------------------------------------------
// Client (runs on the remote machine; strictly read-only)
// ---------------------------------------------------------------------------

/// Connection state of a network client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatutClient {
    Connexion,
    Connecte,
    Erreur(String),
}

/// Snapshot of a save fetched from the remote server.
#[derive(Clone)]
pub struct SaveDistante {
    pub cle: String,
    pub chemin: PathBuf,
    pub quand: SystemTime,
    pub save: Save,
    pub lieu: Option<String>,
}

struct EtatClient {
    statut: StatutClient,
    slot: Option<String>,
    etag: u64,
    revision: u64,
    save: Option<SaveDistante>,
    emplacements: Vec<Emplacement>,
    couleur_profil: Option<[u8; 3]>,
    premier_recu: bool,
    arret: bool,
}

/// Background TCP client that polls a `Serveur` without blocking the UI thread.
pub struct Client {
    adresse: String,
    partage: Arc<(Mutex<EtatClient>, Condvar)>,
}

impl Client {
    /// Starts a background polling client connected to `adresse` (port defaults to `PORT_DEFAUT`)
    /// authenticating with `jeton`.
    pub fn demarrer(adresse: String, jeton: String, slot: Option<String>) -> Self {
        let adresse = normaliser_adresse(&adresse);
        let jeton = jeton.trim().to_string();
        let partage = Arc::new((
            Mutex::new(EtatClient {
                statut: StatutClient::Connexion,
                slot,
                etag: 0,
                revision: 0,
                save: None,
                emplacements: vec![],
                couleur_profil: None,
                premier_recu: false,
                arret: false,
            }),
            Condvar::new(),
        ));
        let (addr_t, partage_t) = (adresse.clone(), partage.clone());
        std::thread::spawn(move || boucle_client(&addr_t, &jeton, &partage_t));
        Self { adresse, partage }
    }

    pub fn adresse(&self) -> &str {
        &self.adresse
    }

    pub fn statut(&self) -> StatutClient {
        self.partage
            .0
            .lock()
            .map_or(StatutClient::Connexion, |e| e.statut.clone())
    }

    pub fn couleur_profil(&self) -> Option<[u8; 3]> {
        self.partage.0.lock().ok().and_then(|e| e.couleur_profil)
    }

    pub fn emplacements(&self) -> Vec<Emplacement> {
        self.partage
            .0
            .lock()
            .map_or_else(|_| vec![], |e| e.emplacements.clone())
    }

    /// Updates the requested slot filter and wakes the background poller immediately.
    pub fn definir_slot(&self, slot: Option<String>) {
        if let Ok(mut e) = self.partage.0.lock()
            && e.slot != slot
        {
            e.slot = slot;
            e.etag = 0;
            self.partage.1.notify_all();
        }
    }

    /// Non-blocking check: returns `Some(save)` when a newer revision arrived from the server.
    pub fn prendre_si_nouveau(&self, derniere_rev: &mut u64) -> Option<Option<SaveDistante>> {
        let e = self.partage.0.lock().ok()?;
        if e.revision == *derniere_rev {
            return None;
        }
        *derniere_rev = e.revision;
        Some(e.save.clone())
    }

    /// Waits up to `timeout` for the first poll attempt to complete (used by `--une-fois`).
    pub fn attendre_premier(&self, timeout: Duration) {
        let Ok(e) = self.partage.0.lock() else {
            return;
        };
        let _ = self
            .partage
            .1
            .wait_timeout_while(e, timeout, |st| !st.premier_recu && !st.arret);
    }

    pub fn arreter(&self) {
        if let Ok(mut e) = self.partage.0.lock() {
            e.arret = true;
            self.partage.1.notify_all();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.arreter();
    }
}

fn connecter_et_authentifier(adresse: &str, jeton: &str) -> Result<TcpStream, String> {
    let addrs: Vec<SocketAddr> = adresse
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .collect();
    if addrs.is_empty() {
        return Err(t("adresse introuvable", "address not found").into());
    }
    let mut flux = None;
    let mut derniere = String::new();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
            Ok(s) => {
                let _ = s.set_nodelay(true);
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
                flux = Some(s);
                break;
            }
            Err(e) => derniere = e.to_string(),
        }
    }
    let mut flux = flux.ok_or(derniere)?;
    let mut corps = Vec::new();
    pousser_str(&mut corps, jeton);
    ecrire_trame(&mut flux, REQ_AUTH, &corps).map_err(|e| e.to_string())?;
    match lire_trame(&mut flux) {
        Ok((RESP_OK, _)) => Ok(flux),
        Ok(_) => Err(t("réponse inattendue du serveur", "unexpected server reply").into()),
        Err(_) => Err(t(
            "jeton refusé ou connexion fermée par le serveur",
            "token rejected or connection closed by server",
        )
        .into()),
    }
}

fn boucle_client(adresse: &str, jeton: &str, partage: &(Mutex<EtatClient>, Condvar)) {
    let mut flux: Option<TcpStream> = None;
    loop {
        let (slot, etag) = {
            let Ok(e) = partage.0.lock() else { return };
            if e.arret {
                return;
            }
            (e.slot.clone(), e.etag)
        };
        let resultat = interroger(adresse, jeton, &mut flux, slot.as_deref(), etag);
        {
            let Ok(mut e) = partage.0.lock() else { return };
            if e.arret {
                return;
            }
            e.premier_recu = true;
            match resultat {
                Ok(rep) => {
                    e.statut = StatutClient::Connecte;
                    e.couleur_profil = rep.couleur;
                    e.emplacements = rep.emplacements;
                    match rep.save {
                        ReponseSave::Aucune => {
                            if e.save.is_some() || e.etag != 0 {
                                e.save = None;
                                e.etag = 0;
                                e.revision += 1;
                            }
                        }
                        ReponseSave::Inchange => {}
                        ReponseSave::Nouvelle { etag, save } => {
                            e.etag = etag;
                            e.save = Some(save);
                            e.revision += 1;
                        }
                    }
                }
                Err(err) => {
                    flux = None;
                    e.statut = StatutClient::Erreur(err);
                }
            }
            let etag_apres = e.etag;
            partage.1.notify_all();
            let _ = partage
                .1
                .wait_timeout_while(e, Duration::from_millis(500), |st| {
                    !st.arret && st.etag == etag_apres && st.slot == slot
                });
        }
    }
}

enum ReponseSave {
    Aucune,
    Inchange,
    Nouvelle { etag: u64, save: SaveDistante },
}

struct ReponseEtat {
    couleur: Option<[u8; 3]>,
    save: ReponseSave,
    emplacements: Vec<Emplacement>,
}

fn interroger(
    adresse: &str,
    jeton: &str,
    flux: &mut Option<TcpStream>,
    slot: Option<&str>,
    etag: u64,
) -> Result<ReponseEtat, String> {
    if flux.is_none() {
        *flux = Some(connecter_et_authentifier(adresse, jeton)?);
    }
    let mut corps = Vec::new();
    pousser_str(&mut corps, slot.unwrap_or(""));
    corps.extend_from_slice(&etag.to_le_bytes());
    let res = {
        let s = flux.as_mut().unwrap();
        ecrire_trame(s, REQ_ETAT, &corps).and_then(|_| lire_trame(s))
    };
    // Retry once on a dropped persistent connection
    let (genre, resp) = match res {
        Ok(t) => t,
        Err(_) => {
            *flux = Some(connecter_et_authentifier(adresse, jeton)?);
            let s = flux.as_mut().unwrap();
            ecrire_trame(s, REQ_ETAT, &corps).map_err(|e| e.to_string())?;
            lire_trame(s).map_err(|e| e.to_string())?
        }
    };
    decoder_reponse_etat(genre, &resp)
}

fn decoder_reponse_etat(genre: u8, resp: &[u8]) -> Result<ReponseEtat, String> {
    let mut r = Lecteur(resp);
    if genre == RESP_ERR {
        return Err(r.str().unwrap_or_else(|| "erreur serveur".into()));
    }
    if genre != RESP_ETAT {
        return Err(t("réponse inattendue du serveur", "unexpected server reply").into());
    }
    let flags = r.u8().ok_or("réponse tronquée")?;
    let couleur = if flags & FLAG_COULEUR != 0 {
        let c = r.octets(3).ok_or("réponse tronquée")?;
        Some([c[0], c[1], c[2]])
    } else {
        None
    };
    let save = if flags & FLAG_SAVE != 0 {
        let nouvel_etag = r.u64().ok_or("réponse tronquée")?;
        let cle = r.str().ok_or("réponse tronquée")?;
        let chemin = PathBuf::from(r.str().ok_or("réponse tronquée")?);
        let quand = depuis_ms(r.u64().ok_or("réponse tronquée")?);
        let lieu_str = r.str().ok_or("réponse tronquée")?;
        let lieu = (!lieu_str.is_empty()).then_some(lieu_str);
        if flags & FLAG_OCTETS != 0 {
            let n = r.u32().ok_or("réponse tronquée")? as usize;
            let octets = r.octets(n).ok_or("réponse tronquée")?;
            let parsed = lire_save(octets)
                .ok_or_else(|| t("sauvegarde distante illisible", "unreadable remote save"))?;
            ReponseSave::Nouvelle {
                etag: nouvel_etag,
                save: SaveDistante {
                    cle,
                    chemin,
                    quand,
                    save: parsed,
                    lieu,
                },
            }
        } else {
            ReponseSave::Inchange
        }
    } else {
        ReponseSave::Aucune
    };
    let n_emp = r.u16().ok_or("réponse tronquée")? as usize;
    let mut emplacements = Vec::with_capacity(n_emp.min(64));
    for _ in 0..n_emp {
        let cle = r.str().ok_or("réponse tronquée")?;
        let chemin = PathBuf::from(r.str().ok_or("réponse tronquée")?);
        let lieu_str = r.str().ok_or("réponse tronquée")?;
        let lieu = (!lieu_str.is_empty()).then_some(lieu_str);
        let date_v = r.u64().ok_or("réponse tronquée")?;
        emplacements.push(Emplacement {
            cle,
            chemin,
            date: (date_v != 0).then_some(date_v),
            lieu,
        });
    }
    Ok(ReponseEtat {
        couleur,
        save,
        emplacements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charger_catalogue;
    use std::fs;

    fn ecrire_save_test(dossier: &Path, drapeau: u32, valeur: u32) -> PathBuf {
        const MAGIC: u32 = 0x0102_0304;
        const CLES_HASH: u32 = 0xA3DB_7114;
        const SECTION_CLES: u32 = 32;
        fs::create_dir_all(dossier).unwrap();
        let mut d = vec![0u8; 0x20];
        d[..4].copy_from_slice(&MAGIC.to_le_bytes());
        let table = [(0, 0), (drapeau, valeur), (0, SECTION_CLES), (CLES_HASH, 0)];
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
        d.extend(0u64.to_le_bytes());
        let p = dossier.join("progress.sav");
        fs::write(&p, d).unwrap();
        p
    }

    #[test]
    fn normalise_les_adresses() {
        assert_eq!(normaliser_adresse("192.168.1.42"), "192.168.1.42:24742");
        assert_eq!(normaliser_adresse("192.168.1.42:9000"), "192.168.1.42:9000");
        assert_eq!(normaliser_adresse("[::1]"), "[::1]:24742");
        assert_eq!(normaliser_adresse("[::1]:9000"), "[::1]:9000");
        assert_eq!(normaliser_adresse("::1"), "[::1]:24742");
        assert_eq!(normaliser_ecoute(""), "0.0.0.0:24742");
        assert_eq!(normaliser_ecoute("9000"), "0.0.0.0:9000");
        assert_eq!(normaliser_ecoute(":9000"), "0.0.0.0:9000");
        assert_eq!(normaliser_ecoute("127.0.0.1:0"), "127.0.0.1:0");
    }

    #[test]
    fn jeton_aleatoire_et_comparaison_constante() {
        let a = generer_jeton().unwrap();
        let b = generer_jeton().unwrap();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(egal_temps_constant(a.as_bytes(), a.as_bytes()));
        assert!(!egal_temps_constant(a.as_bytes(), b.as_bytes()));
        assert!(!egal_temps_constant(b"abc", b"abcd"));
    }

    #[test]
    fn chemin_et_cle_ne_fuitent_pas_le_chemin_local() {
        let p = Path::new(
            "/home/alice/.local/share/longshot/profiles/p1/saves/save-work/acc/slot_02/progress.sav",
        );
        let public = chemin_public(p);
        let cle = cle_publique(p);
        assert_eq!(public, "save-work/slot_02/progress.sav");
        assert!(!public.contains("alice"));
        assert!(!cle.contains("alice"));
        assert!(cle.starts_with("slot_02#"));
        // save and save-work of the same slot produce the same opaque key
        let p2 = Path::new(
            "/home/alice/.local/share/longshot/profiles/p1/saves/save/acc/slot_02/progress.sav",
        );
        assert_eq!(cle_publique(p), cle_publique(p2));
        // another profile gets a different opaque key
        let p3 = Path::new(
            "/home/alice/.local/share/longshot/profiles/p2/saves/save/acc/slot_02/progress.sav",
        );
        assert_ne!(cle_publique(p), cle_publique(p3));
    }

    #[test]
    fn serveur_refuse_silencieusement_sans_jeton_valide() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-reseau-auth");
        let _ = fs::remove_dir_all(&base);
        ecrire_save_test(&base.join("save/acc/slot_00"), 0x1111_1111, 1);

        let serveur = Serveur::demarrer(
            "127.0.0.1:0",
            charger_catalogue(None).unwrap(),
            Some(base.clone()),
            None,
            None,
        )
        .expect("serveur demarre");
        let addr = serveur.adresse();

        // 1. Wrong token: server sends zero bytes and closes the socket
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut corps = Vec::new();
        pousser_str(&mut corps, "mauvais-jeton");
        ecrire_trame(&mut s, REQ_AUTH, &corps).unwrap();
        let mut buf = [0u8; 16];
        assert_eq!(s.read(&mut buf).unwrap_or(0), 0);

        // 2. Skipping REQ_AUTH and sending REQ_ETAT directly: server sends zero bytes and closes
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut req = Vec::new();
        pousser_str(&mut req, "");
        req.extend_from_slice(&0u64.to_le_bytes());
        ecrire_trame(&mut s, REQ_ETAT, &req).unwrap();
        assert_eq!(s.read(&mut buf).unwrap_or(0), 0);

        serveur.arreter();
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn serveur_ferme_les_connexions_inactives() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-reseau-idle");
        let _ = fs::remove_dir_all(&base);
        ecrire_save_test(&base.join("save/acc/slot_00"), 0x1111_1111, 1);

        let serveur = Serveur::demarrer_avec_timeout(
            "127.0.0.1:0",
            charger_catalogue(None).unwrap(),
            Some(base.clone()),
            None,
            "jeton-test".into(),
            Duration::from_millis(60),
        )
        .expect("serveur demarre");
        let addr = serveur.adresse();

        // Connect, authenticate, then stay completely silent
        let mut s = connecter_et_authentifier(&addr.to_string(), "jeton-test").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut buf = [0u8; 8];
        // Server must close the connection after TIMEOUTS_INACTIFS_MAX timeouts (~180 ms)
        assert_eq!(s.read(&mut buf).unwrap_or(0), 0);

        serveur.arreter();
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn serveur_et_client_echangent_la_sauvegarde_et_les_emplacements() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-reseau");
        let _ = fs::remove_dir_all(&base);
        let slot0 = base.join("save/acc/slot_00");
        let slot1 = base.join("save/acc/slot_01");
        ecrire_save_test(&slot0, 0x1111_1111, 1);
        ecrire_save_test(&slot1, 0x1111_1111, 0);

        let cat = charger_catalogue(None).unwrap();
        let serveur = Serveur::demarrer("127.0.0.1:0", cat, Some(base.clone()), None, None)
            .expect("serveur demarre");
        let addr = serveur.adresse().to_string();
        let jeton = serveur.jeton().to_string();

        let client = Client::demarrer(addr, jeton, None);
        client.attendre_premier(Duration::from_secs(3));
        assert_eq!(client.statut(), StatutClient::Connecte);
        let emps = client.emplacements();
        assert_eq!(emps.len(), 2);
        // No full local path is leaked
        for emp in &emps {
            assert!(!emp.chemin.to_string_lossy().contains("test-reseau"));
            assert!(!emp.cle.contains("test-reseau"));
        }

        let mut rev = 0;
        let recu = client
            .prendre_si_nouveau(&mut rev)
            .expect("premiere revision")
            .expect("sauvegarde presente");
        assert!(rev > 0);
        assert!(recu.save.vals.contains_key(&0x1111_1111));
        assert!(!recu.chemin.to_string_lossy().contains("test-reseau"));

        // Second check without changes returns None
        assert!(client.prendre_si_nouveau(&mut rev).is_none());

        client.arreter();
        serveur.arreter();
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn suivi_distant_suit_les_emplacements_et_est_en_lecture_seule() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-reseau-suivi");
        let _ = fs::remove_dir_all(&base);
        let slot0 = base.join("save/acc/slot_00");
        let slot1 = base.join("save/acc/slot_01");
        ecrire_save_test(&slot0, 0x1111_1111, 0);
        ecrire_save_test(&slot1, 0x1111_1111, 1);

        let serveur = Serveur::demarrer(
            "127.0.0.1:0",
            charger_catalogue(None).unwrap(),
            Some(base.clone()),
            None,
            None,
        )
        .expect("serveur demarre");
        let addr = serveur.adresse().to_string();
        let jeton = serveur.jeton().to_string();

        let mut suivi = crate::Suivi::new(charger_catalogue(None).unwrap(), None);
        suivi.slot = None;
        suivi.connecter(Some((addr, jeton)));
        suivi
            .distant()
            .unwrap()
            .attendre_premier(Duration::from_secs(3));
        assert!(suivi.tick());
        let chemin = suivi.actuel.as_ref().unwrap().chemin.clone();
        // Network mode is strictly read-only
        assert!(suivi.cocher(0, &chemin).is_err());

        let emps = suivi.emplacements();
        assert_eq!(emps.len(), 2);

        // Switch explicitly to slot_00 and verify the remote client follows it
        let cle0 = emps
            .iter()
            .find(|e| e.chemin.ends_with("slot_00/progress.sav"))
            .unwrap()
            .cle
            .clone();
        suivi.definir_slot(Some(cle0));
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if suivi.tick()
                && suivi
                    .actuel
                    .as_ref()
                    .is_some_and(|e| e.chemin.ends_with("slot_00/progress.sav"))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(
            suivi
                .actuel
                .as_ref()
                .unwrap()
                .chemin
                .ends_with("slot_00/progress.sav")
        );

        suivi.connecter(None);
        serveur.arreter();
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn entrees_malveillantes_et_tronquees_ne_plantent_pas_le_client() {
        // 1. Wire framing: wrong magic, oversized frame, truncated header/body
        assert!(lire_trame(&mut &b"HTTP/1.1 200 OK"[..]).is_err());
        assert!(lire_trame(&mut &b"LOT1\x01"[..]).is_err());
        let mut trop_grand = b"LOT1\x01".to_vec();
        trop_grand.extend_from_slice(&((TAILLE_MAX as u32) + 1).to_le_bytes());
        assert!(lire_trame(&mut &trop_grand[..]).is_err());
        let mut tronque = b"LOT1\x01".to_vec();
        tronque.extend_from_slice(&100u32.to_le_bytes());
        tronque.extend_from_slice(&[0u8; 10]);
        assert!(lire_trame(&mut &tronque[..]).is_err());

        // 2. Truncated or garbage RESP_ETAT payloads at every prefix length
        let mut valide = vec![FLAG_SAVE | FLAG_OCTETS | FLAG_COULEUR, 1, 2, 3];
        valide.extend_from_slice(&42u64.to_le_bytes());
        pousser_str(&mut valide, "slot_00#0123456789abcdef");
        pousser_str(&mut valide, "save/slot_00/progress.sav");
        valide.extend_from_slice(&1000u64.to_le_bytes());
        pousser_str(&mut valide, "KokiriForest");
        // Garbage save bytes inside a valid frame
        let poubelle = vec![0xFFu8; 64];
        valide.extend_from_slice(&(poubelle.len() as u32).to_le_bytes());
        valide.extend_from_slice(&poubelle);
        valide.extend_from_slice(&0u16.to_le_bytes());
        for len in 0..=valide.len() {
            assert!(decoder_reponse_etat(RESP_ETAT, &valide[..len]).is_err());
        }

        // 3. Unknown response genre and huge slot count claim
        assert!(decoder_reponse_etat(99, &[]).is_err());
        let mut gros_slots = vec![0u8];
        gros_slots.extend_from_slice(&u16::MAX.to_le_bytes());
        assert!(decoder_reponse_etat(RESP_ETAT, &gros_slots).is_err());

        // 4. Hostile/garbage save payloads directly into lire_save
        for mauvais in [
            vec![],
            vec![0u8; 4],
            vec![0xFFu8; 128],
            // Valid magic, absurd header end & key offset
            {
                let mut d = vec![0u8; 0x30];
                d[0..4].copy_from_slice(&0x0102_0304u32.to_le_bytes());
                d[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
                d
            },
            {
                let mut d = vec![0u8; 0x30];
                d[0..4].copy_from_slice(&0x0102_0304u32.to_le_bytes());
                d[8..12].copy_from_slice(&0x30u32.to_le_bytes());
                d[0x20..0x24].copy_from_slice(&0u32.to_le_bytes());
                d[0x24..0x28].copy_from_slice(&32u32.to_le_bytes());
                d[0x28..0x2C].copy_from_slice(&0xA3DB_7114u32.to_le_bytes());
                d[0x2C..0x30].copy_from_slice(&u32::MAX.to_le_bytes());
                d
            },
        ] {
            assert!(lire_save(&mauvais).is_none());
        }
    }
}
