//! lenses-of-truth-console: the progress of the most recent save, as text, redrawn in the terminal.
//! Usage: `lenses-of-truth-console [--une-fois] [--lignes N] [--save PATH/progress.sav] [--catalogue PATH] [--connect HOST[:PORT] --token SECRET] [--serve [ADDR] [--dossier PATH] [--token SECRET]]`
use lenses_of_truth::*;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const LARGEUR: usize = 118;
const LIGNES_A_FAIRE: usize = 25; // (default; --lignes N)

fn couper(t: &str, n: usize) -> String {
    if t.chars().count() <= n {
        t.to_string()
    } else {
        t.chars().take(n - 1).collect::<String>() + "…"
    }
}

fn barre(a: usize, b: usize) -> String {
    let plein = (a * 20).checked_div(b).unwrap_or(20);
    "█".repeat(plein) + &"░".repeat(20 - plein)
}

#[allow(clippy::too_many_arguments)]
fn afficher(
    cat: &Catalogue,
    p: &Path,
    quand: SystemTime,
    s: &Save,
    faits: &[bool],
    lieu: Option<&str>,
    recents: &[Recent],
    max_lignes: usize,
) -> String {
    let mut o = String::new();
    let stat = |n: &str| {
        cat.stats
            .get(n)
            .and_then(|h| s.vals.get(h))
            .copied()
            .unwrap_or(0)
    };
    let total = faits.iter().filter(|&&f| f).count();
    o += &format!(
        "Lenses of Truth · {} · {} {}\n",
        nom_slot(p),
        t("modifiée", "saved"),
        il_y_a(quand)
    );
    o += &format!(
        "{} {} ({} {}/4) · {} {} · {} {} · {} {}{}\n",
        t("Cœurs", "Hearts"),
        stat("PlayerStatus.MaxLife") / 4,
        t("fragments de cœur", "Pieces of Heart"),
        stat("PouchData.Obj_Heart_Piece.StockNum"),
        t("Magie :", "Magic:"),
        magie(stat("PlayerStatus.MPMax")),
        t("Crânes d'or", "Tokens"),
        stat("PouchData.Item_Token_Gold.StockNum"),
        t("Rubis", "Rupees"),
        stat("PlayerStatus.CurrentRupee"),
        lieu.map(|l| format!(" · {} {}", t("Lieu :", "Location:"), cat.nom_lieu(l)))
            .unwrap_or_default()
    );
    o += &format!(
        "Total {} {} {} ({} %)\n\n{}\n",
        total,
        t("sur", "of"),
        faits.len(),
        total * 100 / faits.len().max(1),
        t("Chapitres", "Chapters")
    );
    let mut par_ch = vec![(0, 0); cat.chapitres.len()];
    for (e, &f) in cat.elements.iter().zip(faits) {
        if let Some(c) = par_ch.get_mut(e.chapitre) {
            c.1 += 1;
            c.0 += f as usize;
        }
    }
    // the current chapter: the first one whose story is not finished
    let en_cours = (0..cat.chapitres.len())
        .find(|&i| {
            cat.elements
                .iter()
                .zip(faits)
                .any(|(e, &f)| e.chapitre == i && e.lieu == "Story" && !f)
        })
        .unwrap_or(cat.chapitres.len() - 1);
    for (i, &(a, b)) in par_ch.iter().enumerate() {
        let t = cat.chapitre(i);
        let marque = if i == en_cours {
            "▶"
        } else if a == b {
            "✓"
        } else {
            " "
        };
        o += &format!(
            " {} {:<34} {} {:>3}/{}\n",
            marque,
            couper(t, 34),
            barre(a, b),
            a,
            b
        );
    }
    if !recents.is_empty() {
        o += &format!("\n{}\n", t("Vient d'être fait", "Just done"));
        for r in recents.iter().rev().take(6) {
            o += &format!("  ✓ {}\n", couper(&r.texte(cat), LARGEUR - 4));
        }
    }
    o += &format!(
        "\n{} ({})\n",
        t(
            "À faire, des chapitres passés jusqu'au chapitre en cours",
            "To do, from past chapters up to the current one"
        ),
        cat.chapitre(en_cours)
    );
    let (mut lignes, mut reste, mut chap, mut lieu) = (0, 0, usize::MAX, String::new());
    let mut a_faire: Vec<&Element> = cat
        .elements
        .iter()
        .zip(faits)
        .filter(|(e, f)| !**f && e.chapitre <= en_cours)
        .map(|(e, _)| e)
        .collect();
    // per chapter, the story first, then location by location (catalogue order within a location)
    a_faire.sort_by_key(|e| {
        (
            e.chapitre,
            e.lieu != "Story" && e.lieu != "SideQuests",
            cat.nom_lieu(&e.lieu),
        )
    });
    for e in a_faire {
        if lignes >= max_lignes {
            reste += 1;
            continue;
        }
        if e.chapitre != chap {
            chap = e.chapitre;
            lieu.clear();
            o += &format!("  {}\n", cat.chapitre(chap));
            lignes += 1;
        }
        let nom_lieu = cat.nom_lieu(&e.lieu);
        let tete = if *nom_lieu != lieu {
            format!("{}{} ", nom_lieu, t(" :", ":"))
        } else {
            " ".repeat(nom_lieu.chars().count() + t(" : ", ": ").chars().count())
        };
        lieu = nom_lieu.to_string();
        // reward, conditions, detail on one line
        let [recompense, conditions, detail] = e.parties();
        let note: String = [
            (t("Récompense :", "Reward:"), recompense),
            (t("Conditions :", "Needs:"), conditions),
            ("", detail),
        ]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(n, v)| {
            if n.is_empty() {
                format!(" — {}", v)
            } else {
                format!(" — {} {}", n, v)
            }
        })
        .collect();
        o += &format!(
            "    {}\n",
            couper(&format!("{}{}{}", tete, e.nom(), note), LARGEUR - 4)
        );
        lignes += 1;
    }
    if reste > 0 {
        o += &format!("    … {} {}\n", reste, t("de plus", "more"));
    }
    let apres = cat
        .elements
        .iter()
        .zip(faits)
        .filter(|(e, f)| !**f && e.chapitre > en_cours)
        .count();
    o += &format!(
        "  {} {}\n",
        t(
            "Éléments des chapitres suivants :",
            "Items in later chapters:"
        ),
        apres
    );
    o
}

#[cfg(windows)]
fn preparer_console() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n: u32) -> *mut c_void;
        fn GetConsoleMode(h: *mut c_void, m: *mut u32) -> i32;
        fn SetConsoleMode(h: *mut c_void, m: u32) -> i32;
        fn SetConsoleOutputCP(cp: u32) -> i32;
    }
    // UTF-8 (accents, bars) and escape sequences (clearing the screen)
    unsafe {
        SetConsoleOutputCP(65001);
        let h = GetStdHandle(-11i32 as u32);
        let mut m = 0;
        if GetConsoleMode(h, &mut m) != 0 {
            SetConsoleMode(h, m | 0x0004);
        }
    }
}
#[cfg(not(windows))]
fn preparer_console() {}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let valeur_str = |nom: &str| {
        args.iter()
            .position(|a| a == nom)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let valeur = |nom: &str| valeur_str(nom).map(PathBuf::from);
    let drapeau_opt = |noms: &[&str]| {
        args.iter()
            .position(|a| noms.contains(&a.as_str()))
            .map(|i| {
                args.get(i + 1)
                    .filter(|v| !v.starts_with("--"))
                    .cloned()
                    .unwrap_or_default()
            })
    };
    let une_fois = args.iter().any(|a| a == "--une-fois");
    let fixe = valeur("--save");
    let max_lignes = valeur("--lignes")
        .and_then(|v| v.to_str()?.parse().ok())
        .unwrap_or(LIGNES_A_FAIRE);
    appliquer_langue();
    appliquer_coffres();
    let cat = charger_catalogue(valeur("--catalogue")).unwrap_or_else(|e| {
        eprintln!("{}", e);
        std::process::exit(2);
    });
    preparer_console();

    // Headless server mode: runs on the machine with Longshot (strictly read-only)
    if let Some(ecoute) = drapeau_opt(&["--serve", "--server"]) {
        let dossier = valeur("--dossier").or_else(lire_reglage_dossier);
        let jeton = valeur_str("--token").or_else(|| valeur_str("--jeton"));
        let serveur =
            reseau::Serveur::demarrer(&ecoute, cat, dossier, fixe, jeton).unwrap_or_else(|e| {
                eprintln!(
                    "{} {}",
                    t("Serveur impossible :", "Cannot start server:"),
                    e
                );
                std::process::exit(2);
            });
        let addr = serveur.adresse();
        println!(
            "Lenses of Truth · {} {} ({})",
            t("serveur en écoute sur", "server listening on"),
            addr,
            t("lecture seule", "read only")
        );
        if let Some(ip) = reseau::adresse_locale() {
            println!(
                "  {} {}:{}",
                t("Adresse réseau :", "Network address:"),
                ip,
                addr.port()
            );
        }
        println!(
            "  {} {}",
            t("Jeton d'appairage :", "Pairing token:"),
            serveur.jeton()
        );
        let _ = std::io::stdout().flush();
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    let mut suivi = Suivi::new(cat, fixe.clone());
    let cible = valeur_str("--connect").or_else(|| {
        if fixe.is_some() || args.iter().any(|a| a == "--local") {
            None
        } else {
            lire_reglage("serveur")
        }
    });
    if let Some(addr) = cible {
        let jeton = valeur_str("--token")
            .or_else(|| valeur_str("--jeton"))
            .unwrap_or_default();
        if jeton.trim().is_empty() {
            eprintln!(
                "{}",
                t(
                    "Jeton d'appairage requis : passe --token JETON (affiché par le serveur).",
                    "Pairing token required: pass --token SECRET (shown by the server)."
                )
            );
            std::process::exit(2);
        }
        suivi.connecter(Some((addr, jeton)));
        if une_fois && let Some(c) = suivi.distant() {
            c.attendre_premier(Duration::from_secs(5));
        }
    }

    loop {
        suivi.tick();
        match &suivi.actuel {
            None if une_fois => {
                if let Some(c) = suivi.distant()
                    && let reseau::StatutClient::Erreur(err) = c.statut()
                {
                    eprintln!(
                        "{} ({}) : {}",
                        t("connexion impossible", "connection failed"),
                        c.adresse(),
                        err
                    );
                    std::process::exit(1);
                }
                eprintln!(
                    "{}",
                    t(
                        "aucune sauvegarde lisible trouvée",
                        "no readable save found"
                    )
                );
                std::process::exit(1);
            }
            None => {
                let attente = match suivi.distant() {
                    Some(c) => match c.statut() {
                        reseau::StatutClient::Connexion => {
                            format!("{} {}…", t("Connexion à", "Connecting to"), c.adresse())
                        }
                        reseau::StatutClient::Connecte => format!(
                            "{} ({})…",
                            t(
                                "En attente d'une sauvegarde de Longshot",
                                "Waiting for a Longshot save"
                            ),
                            c.adresse()
                        ),
                        reseau::StatutClient::Erreur(err) => format!(
                            "{} ({}) : {}",
                            t("Erreur réseau", "Network error"),
                            c.adresse(),
                            err
                        ),
                    },
                    None => t(
                        "En attente d'une sauvegarde de Longshot…",
                        "Waiting for a Longshot save…",
                    )
                    .to_string(),
                };
                print!("\x1b[H\x1b[J{}", attente);
            }
            Some(e) => {
                let texte = afficher(
                    &suivi.cat,
                    &e.chemin,
                    e.quand,
                    &e.save,
                    &e.faits,
                    e.lieu.as_deref(),
                    &suivi.recents,
                    max_lignes,
                );
                if une_fois {
                    print!("{}", texte);
                    return;
                }
                // drawn over (cursor at the top, end of each line and bottom of the screen cleared): no flicker
                print!("\x1b[H{}\x1b[J", texte.replace('\n', "\x1b[K\n"));
            }
        }
        let _ = std::io::stdout().flush();
        std::thread::sleep(Duration::from_millis(500)); // (redrawn even without change: the « … ago » texts move on)
    }
}
