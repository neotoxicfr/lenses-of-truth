//! Network mode: share Longshot saves from the machine running the game (`Serveur`) and follow them live from
//! another machine (`Client`) over TCP, with no external dependencies.
//!
//! Framed binary protocol (`LOT1` + 1-byte type + 4-byte LE length + payload):
//! - `REQ_ETAT` (1): client sends optional slot filter and last `etag`; server replies with `RESP_ETAT` (1),
//!   omitting `progress.sav` bytes when `etag` still matches.
//! - `REQ_COCHER` (2): client asks to tick an item in edit mode; refused unless the server explicitly allows it.

use crate::{
    Catalogue, Emplacement, Save, candidats, cocher_fichier, couleur_profil, date, date_retenue,
    identite_slot, lieu_du_jeu, lire_save, normaliser_chemin, progress_dans, t,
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

const REQ_ETAT: u8 = 1;
const REQ_COCHER: u8 = 2;

const RESP_ETAT: u8 = 1;
const RESP_OK: u8 = 2;
const RESP_ERR: u8 = 3;

const FLAG_SAVE: u8 = 1 << 0;
const FLAG_OCTETS: u8 = 1 << 1;
const FLAG_EDITION: u8 = 1 << 2;
const FLAG_COULEUR: u8 = 1 << 3;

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

/// Non-zero FNV-1a 64-bit hash used as an ETag so unchanged saves are not sent again.
fn calculer_etag(chemin: &str, quand_ms: u64, taille: u64, lieu: Option<&str>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mix(chemin.as_bytes());
    mix(&quand_ms.to_le_bytes());
    mix(&taille.to_le_bytes());
    if let Some(l) = lieu {
        mix(l.as_bytes());
    }
    if h == 0 { 1 } else { h }
}

// ---------------------------------------------------------------------------
// Server (runs on the machine with Longshot)
// ---------------------------------------------------------------------------

struct EtatServeur {
    cat: Catalogue,
    dossier: Option<PathBuf>,
    fixe: Option<PathBuf>,
    edition: bool,
    dates: HashMap<PathBuf, u64>,
}

impl EtatServeur {
    fn tous_fichiers(&self) -> Vec<PathBuf> {
        match &self.fixe {
            Some(p) => vec![p.clone()],
            None => match &self.dossier {
                Some(d) => progress_dans(d),
                None => candidats(),
            },
        }
    }

    fn emplacements(&mut self) -> Vec<Emplacement> {
        let mut out: Vec<Emplacement> = vec![];
        for p in self.tous_fichiers() {
            let cle = identite_slot(&p);
            let d = date_retenue(&mut self.dates, &p);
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

    fn plus_recent(&mut self, slot_filtre: Option<&str>) -> Option<(PathBuf, SystemTime, u64)> {
        if let Some(p) = &self.fixe {
            return date(p).map(|(t, taille)| (p.clone(), t, taille));
        }
        let tous = self.tous_fichiers();
        let fichiers = match slot_filtre {
            Some(slot) => {
                let siens: Vec<PathBuf> = tous
                    .iter()
                    .filter(|p| identite_slot(p) == slot)
                    .cloned()
                    .collect();
                if siens.is_empty() { tous } else { siens }
            }
            None => tous,
        };
        fichiers
            .into_iter()
            .filter_map(|p| date(&p).map(|(t, taille)| (p, t, taille)))
            .max_by_key(|(p, t, _)| (date_retenue(&mut self.dates, p), *t))
    }
}

/// TCP server that exposes the local Longshot saves to remote Lenses of Truth clients.
pub struct Serveur {
    adresse: SocketAddr,
    arret: Arc<AtomicBool>,
    clients: Arc<AtomicUsize>,
    etat: Arc<Mutex<EtatServeur>>,
}

impl Serveur {
    /// Starts listening on `ecoute` (e.g. `"0.0.0.0:24742"` or `"24742"`).
    /// Editing is off unless `edition` is true.
    pub fn demarrer(
        ecoute: &str,
        cat: Catalogue,
        dossier: Option<PathBuf>,
        fixe: Option<PathBuf>,
        edition: bool,
    ) -> Result<Self, String> {
        let cible = normaliser_ecoute(ecoute);
        let listener = TcpListener::bind(&cible).map_err(|e| format!("{cible} : {e}"))?;
        let adresse = listener.local_addr().map_err(|e| e.to_string())?;
        let _ = listener.set_nonblocking(true);
        let arret = Arc::new(AtomicBool::new(false));
        let clients = Arc::new(AtomicUsize::new(0));
        let etat = Arc::new(Mutex::new(EtatServeur {
            cat,
            dossier,
            fixe,
            edition,
            dates: HashMap::new(),
        }));
        let (arret_t, clients_t, etat_t) = (arret.clone(), clients.clone(), etat.clone());
        std::thread::spawn(move || {
            while !arret_t.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((flux, _)) => {
                        if clients_t.load(Ordering::Relaxed) >= CLIENTS_MAX {
                            drop(flux);
                            continue;
                        }
                        let (arret_c, clients_c, etat_c) =
                            (arret_t.clone(), clients_t.clone(), etat_t.clone());
                        clients_c.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            gerer_client(flux, &arret_c, &etat_c);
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
            arret,
            clients,
            etat,
        })
    }

    pub fn adresse(&self) -> SocketAddr {
        self.adresse
    }

    pub fn clients(&self) -> usize {
        self.clients.load(Ordering::Relaxed)
    }

    pub fn maj_dossier(&self, dossier: Option<PathBuf>) {
        if let Ok(mut e) = self.etat.lock() {
            e.dossier = dossier;
        }
    }

    pub fn maj_edition(&self, edition: bool) {
        if let Ok(mut e) = self.etat.lock() {
            e.edition = edition;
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

fn gerer_client(mut flux: TcpStream, arret: &AtomicBool, etat: &Mutex<EtatServeur>) {
    let _ = flux.set_nonblocking(false);
    let _ = flux.set_nodelay(true);
    let _ = flux.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = flux.set_write_timeout(Some(Duration::from_secs(5)));
    while !arret.load(Ordering::Relaxed) {
        let (genre, corps) = match lire_trame(&mut flux) {
            Ok(t) => t,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => break,
        };
        let (resp_genre, resp_corps) = traiter_requete(genre, &corps, etat);
        if ecrire_trame(&mut flux, resp_genre, &resp_corps).is_err() {
            break;
        }
    }
}

fn traiter_requete(genre: u8, corps: &[u8], etat: &Mutex<EtatServeur>) -> (u8, Vec<u8>) {
    let mut r = Lecteur(corps);
    match genre {
        REQ_ETAT => {
            let Some(slot_str) = r.str() else {
                return erreur_trame("requête invalide");
            };
            let Some(etag_client) = r.u64() else {
                return erreur_trame("requête invalide");
            };
            let slot_filtre = (!slot_str.is_empty()).then_some(slot_str.as_str());
            let Ok(mut e) = etat.lock() else {
                return erreur_trame("erreur interne");
            };
            let edition = e.edition;
            let emplacements = e.emplacements();
            let recent = e.plus_recent(slot_filtre);
            let couleur = couleur_profil();
            let mut flags = 0u8;
            if edition {
                flags |= FLAG_EDITION;
            }
            if couleur.is_some() {
                flags |= FLAG_COULEUR;
            }
            // Prepare save payload if there is a readable save
            let save_info = recent.and_then(|(p, t, taille)| {
                let chemin_norm = normaliser_chemin(&p);
                let quand_ms = vers_ms(t);
                let lieu = lieu_du_jeu(&p, &e.cat);
                let etag = calculer_etag(&chemin_norm, quand_ms, taille, lieu.as_deref());
                if etag == etag_client && etag_client != 0 {
                    Some((etag, chemin_norm, quand_ms, lieu, None))
                } else {
                    let octets = std::fs::read(&p).ok()?;
                    // Validate before sending so a half-written save is never pushed to clients
                    lire_save(&octets)?;
                    Some((etag, chemin_norm, quand_ms, lieu, Some(octets)))
                }
            });
            drop(e);
            if let Some((_, _, _, _, ref octets)) = save_info {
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
            if let Some((etag, chemin_norm, quand_ms, lieu, octets)) = save_info {
                out.extend_from_slice(&etag.to_le_bytes());
                pousser_str(&mut out, &chemin_norm);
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
                pousser_str(&mut out, &normaliser_chemin(&emp.chemin));
                pousser_str(&mut out, emp.lieu.as_deref().unwrap_or(""));
                out.extend_from_slice(&emp.date.unwrap_or(0).to_le_bytes());
            }
            (RESP_ETAT, out)
        }
        REQ_COCHER => {
            let Some(index) = r.u32() else {
                return erreur_trame("requête invalide");
            };
            let Some(chemin_demande) = r.str() else {
                return erreur_trame("requête invalide");
            };
            let Ok(e) = etat.lock() else {
                return erreur_trame("erreur interne");
            };
            if !e.edition {
                return erreur_trame(t(
                    "la modification à distance est désactivée sur le serveur",
                    "remote editing is disabled on the server",
                ));
            }
            // Match the requested normalized path against currently known files
            let cible = e
                .tous_fichiers()
                .into_iter()
                .find(|p| normaliser_chemin(p) == chemin_demande);
            let Some(cible) = cible else {
                return erreur_trame(t(
                    "la sauvegarde affichée a changé depuis le clic",
                    "the save shown changed since the click",
                ));
            };
            match cocher_fichier(&e.cat, index as usize, &cible) {
                Ok(msg) => {
                    let mut out = Vec::new();
                    pousser_str(&mut out, &msg);
                    (RESP_OK, out)
                }
                Err(err) => erreur_trame(&err),
            }
        }
        _ => erreur_trame("requête inconnue"),
    }
}

fn erreur_trame(msg: &str) -> (u8, Vec<u8>) {
    let mut out = Vec::new();
    pousser_str(&mut out, msg);
    (RESP_ERR, out)
}

// ---------------------------------------------------------------------------
// Client (runs on the remote machine)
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
    edition_autorisee: bool,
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
    /// Starts a background polling client connected to `adresse` (port defaults to `PORT_DEFAUT`).
    pub fn demarrer(adresse: String, slot: Option<String>) -> Self {
        let adresse = normaliser_adresse(&adresse);
        let partage = Arc::new((
            Mutex::new(EtatClient {
                statut: StatutClient::Connexion,
                slot,
                etag: 0,
                revision: 0,
                save: None,
                emplacements: vec![],
                edition_autorisee: false,
                couleur_profil: None,
                premier_recu: false,
                arret: false,
            }),
            Condvar::new(),
        ));
        let (addr_t, partage_t) = (adresse.clone(), partage.clone());
        std::thread::spawn(move || boucle_client(&addr_t, &partage_t));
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

    pub fn edition_autorisee(&self) -> bool {
        self.partage.0.lock().is_ok_and(|e| e.edition_autorisee)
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

    /// Sends a tick request for item `k` on `chemin` to the server.
    pub fn cocher(&self, k: usize, chemin: &Path) -> Result<String, String> {
        let mut flux = connecter(&self.adresse)?;
        let mut corps = Vec::new();
        corps.extend_from_slice(&(k as u32).to_le_bytes());
        pousser_str(&mut corps, &normaliser_chemin(chemin));
        ecrire_trame(&mut flux, REQ_COCHER, &corps).map_err(|e| e.to_string())?;
        let (genre, resp) = lire_trame(&mut flux).map_err(|e| e.to_string())?;
        let mut r = Lecteur(&resp);
        let msg = r.str().unwrap_or_default();
        match genre {
            RESP_OK => {
                // Force an immediate refresh on the background poller
                if let Ok(mut e) = self.partage.0.lock() {
                    e.etag = 0;
                    self.partage.1.notify_all();
                }
                Ok(msg)
            }
            RESP_ERR => Err(msg),
            _ => Err(t("réponse inattendue du serveur", "unexpected server reply").into()),
        }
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

fn connecter(adresse: &str) -> Result<TcpStream, String> {
    let addrs: Vec<SocketAddr> = adresse
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .collect();
    if addrs.is_empty() {
        return Err(t("adresse introuvable", "address not found").into());
    }
    let mut derniere = String::new();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
            Ok(flux) => {
                let _ = flux.set_nodelay(true);
                let _ = flux.set_read_timeout(Some(Duration::from_secs(3)));
                let _ = flux.set_write_timeout(Some(Duration::from_secs(3)));
                return Ok(flux);
            }
            Err(e) => derniere = e.to_string(),
        }
    }
    Err(derniere)
}

fn boucle_client(adresse: &str, partage: &(Mutex<EtatClient>, Condvar)) {
    let mut flux: Option<TcpStream> = None;
    loop {
        let (slot, etag) = {
            let Ok(e) = partage.0.lock() else { return };
            if e.arret {
                return;
            }
            (e.slot.clone(), e.etag)
        };
        let resultat = interroger(adresse, &mut flux, slot.as_deref(), etag);
        {
            let Ok(mut e) = partage.0.lock() else { return };
            if e.arret {
                return;
            }
            e.premier_recu = true;
            match resultat {
                Ok(rep) => {
                    e.statut = StatutClient::Connecte;
                    e.edition_autorisee = rep.edition;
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
    edition: bool,
    couleur: Option<[u8; 3]>,
    save: ReponseSave,
    emplacements: Vec<Emplacement>,
}

fn interroger(
    adresse: &str,
    flux: &mut Option<TcpStream>,
    slot: Option<&str>,
    etag: u64,
) -> Result<ReponseEtat, String> {
    if flux.is_none() {
        *flux = Some(connecter(adresse)?);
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
            *flux = Some(connecter(adresse)?);
            let s = flux.as_mut().unwrap();
            ecrire_trame(s, REQ_ETAT, &corps).map_err(|e| e.to_string())?;
            lire_trame(s).map_err(|e| e.to_string())?
        }
    };
    let mut r = Lecteur(&resp);
    if genre == RESP_ERR {
        return Err(r.str().unwrap_or_else(|| "erreur serveur".into()));
    }
    if genre != RESP_ETAT {
        return Err(t("réponse inattendue du serveur", "unexpected server reply").into());
    }
    let flags = r.u8().ok_or("réponse tronquée")?;
    let edition = flags & FLAG_EDITION != 0;
    let couleur = if flags & FLAG_COULEUR != 0 {
        let c = r.octets(3).ok_or("réponse tronquée")?;
        Some([c[0], c[1], c[2]])
    } else {
        None
    };
    let save = if flags & FLAG_SAVE != 0 {
        let nouvel_etag = r.u64().ok_or("réponse tronquée")?;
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
    let mut emplacements = Vec::with_capacity(n_emp);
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
        edition,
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
    fn serveur_et_client_echangent_la_sauvegarde_et_les_emplacements() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-reseau");
        let _ = fs::remove_dir_all(&base);
        let slot0 = base.join("save/acc/slot_00");
        let slot1 = base.join("save/acc/slot_01");
        ecrire_save_test(&slot0, 0x1111_1111, 1);
        ecrire_save_test(&slot1, 0x1111_1111, 0);

        let cat = charger_catalogue(None).unwrap();
        let serveur = Serveur::demarrer("127.0.0.1:0", cat, Some(base.clone()), None, false)
            .expect("serveur demarre");
        let addr = serveur.adresse().to_string();

        let client = Client::demarrer(addr, None);
        client.attendre_premier(Duration::from_secs(3));
        assert_eq!(client.statut(), StatutClient::Connecte);
        assert!(!client.edition_autorisee());
        let emps = client.emplacements();
        assert_eq!(emps.len(), 2);

        let mut rev = 0;
        let recu = client
            .prendre_si_nouveau(&mut rev)
            .expect("premiere revision")
            .expect("sauvegarde presente");
        assert!(rev > 0);
        assert!(recu.save.vals.contains_key(&0x1111_1111));

        // Second check without changes returns None
        assert!(client.prendre_si_nouveau(&mut rev).is_none());

        // Remote editing refused when server has edition = false
        let err = client.cocher(0, &recu.chemin).unwrap_err();
        assert!(!err.is_empty());

        client.arreter();
        serveur.arreter();
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn suivi_distant_suit_les_emplacements_et_les_changements() {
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
            false,
        )
        .expect("serveur demarre");
        let addr = serveur.adresse().to_string();

        let mut suivi = crate::Suivi::new(charger_catalogue(None).unwrap(), None);
        suivi.slot = None;
        suivi.connecter(Some(addr));
        suivi
            .distant()
            .unwrap()
            .attendre_premier(Duration::from_secs(3));
        assert!(suivi.tick());
        assert!(suivi.actuel.is_some());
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
}
