//! Lenses of Truth: a window that shows live the progress of the most recent Longshot save (read only unless the edit setting is on).
//! Usage: `lenses-of-truth [--save PATH/progress.sav] [--catalogue PATH] [--reglages] [--connect HOST[:PORT] --token SECRET] [--serve [ADDR] [--token SECRET]]`; the same as text: `lenses-of-truth-console`.
#![windows_subsystem = "windows"]

use eframe::egui::{self, Color32, RichText};
use lenses_of_truth::rangement::{Afficher, RECOMPENSES, ranger, sous_texte};
use lenses_of_truth::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod theme;

struct SaisieReglages {
    dossier: String,
    serveur: String, // remote server address (client mode)
    jeton: String,   // pairing token (client mode; kept in memory for this session only)
    ecoute: String,  // local port/address (server mode; never auto-started on next launch)
}

impl SaisieReglages {
    fn ouvrir(
        dossier: Option<&std::path::Path>,
        distant: Option<&str>,
        jeton: &str,
        ecoute: Option<u16>,
    ) -> Self {
        Self {
            dossier: dossier.map(|d| d.display().to_string()).unwrap_or_default(),
            serveur: distant
                .map(String::from)
                .or_else(|| lire_reglage("serveur"))
                .unwrap_or_default(),
            jeton: jeton.to_string(),
            ecoute: ecoute
                .map(|p| p.to_string())
                .unwrap_or_else(|| reseau::PORT_DEFAUT.to_string()),
        }
    }
}

struct Appli {
    suivi: Option<Suivi>,
    erreur: String,
    afficher: Afficher,    // Possible (default), Reste, Tout
    zone: Option<String>,  // the area chosen in the left column (None: all of them)
    suivre: bool,          // the list follows the area Link is in; choosing an area turns it off
    ouvert: Option<usize>, // the line opened in full (catalogue index)
    filtre: String,
    relu: Option<Instant>,
    reglages: Option<SaisieReglages>, // the settings window is open
    a_appliquer: Option<Option<PathBuf>>, // save folder chosen (None inside: found on its own)
    a_connecter: Option<Option<(String, String)>>, // remote (addr, token) chosen (None inside: back to local)
    a_servir: Option<Option<String>>, // local server bind address chosen (None inside: stop server)
    jeton_client: String,             // pairing token used by the current session's client
    slot_choisi: Option<Option<String>>, // slot picked at the top (None inside: the most recent), applied at the next frame
    message: String,
    fenetre: String,                // stored window place (« x,y,width,height,max »)
    fenetre_bouge: Option<Instant>, // the window moved: its place is stored one second later (not at every frame)
    maj: Arc<Mutex<EtatMaj>>, // a newer release found on GitHub at start (« maj » setting), and its download
    edition: bool, // a click on an item's mark changes the save (« edition » setting, off by default)
    a_cocher: Option<(usize, PathBuf)>, // item clicked in edit mode (catalogue index, save shown then), ticked at the next frame
    info: String,                       // what the last change did, or why it was refused
    recompenses: [bool; RECOMPENSES.len()], // the reward types listed (all ticked at start)
    serveur: Option<reseau::Serveur>,   // local TCP server when sharing saves on the network
    erreur_serveur: String,             // error message if starting the server failed
    catalogue_arg: Option<PathBuf>,
    fixe_arg: Option<PathBuf>,
}

/// Where the update stands: nothing (up to date, check off or failed quietly), a newer release, downloading, or an
/// error while replacing the program.
#[derive(Clone)]
enum EtatMaj {
    Rien,
    Dispo(lenses_of_truth::maj::Nouvelle),
    EnCours,
    Erreur(String),
}

impl eframe::App for Appli {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // read the save at most twice a second, and repaint at least as often (the « … ago » texts)
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let Appli {
            suivi,
            erreur,
            afficher,
            zone,
            suivre,
            ouvert,
            filtre,
            relu,
            reglages,
            a_appliquer,
            a_connecter,
            a_servir,
            jeton_client,
            slot_choisi,
            message,
            fenetre,
            fenetre_bouge,
            maj,
            edition,
            a_cocher,
            info,
            recompenses,
            serveur,
            erreur_serveur,
            catalogue_arg,
            fixe_arg,
        } = self;
        retenir_place(ui.ctx(), fenetre, fenetre_bouge);
        let Some(s) = suivi else {
            egui::CentralPanel::default_margins().show(ui, |ui| {
                ui.heading(t(
                    "Le catalogue est introuvable",
                    "The catalogue cannot be found",
                ));
                ui.label(erreur.as_str());
            });
            return;
        };
        // a folder chosen in the settings: store it, then read again right away
        if let Some(d) = a_appliquer.take() {
            *message = match ecrire_reglage_dossier(d.as_deref()) {
                Ok(()) => String::new(),
                Err(e) => format!(
                    "{} {}",
                    t("Réglage non enregistré :", "Setting not saved:"),
                    e
                ),
            };
            s.dossier = d;
            if let Some(srv) = serveur.as_ref() {
                srv.maj_dossier(s.dossier.clone());
            }
            *relu = None;
        }
        // client mode toggled in the settings: remember the address (never the token), then connect right away
        if let Some(cible) = a_connecter.take() {
            match cible {
                Some((addr, jeton)) => {
                    let normalise = reseau::normaliser_adresse(&addr);
                    if !normalise.is_empty() {
                        if let Err(e) = ecrire_reglage("serveur", &normalise) {
                            *message = format!(
                                "{} {}",
                                t("Réglage non enregistré :", "Setting not saved:"),
                                e
                            );
                        }
                        *serveur = None;
                        erreur_serveur.clear();
                        *jeton_client = jeton.clone();
                        s.connecter(Some((normalise, jeton)));
                    }
                }
                None => {
                    jeton_client.clear();
                    s.connecter(None);
                }
            }
            *relu = None;
        }
        // server mode toggled in the settings (this session only; never saved to start automatically)
        if let Some(ecoute) = a_servir.take() {
            let ecoute = ecoute.filter(|e| !e.trim().is_empty());
            *serveur = None;
            erreur_serveur.clear();
            if let Some(addr) = ecoute {
                match charger_catalogue(catalogue_arg.clone()).and_then(|c| {
                    reseau::Serveur::demarrer(&addr, c, s.dossier.clone(), fixe_arg.clone(), None)
                }) {
                    Ok(srv) => *serveur = Some(srv),
                    Err(e) => *erreur_serveur = e,
                }
            }
        }
        // a slot picked at the top: store it, then read again right away
        if let Some(c) = slot_choisi.take() {
            if let Err(e) = ecrire_reglage("slot", c.as_deref().unwrap_or_default()) {
                *message = format!(
                    "{} {}",
                    t("Réglage non enregistré :", "Setting not saved:"),
                    e
                );
            }
            s.definir_slot(c);
            *relu = None;
        }
        if relu.is_none_or(|t| t.elapsed() >= Duration::from_millis(500)) {
            s.tick();
            *relu = Some(Instant::now());
        }
        // an item clicked in edit mode: change the save, then it is read again
        if let Some((k, montre)) = a_cocher.take() {
            *info = s
                .cocher(k, &montre)
                .unwrap_or_else(|e| format!("{} {}", t("Non modifiée :", "Not changed:"), e));
            *relu = None;
        }
        let s: &Suivi = s;
        fenetre_reglages(
            ui.ctx(),
            reglages,
            edition,
            a_appliquer,
            a_connecter,
            a_servir,
            message,
            s.dossier.as_deref(),
            s.distant(),
            serveur.as_ref(),
            erreur_serveur,
        );
        let cat = &s.cat;
        let Some(e) = &s.actuel else {
            egui::CentralPanel::default_margins().show(ui, |ui| {
                ui.add_space(24.0);
                if let Some(client) = s.distant() {
                    ui.label(
                        RichText::new(match client.statut() {
                            reseau::StatutClient::Connexion => format!(
                                "{} {}…",
                                t("Connexion à", "Connecting to"),
                                client.adresse()
                            ),
                            reseau::StatutClient::Connecte => t(
                                "En attente d'une sauvegarde de Longshot…",
                                "Waiting for a Longshot save…",
                            )
                            .to_string(),
                            reseau::StatutClient::Erreur(_) => t(
                                "Serveur réseau inaccessible",
                                "Network server unreachable",
                            )
                            .to_string(),
                        })
                        .font(theme::titre(28.0)),
                    );
                    ui.add_space(8.0);
                    match client.statut() {
                        reseau::StatutClient::Connexion => {
                            ui.label(t(
                                "Connexion au serveur Lenses of Truth en cours…",
                                "Connecting to the Lenses of Truth server…",
                            ));
                        }
                        reseau::StatutClient::Connecte => {
                            ui.label(format!(
                                "{} {} — {}",
                                t("Connecté à", "Connected to"),
                                client.adresse(),
                                t(
                                    "aucune sauvegarde trouvée sur le serveur pour l'instant.",
                                    "no save found on the server yet."
                                )
                            ));
                        }
                        reseau::StatutClient::Erreur(err) => {
                            ui.label(
                                RichText::new(format!("{} : {err}", client.adresse()))
                                    .color(theme::ALERTE),
                            );
                            ui.label(t(
                                "Vérifie que le serveur tourne sur la machine avec Longshot et que l'adresse est correcte :",
                                "Check that the server is running on the machine with Longshot and that the address is right:",
                            ));
                        }
                    }
                } else {
                    ui.label(RichText::new(t("En attente d'une sauvegarde de Longshot…", "Waiting for a Longshot save…")).font(theme::titre(28.0)));
                    ui.add_space(8.0);
                    ui.label(match &s.dossier {
                        Some(d) => format!("{} {}", t("Aucune sauvegarde pour l'instant dans", "No save yet in"), d.display()),
                        None => t("Aucune sauvegarde trouvée dans les dossiers habituels de Longshot et de son lanceur.", "No save found in the usual Longshot and launcher folders.").into(),
                    });
                    if let Some(srv) = serveur.as_ref() {
                        ui.label(
                            RichText::new(texte_serveur(srv)).color(theme::SAUGE),
                        );
                    }
                    ui.label(t("Si tes sauvegardes sont ailleurs, indique leur dossier ou connecte-toi à un serveur :", "If your saves are somewhere else, point to their folder or connect to a server:"));
                }
                ui.add_space(6.0);
                if bouton_reglages(ui, true).clicked() {
                    *reglages = Some(SaisieReglages::ouvrir(
                        s.dossier.as_deref(),
                        s.distant().map(reseau::Client::adresse),
                        jeton_client,
                        serveur.as_ref().map(|srv| srv.adresse().port()),
                    ));
                }
            });
            return;
        };
        let en_cours = s.en_cours();
        // not done yet but feasible with the save (the double bar and the filter)
        let possibles: Vec<bool> = cat
            .elements
            .iter()
            .zip(&e.faits)
            .map(|(x, &f)| !f && faisable(x, &e.save))
            .collect();
        let total = e.faits.iter().filter(|&&f| f).count();
        let total_possible = possibles.iter().filter(|&&p| p).count();
        let n = e.faits.len().max(1);
        // the area Link is in (location of the save): the list can follow it
        let ici = e.lieu.as_deref();
        let rangement = ranger(
            cat,
            &e.faits,
            &possibles,
            en_cours,
            ici,
            *afficher,
            filtre,
            recompenses,
        );
        // the area shown: the one followed, or the one chosen (None: all of them)
        let choisie: Option<String> = if *suivre { ici } else { zone.as_deref() }.map(String::from);

        // the launcher's colour stripe
        egui::Panel::top("bande")
            .exact_size(6.0)
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ui, |ui| {
                let r = ui.max_rect();
                let l = r.width() / theme::BANDE.len() as f32;
                for (i, c) in theme::BANDE.iter().enumerate() {
                    let x = r.left() + i as f32 * l;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(x, r.top()),
                            egui::pos2(x + l + 1.0, r.bottom()),
                        ),
                        0.0,
                        *c,
                    );
                }
            });

        // header: the followed game, its counters, the overall progress
        let entete = egui::Frame::new()
            .fill(theme::FOND)
            .inner_margin(egui::Margin::symmetric(20, 8));
        egui::Panel::top("haut")
            .frame(entete)
            .show_separator_line(false)
            .show(ui, |ui| {
                // where the panel's content ends (a wrapping line's own width cannot be trusted for pushing to the right)
                let x_fin = ui.max_rect().right();
                ui.horizontal_wrapped(|ui| {
                    // one wrapping line: the chips go to the next line when the window is narrow
                    // the slot followed; a click lists the others to follow one of them, or the most recent again
                    ui.menu_button(
                        RichText::new(nom_slot(&e.chemin)).font(theme::titre(20.0)),
                        |ui| {
                            if ui
                                .selectable_label(
                                    s.slot.is_none(),
                                    t("La plus récente (automatique)", "Most recent (automatic)"),
                                )
                                .clicked()
                            {
                                *slot_choisi = Some(None);
                                ui.close();
                            }
                            ui.separator();
                            for emp in s.emplacements() {
                                let lieu = emp
                                    .lieu
                                    .as_deref()
                                    .map(|l| format!(" · {}", cat.nom_lieu(l)))
                                    .unwrap_or_default();
                                let quand = emp
                                    .date
                                    .map(|d| format!(" · {}", texte_date(d)))
                                    .unwrap_or_default();
                                let texte = format!("{}{lieu}{quand}", numero_slot(&emp.chemin));
                                if ui
                                    .selectable_label(
                                        s.slot.as_deref() == Some(emp.cle.as_str()),
                                        texte,
                                    )
                                    .on_hover_text(emp.chemin.display().to_string())
                                    .clicked()
                                {
                                    *slot_choisi = Some(Some(emp.cle));
                                    ui.close();
                                }
                            }
                        },
                    )
                    .response
                    .on_hover_text(t(
                        "Choisir la sauvegarde suivie",
                        "Choose the save to follow",
                    ));
                    ui.label(
                        RichText::new(format!("{} {}", t("sauvegardée", "saved"), il_y_a(e.quand)))
                            .color(theme::ATTENUE),
                    );
                    let pastille = |ui: &mut egui::Ui, nom: &str, valeur: String| {
                        egui::Frame::new()
                            .fill(theme::RELIEF)
                            .stroke(egui::Stroke::new(1.0, theme::BORD_RELIEF))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(8, 1))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(nom).color(theme::ATTENUE));
                                    ui.label(RichText::new(valeur).font(theme::fort(15.0)));
                                });
                            });
                    };
                    pastille(
                        ui,
                        t("Cœurs", "Hearts"),
                        format!(
                            "{}  +{}/4",
                            s.stat("PlayerStatus.MaxLife") / 4,
                            s.stat("PouchData.Obj_Heart_Piece.StockNum")
                        ),
                    );
                    pastille(
                        ui,
                        t("Magie", "Magic"),
                        magie(s.stat("PlayerStatus.MPMax")).to_string(),
                    );
                    pastille(
                        ui,
                        "Skulltulas",
                        format!("{}/100", s.stat("PouchData.Item_Token_Gold.StockNum")),
                    );
                    pastille(
                        ui,
                        t("Rubis", "Rupees"),
                        s.stat("PlayerStatus.CurrentRupee").to_string(),
                    );
                    if let Some(client) = s.distant() {
                        let couleur = match client.statut() {
                            reseau::StatutClient::Connecte => theme::SAUGE,
                            reseau::StatutClient::Connexion => theme::MOUTARDE,
                            reseau::StatutClient::Erreur(_) => theme::ALERTE,
                        };
                        let aide = match client.statut() {
                            reseau::StatutClient::Connecte => {
                                format!("{} {}", t("Connecté à", "Connected to"), client.adresse())
                            }
                            reseau::StatutClient::Connexion => format!(
                                "{} {}…",
                                t("Connexion à", "Connecting to"),
                                client.adresse()
                            ),
                            reseau::StatutClient::Erreur(err) => {
                                format!("{} : {err}", client.adresse())
                            }
                        };
                        egui::Frame::new()
                            .fill(theme::RELIEF)
                            .stroke(egui::Stroke::new(1.0, theme::BORD_RELIEF))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(8, 1))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("●").size(10.0).color(couleur));
                                    ui.label(
                                        RichText::new(t("Réseau", "Remote")).color(theme::ATTENUE),
                                    );
                                    ui.label(
                                        RichText::new(client.adresse()).font(theme::fort(15.0)),
                                    );
                                });
                            })
                            .response
                            .on_hover_text(aide);
                    } else if let Some(srv) = serveur.as_ref() {
                        let n = srv.clients();
                        let val = if n > 0 {
                            format!(":{} ({n})", srv.adresse().port())
                        } else {
                            format!(":{}", srv.adresse().port())
                        };
                        egui::Frame::new()
                            .fill(theme::RELIEF)
                            .stroke(egui::Stroke::new(1.0, theme::BORD_RELIEF))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(8, 1))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("●").size(10.0).color(theme::SAUGE));
                                    ui.label(
                                        RichText::new(t("Serveur", "Server")).color(theme::ATTENUE),
                                    );
                                    ui.label(RichText::new(val).font(theme::fort(15.0)));
                                });
                            })
                            .response
                            .on_hover_text(texte_serveur(srv));
                    }
                    bandeau_maj(ui, maj);
                    // the place and the gear, pushed to the right when they fit on the line
                    let lieu = e.lieu.as_deref().map(|l| cat.nom_lieu(l).to_owned());
                    let mesure = |ui: &egui::Ui, t: &str, f: egui::FontId| {
                        ui.painter()
                            .layout_no_wrap(t.to_owned(), f, theme::CREME)
                            .size()
                            .x
                    };
                    let mot = t("Lieu", "Location");
                    let largeur = 34.0
                        + lieu.as_ref().map_or(0.0, |l| {
                            mesure(ui, mot, egui::FontId::proportional(15.0))
                                + mesure(ui, l, theme::fort(15.0))
                                + 3.0 * ui.spacing().item_spacing.x
                        });
                    let reste = x_fin - ui.cursor().left() - largeur - 12.0;
                    if reste > 0.0 {
                        ui.add_space(reste.min(x_fin - ui.min_rect().left()));
                    } else {
                        // no room on this line: the place and the gear go together to the next one
                        ui.end_row();
                    }
                    if let Some(l) = &lieu {
                        ui.label(RichText::new(mot).color(theme::ATTENUE));
                        ui.label(RichText::new(l.as_str()).font(theme::fort(15.0)));
                    }
                    if bouton_reglages(ui, false)
                        .on_hover_text(t(
                            "Réglages : dossier des sauvegardes, réseau, langue",
                            "Settings: save folder, network, language",
                        ))
                        .clicked()
                    {
                        *reglages = Some(SaisieReglages::ouvrir(
                            s.dossier.as_deref(),
                            s.distant().map(reseau::Client::adresse),
                            jeton_client,
                            serveur.as_ref().map(|srv| srv.adresse().port()),
                        ));
                    }
                });
                ui.add_space(6.0);
                // the overall bar; its legend (done, feasible now, not yet) in its empty part, else under it
                let r = barre_double(ui, total, total_possible, n, 22.0);
                legende_barre(
                    ui,
                    r,
                    r.left() + r.width() * (total + total_possible) as f32 / n as f32,
                    &[
                        (
                            theme::profil(),
                            format!("{} {} ({} %)", total, t("faits", "done"), total * 100 / n),
                        ),
                        (
                            theme::MOUTARDE,
                            format!(
                                "{} {}",
                                total_possible,
                                t("possibles maintenant", "feasible now")
                            ),
                        ),
                        (
                            theme::FILET,
                            format!(
                                "{} {} · {} {}",
                                n - total - total_possible,
                                t("pas encore", "not yet"),
                                n,
                                t("en tout", "in all")
                            ),
                        ),
                    ],
                );
            });

        let colonne = egui::Frame::new()
            .fill(theme::PANNEAU)
            // at the top, the same margin as the centre card's frame: the switch lines up with the top of the card
            .inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 16,
                bottom: 16,
            });
        egui::Panel::left("zones")
            .default_size(340.0)
            .resizable(true)
            .frame(colonne)
            .show_separator_line(false)
            .show(ui, |ui| {
                // what was just done, always in view at the bottom of the column (nothing until something is done after opening)
                if !s.recents.is_empty() {
                    egui::Panel::bottom("recents")
                        .frame(egui::Frame::new().inner_margin(egui::Margin {
                            left: 0,
                            right: 0,
                            top: 8,
                            bottom: 0,
                        }))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(t("VIENT D'ÊTRE FAIT", "JUST DONE"))
                                    .font(theme::titre(12.0))
                                    .extra_letter_spacing(1.0)
                                    .color(theme::ATTENUE),
                            );
                            for r in s.recents.iter().rev().take(5) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("✓").color(theme::SAUGE));
                                    ui.label(r.texte(cat));
                                });
                            }
                        });
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // the title, and the switch that makes the list follow the area Link is in (choosing an area turns it off)
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t("ZONES", "AREAS"))
                                    .font(theme::titre(12.0))
                                    .extra_letter_spacing(1.0)
                                    .color(theme::ATTENUE),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let r = ui.add_sized(
                                        [92.0, 28.0],
                                        egui::Button::new("").selected(*suivre),
                                    );
                                    peindre_bouton(
                                        ui,
                                        &r,
                                        Marque::Rond,
                                        t("Suivre", "Follow"),
                                        false,
                                    );
                                    if r.on_hover_text(t(
                                        "La liste suit la zone où est Link",
                                        "The list follows the area Link is in",
                                    ))
                                    .clicked()
                                    {
                                        *suivre = !*suivre;
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);
                        if ligne_menu(
                            ui,
                            choisie.is_none(),
                            t("Toutes les zones", "All areas"),
                            (total, total_possible, n),
                            false,
                            false,
                            false,
                        )
                        .clicked()
                        {
                            *suivre = false;
                            *zone = None;
                        }
                        for (k, z) in rangement.zones.iter().enumerate() {
                            if ligne_menu(
                                ui,
                                choisie.as_deref() == Some(z.cle),
                                cat.nom_lieu(z.cle),
                                (z.faits, z.possibles, z.total),
                                ici == Some(z.cle),
                                true,
                                k % 2 == 1,
                            )
                            .clicked()
                            {
                                *suivre = false;
                                *zone = Some(z.cle.to_string());
                            }
                        }
                    });
            });

        // in the centre: a dark rounded card edged with a 2 px line in the profile colour, filling the whole height
        let cadre = egui::Frame::new().fill(theme::PANNEAU).inner_margin(10);
        egui::CentralPanel::default_margins().frame(cadre).show(ui, |ui| {
            let haut = ui.available_height();
            egui::Frame::new().fill(theme::FOND).stroke(egui::Stroke::new(2.0, theme::profil())).corner_radius(14).inner_margin(egui::Margin::symmetric(20, 12)).show(ui, |ui| {
                // the frame's own margins and stroke (12 + 12 + 2 + 2) are not part of the content height
                ui.set_min_size(egui::vec2(ui.available_width(), haut - 28.0));
                let recherche = |ui: &mut egui::Ui, filtre: &mut String| {
                    ui.add_sized([260.0, 30.0], egui::TextEdit::singleline(filtre).hint_text(t("Chercher un objet, un lieu…", "Search an item, a place…")).align(egui::Align2::LEFT_CENTER));
                };
                // the four buttons stay together on one line
                let boutons = |ui: &mut egui::Ui, afficher: &mut Afficher, recompenses: &mut [bool; RECOMPENSES.len()]| {
                    for (v, nom, aide) in [
                        (Afficher::Possible, t("Possible", "Feasible"), t("Ce que la sauvegarde permet de faire maintenant", "What the save lets you do now")),
                        (Afficher::Reste, t("Reste", "Left"), t("Tout ce qui n'est pas fait", "Everything not done")),
                        (Afficher::Tout, t("Tout", "All"), t("Tout le jeu, fait compris", "The whole game, done included")),
                    ] {
                        let actif = *afficher == v;
                        let r = ui.add_sized([96.0, 30.0], egui::Button::new("").selected(actif));
                        peindre_bouton(ui, &r, if actif { Marque::Coche } else { Marque::Rien }, nom, false);
                        if r.on_hover_text(aide).clicked() {
                            *afficher = v;
                        }
                    }
                    // the reward filter: a box per type, all ticked at start; the button says « ✓ Rewards filter » or « Rewards filter 6/8 »
                    let coches = recompenses.iter().filter(|&&c| c).count();
                    let (marque, texte) = if coches == recompenses.len() {
                        (Marque::Coche, t("Filtre récompenses", "Rewards filter").to_string())
                    } else {
                        (Marque::Rien, format!("{} {coches}/{}", t("Filtre récompenses", "Rewards filter"), recompenses.len()))
                    };
                    let (bouton, _) = egui::containers::menu::MenuButton::from_button(egui::Button::new("").min_size(egui::vec2(190.0, 30.0)))
                        .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
                        .ui(ui, |ui| {
                            for (k, (_, fr, en)) in RECOMPENSES.iter().enumerate() {
                                case_a_cocher(ui, &mut recompenses[k], t(fr, en));
                            }
                        });
                    peindre_bouton(ui, &bouton, marque, &texte, true);
                    bouton.on_hover_text(t("Ne lister que certains types de récompense", "List only some reward types"));
                };
                // 260 (search) + 3 x 96 + 156 (buttons) + the gaps: when there is no room, the search goes on its own line above
                if ui.available_width() >= 260.0 + 96.0 * 3.0 + 190.0 + 5.0 * 8.0 {
                    ui.horizontal(|ui| {
                        recherche(ui, filtre);
                        ui.add_space(12.0);
                        boutons(ui, afficher, recompenses);
                    });
                } else {
                    recherche(ui, filtre);
                    ui.horizontal(|ui| boutons(ui, afficher, recompenses));
                }
                if *edition && !info.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(info.as_str()).color(theme::MOUTARDE));
                }
                ui.add_space(4.0);
                ui.separator();
                let montrees: Vec<_> = rangement.zones.iter().filter(|z| !z.lignes.is_empty() && choisie.as_deref().is_none_or(|c| c == z.cle)).collect();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if rangement.histoire.is_empty() && montrees.is_empty() {
                        ui.label(if !filtre.is_empty() { t("Rien ne correspond.", "Nothing matches.") } else if *afficher == Afficher::Possible { t("Rien de faisable ici pour l'instant.", "Nothing feasible here yet.") } else { t("Tout est fait ici.", "Everything is done here.") });
                    }
                    // one line of the list; a click opens it in full, a click on the mark of a feasible line ticks it in edit mode
                    let mut ligne = |ui: &mut egui::Ui, i: usize, rang: usize| {
                        let x = &cat.elements[i];
                        let cochable = *edition
                            && s.distant().is_none()
                            && !e.faits[i]
                            && possibles[i]
                            && !x.effets.is_empty();
                        let (clic, sur_marque) = ligne_objet(ui, x, i, e.faits[i], possibles[i], *ouvert == Some(i), cochable, rang);
                        if sur_marque {
                            *a_cocher = Some((i, e.chemin.clone()));
                        } else if clic {
                            *ouvert = if *ouvert == Some(i) { None } else { Some(i) };
                        }
                    };
                    let titre = |ui: &mut egui::Ui, nom: &str, ici_la: bool, compte: String| {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let mut job = egui::text::LayoutJob::default();
                            job.append(nom, 0.0, egui::TextFormat::simple(theme::titre(18.0), theme::CREME));
                            ui.label(job);
                            if ici_la {
                                tete(ui, theme::MOUTARDE, 16.0).on_hover_text(t("Link est ici", "Link is here"));
                            }
                            if !compte.is_empty() {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(compte).size(14.0).color(theme::ATTENUE));
                                });
                            }
                        });
                    };
                    // the next story steps first
                    if !rangement.histoire.is_empty() {
                        titre(ui, t("Histoire", "Story"), false, t("la suite", "what is next").into());
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (rang, &i) in rangement.histoire.iter().enumerate() {
                            ligne(ui, i, rang);
                        }
                        ui.spacing_mut().item_spacing.y = 6.0;
                    }
                    // then each area, its lines grouped by kind
                    for z in montrees {
                        let compte = format!("{} {} · {}/{} {}", z.possibles, t("possibles", "feasible"), z.faits, z.total, t("faits", "done"));
                        titre(ui, cat.nom_lieu(z.cle), ici == Some(z.cle), compte);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (k, &i) in z.lignes.iter().enumerate() {
                            let x = &cat.elements[i];
                            if k == 0 || cat.elements[z.lignes[k - 1]].genre != x.genre {
                                ui.add_space(4.0);
                                ui.label(RichText::new(x.nom_genre()).font(theme::fort(13.0)).color(theme::SABLE));
                                // a thin rule under the kind's heading, as wide as the lines
                                let (filet, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
                                ui.painter().rect_filled(filet, 0.0, theme::FILET);
                            }
                            ligne(ui, i, k);
                        }
                        ui.spacing_mut().item_spacing.y = 6.0;
                    }
                });
            });
        });
    }
}

/// Stores the window's place and size (« fenetre » setting) one second after its last move; minimised to
/// the taskbar, nothing changes (its place means nothing).
fn retenir_place(ctx: &egui::Context, fenetre: &mut String, bouge: &mut Option<Instant>) {
    let (exterieur, interieur, contenu, max, reduite) = ctx.input(|i| {
        (
            i.viewport().outer_rect,
            i.viewport().inner_rect,
            i.content_rect(),
            i.viewport().maximized,
            i.viewport().minimized,
        )
    });
    // Wayland tells no window position (both rects are None): keep the size, and 0,0 as the place, which
    // Wayland ignores when the window opens (the compositor places it)
    let (coin, taille) = match (exterieur, interieur) {
        (Some(e), Some(r)) => (e.min, r.size()),
        _ => (egui::Pos2::ZERO, contenu.size()),
    };
    if reduite == Some(true) || (max == Some(true) && fenetre.ends_with(",1")) {
        return; // minimised, or already noted as maximised
    }
    let place = format!(
        "{:.0},{:.0},{:.0},{:.0},{}",
        coin.x,
        coin.y,
        taille.x,
        taille.y,
        (max == Some(true)) as u8
    );
    if place == *fenetre {
        *bouge = None;
        return;
    }
    match bouge {
        None => *bouge = Some(Instant::now()),
        Some(t) if t.elapsed() >= Duration::from_secs(1) => {
            // maximised: keep the previous place (where it will come back), only note « max »
            let place = if max == Some(true) {
                let avant: Vec<&str> = fenetre.split(',').collect();
                if avant.len() >= 4 {
                    format!("{},1", avant[..4].join(","))
                } else {
                    place
                }
            } else {
                place
            };
            if ecrire_reglage("fenetre", &place).is_ok() {
                *fenetre = place;
            }
            *bouge = None;
        }
        Some(_) => {}
    }
}

/// The « Settings » button, with a drawn gear (the fonts' ⚙ is a colour emoji, badly aligned).
fn bouton_reglages(ui: &mut egui::Ui, avec_texte: bool) -> egui::Response {
    // the gear alone (header), or with the word after it (the waiting screen): room for it, spaces before the word
    let r = if avec_texte {
        ui.add(
            egui::Button::new(RichText::new(format!(
                "      {}",
                t("Réglages", "Settings")
            )))
            .min_size(egui::vec2(0.0, 32.0)),
        )
    } else {
        ui.add(egui::Button::new("").min_size(egui::vec2(34.0, 30.0)))
    };
    // gear: a ring and eight teeth, left of the text (or centred), in the text colour
    let c = if avec_texte {
        egui::pos2(r.rect.left() + 23.0, r.rect.center().y)
    } else {
        r.rect.center()
    };
    let p = ui.painter();
    let trait_ = egui::Stroke::new(2.0, theme::CREME);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        let d = egui::vec2(a.cos(), a.sin());
        p.line_segment(
            [c + d * 5.5, c + d * 8.0],
            egui::Stroke::new(2.6, theme::CREME),
        );
    }
    p.circle_stroke(c, 5.0, trait_);
    p.circle_filled(c, 1.8, theme::CREME);
    r
}

/// A newer release: its version and a button, « Update » (the Windows program, the AppImage: downloaded, checked,
/// put in place, started again) or « Download » (the release page, for .deb, .rpm or a build).
fn bandeau_maj(ui: &mut egui::Ui, maj: &Arc<Mutex<EtatMaj>>) {
    let etat = maj.lock().map(|e| e.clone()).unwrap_or(EtatMaj::Rien);
    match etat {
        EtatMaj::Rien => return,
        EtatMaj::Dispo(n) => {
            let remplacer = matches!(n.moyen, lenses_of_truth::maj::Moyen::Remplacer(_));
            if ui
                .button(if remplacer {
                    t("Mettre à jour", "Update")
                } else {
                    t("Télécharger", "Download")
                })
                .clicked()
            {
                if remplacer {
                    *maj.lock().unwrap() = EtatMaj::EnCours;
                    let (maj, ctx, n) = (maj.clone(), ui.ctx().clone(), n.clone());
                    std::thread::spawn(move || match lenses_of_truth::maj::appliquer(&n) {
                        Ok(programme) => {
                            let _ = std::process::Command::new(programme).spawn();
                            std::process::exit(0);
                        }
                        Err(e) => {
                            *maj.lock().unwrap() = EtatMaj::Erreur(e);
                            ctx.request_repaint();
                        }
                    });
                } else {
                    lenses_of_truth::maj::ouvrir(&n.page);
                }
            }
            ui.label(
                RichText::new(format!("{} {}", t("Version", "Version"), n.version))
                    .font(theme::fort(15.0))
                    .color(theme::MOUTARDE),
            );
            ui.label(RichText::new(t("disponible :", "available:")).color(theme::ATTENUE));
        }
        EtatMaj::EnCours => {
            ui.spinner();
            ui.label(RichText::new(t("Mise à jour…", "Updating…")).color(theme::ATTENUE));
        }
        EtatMaj::Erreur(e) => {
            ui.label(
                RichText::new(t("Mise à jour impossible", "Update failed")).color(theme::MOUTARDE),
            )
            .on_hover_text(e);
        }
    }
    ui.add_space(12.0);
}

/// Human-readable server listening status (includes detected LAN IP when available).
fn texte_serveur(srv: &reseau::Serveur) -> String {
    let port = srv.adresse().port();
    let clients = srv.clients();
    let cible = match reseau::adresse_locale() {
        Some(ip) => format!("{ip}:{port}"),
        None => srv.adresse().to_string(),
    };
    if anglais() {
        format!(
            "Sharing saves on {cible} ({clients} client{})",
            if clients == 1 { "" } else { "s" }
        )
    } else {
        format!(
            "Partage actif sur {cible} ({clients} client{})",
            if clients > 1 { "s" } else { "" }
        )
    }
}

/// The settings window: language, edit mode, updates, network mode (client or server), and save folder.
#[allow(clippy::too_many_arguments)]
fn fenetre_reglages(
    ctx: &egui::Context,
    saisie: &mut Option<SaisieReglages>,
    edition: &mut bool,
    a_appliquer: &mut Option<Option<PathBuf>>,
    a_connecter: &mut Option<Option<(String, String)>>,
    a_servir: &mut Option<Option<String>>,
    message: &str,
    actuel: Option<&std::path::Path>,
    distant: Option<&reseau::Client>,
    serveur: Option<&reseau::Serveur>,
    erreur_serveur: &str,
) {
    let Some(champs) = saisie else { return };
    let mut ouverte = true;
    let mut fermer = false;
    egui::Window::new(RichText::new(t("Réglages", "Settings")).font(theme::titre(20.0))).open(&mut ouverte).collapsible(false).resizable(false).default_width(560.0).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).frame(egui::Frame::window(&ctx.global_style()).fill(theme::FOND).stroke(egui::Stroke::new(2.0, theme::profil())).inner_margin(24)).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(640.0).auto_shrink([false, true]).show(ui, |ui| {
        // the language: Auto (the Longshot launcher's, else the system's), French or English; applied at once
        ui.label(RichText::new(t("LANGUE", "LANGUAGE")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        let actuelle = lire_reglage("langue").unwrap_or_else(|| "auto".into());
        ui.horizontal(|ui| {
            for (code, nom) in [("auto", t("Auto (lanceur, sinon système)", "Auto (launcher, else system)")), ("fr", "Français"), ("en", "English")] {
                if ui.add(egui::Button::new(nom).selected(actuelle == code).min_size(egui::vec2(0.0, 30.0))).clicked() && actuelle != code {
                    let _ = ecrire_reglage("langue", if code == "auto" { "" } else { code });
                    appliquer_langue();
                }
            }
        });
        ui.add_space(18.0);
        // what chests hold: said by default; hidden, a chest shows by its place alone (applied at once)
        ui.label(RichText::new(t("COFFRES", "CHESTS")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        let mut contenu = coffres_ouverts();
        if ui
            .checkbox(&mut contenu, t("Montrer ce que contiennent les coffres", "Show what chests hold"))
            .on_hover_text(t("Ce que chaque coffre contient dans le jeu d'origine. Décoché : un coffre se montre par son seul emplacement, pour ne pas le savoir à l'avance (ni lire autre chose que son contenu avec un randomizer).", "What each chest holds in the original game. Off: a chest shows by its place alone, so you don't know in advance (nor read the wrong thing with a randomizer)."))
            .changed()
        {
            let _ = ecrire_reglage("coffres", if contenu { "" } else { "non" });
            appliquer_coffres();
        }
        ui.add_space(18.0);
        // edit mode: off by default, the window stays read only
        ui.label(RichText::new(t("MODIFIER LA SAUVEGARDE", "CHANGE THE SAVE")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        if ui
            .checkbox(edition, t("Un clic sur la marque d'une ligne faisable la coche dans la sauvegarde", "A click on a feasible line's mark ticks it in the save"))
            .on_hover_text(t("Seulement jeu fermé. Cocher une ligne fait ce que le jeu ferait : la récompense ou le contenu donné, et ce qui en dépend avance. Pas de retour arrière. Une copie de la sauvegarde d'avant est gardée à chaque fois, dans le dossier lenses-of-truth-copies à côté des réglages.", "Only with the game closed. Ticking a line does what the game would: the reward or content is given, and what depends on it moves on. There is no going back. A copy of the save from before is kept each time, in the lenses-of-truth-copies folder next to the settings."))
            .changed()
        {
            let _ = ecrire_reglage("edition", if *edition { "1" } else { "" });
        }
        if distant.is_some() && *edition {
            ui.label(
                RichText::new(t(
                    "Le mode réseau est en lecture seule.",
                    "Network mode is read only.",
                ))
                .size(13.5)
                .color(theme::ATTENUE),
            );
        }
        ui.add_space(18.0);
        // updates: one look at GitHub at start (on unless the « maj=non » setting turns it off)
        ui.label(RichText::new(t("MISES À JOUR", "UPDATES")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        let mut chercher = lire_reglage("maj").as_deref() != Some("non");
        if ui
            .checkbox(&mut chercher, t("Chercher une nouvelle version au démarrage", "Look for a new version at start"))
            .on_hover_text(t("Une seule demande à GitHub, à l'ouverture de la fenêtre.", "A single request to GitHub, when the window opens."))
            .changed()
        {
            let _ = ecrire_reglage("maj", if chercher { "" } else { "non" });
        }
        ui.add_space(18.0);
        // network mode: client (connect to machine with Longshot) or server (share saves read-only on the LAN)
        ui.label(RichText::new(t("RÉSEAU", "NETWORK")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        ui.label(
            RichText::new(t(
                "Client (machine distante) : suivre en lecture seule un serveur Lenses of Truth :",
                "Client (remote machine): follow a Lenses of Truth server (read only):",
            ))
            .color(theme::ATTENUE),
        );
        ui.add_space(4.0);
        ui.add_sized(
            [520.0, 30.0],
            egui::TextEdit::singleline(&mut champs.serveur)
                .hint_text(format!("Ex. : 192.168.1.42:{}", reseau::PORT_DEFAUT))
                .align(egui::Align2::LEFT_CENTER),
        );
        ui.add_space(4.0);
        ui.add_sized(
            [520.0, 30.0],
            egui::TextEdit::singleline(&mut champs.jeton)
                .hint_text(t(
                    "Jeton d'appairage affiché par le serveur",
                    "Pairing token shown by the server",
                ))
                .align(egui::Align2::LEFT_CENTER),
        );
        if let Some(c) = distant {
            let (texte_statut, couleur_statut) = match c.statut() {
                reseau::StatutClient::Connecte => (
                    format!("{} {}", t("Connecté à", "Connected to"), c.adresse()),
                    theme::SAUGE,
                ),
                reseau::StatutClient::Connexion => (
                    format!("{} {}…", t("Connexion à", "Connecting to"), c.adresse()),
                    theme::MOUTARDE,
                ),
                reseau::StatutClient::Erreur(err) => (
                    format!("{} ({}) : {err}", t("Erreur", "Error"), c.adresse()),
                    theme::ALERTE,
                ),
            };
            ui.label(RichText::new(texte_statut).size(14.0).color(couleur_statut));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let saisie_ok = !champs.serveur.trim().is_empty() && !champs.jeton.trim().is_empty();
            if ui
                .add_enabled(saisie_ok, egui::Button::new(t("Connecter", "Connect")))
                .clicked()
            {
                *a_connecter = Some(Some((
                    champs.serveur.trim().to_string(),
                    champs.jeton.trim().to_string(),
                )));
                fermer = true;
            }
            if distant.is_some()
                && ui
                    .button(t("Revenir en local", "Switch to local"))
                    .clicked()
            {
                *a_connecter = Some(None);
                fermer = true;
            }
        });
        if distant.is_none() {
            ui.add_space(12.0);
            ui.label(
                RichText::new(t(
                    "Serveur (machine avec Longshot) : partager en lecture seule pour cette session :",
                    "Server (machine with Longshot): share read only for this session:",
                ))
                .color(theme::ATTENUE),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(
                    [200.0, 30.0],
                    egui::TextEdit::singleline(&mut champs.ecoute)
                        .hint_text(reseau::PORT_DEFAUT.to_string())
                        .align(egui::Align2::LEFT_CENTER),
                );
                if serveur.is_some() {
                    if ui
                        .button(t("Arrêter le serveur", "Stop server"))
                        .clicked()
                    {
                        *a_servir = Some(None);
                    }
                } else if ui
                    .button(t("Démarrer le serveur", "Start server"))
                    .clicked()
                {
                    let port = champs.ecoute.trim();
                    let cible = if port.is_empty() {
                        reseau::PORT_DEFAUT.to_string()
                    } else {
                        port.to_string()
                    };
                    *a_servir = Some(Some(cible));
                }
            });
            if let Some(srv) = serveur {
                ui.label(RichText::new(texte_serveur(srv)).size(14.0).color(theme::SAUGE));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t("Jeton :", "Token:"))
                            .size(14.0)
                            .color(theme::ATTENUE),
                    );
                    let mut jeton_affiche = srv.jeton().to_string();
                    ui.add_sized(
                        [340.0, 28.0],
                        egui::TextEdit::singleline(&mut jeton_affiche)
                            .align(egui::Align2::LEFT_CENTER),
                    );
                });
            } else if !erreur_serveur.is_empty() {
                ui.label(RichText::new(erreur_serveur).size(14.0).color(theme::ALERTE));
            }
        }
        ui.add_space(18.0);
        ui.label(RichText::new(t("DOSSIER DES SAUVEGARDES", "SAVE FOLDER")).font(theme::titre(12.0)).extra_letter_spacing(1.0).color(theme::ATTENUE));
        ui.add_space(4.0);
        ui.label(
            RichText::new(match actuel {
                Some(d) => format!("{} {}", t("Actuellement :", "Now:"), d.display()),
                None if cfg!(windows) => t("Actuellement : détection automatique (%APPDATA%\\Longshot et les profils du lanceur)", "Now: found on its own (%APPDATA%\\Longshot and the launcher's profiles)").into(),
                None => t("Actuellement : détection automatique (~/.local/share/longshot et les profils du lanceur)", "Now: found on its own (~/.local/share/longshot and the launcher's profiles)").into(),
            })
            .color(theme::ATTENUE),
        );
        ui.add_space(8.0);
        let exemple = if cfg!(windows) {
            t("Ex. : C:\\Jeux\\LongshotLauncher\\profiles\\default\\saves", "E.g. C:\\Games\\LongshotLauncher\\profiles\\default\\saves")
        } else {
            t("Ex. : /home/moi/.local/share/longshot/profiles/default/saves", "E.g. /home/me/.local/share/longshot/profiles/default/saves")
        };
        ui.add_sized([520.0, 30.0], egui::TextEdit::singleline(&mut champs.dossier).hint_text(exemple).align(egui::Align2::LEFT_CENTER));
        let chemin = PathBuf::from(champs.dossier.trim());
        let trouvees = if champs.dossier.trim().is_empty() { 0 } else { progress_dans(&chemin).len() };
        ui.add_space(4.0);
        ui.label(
            RichText::new(if champs.dossier.trim().is_empty() {
                t("Colle le chemin du dossier où sont tes sauvegardes (celui qui contient « save » ou les dossiers slot_…).", "Paste the path of the folder that holds your saves (the one with « save » or the slot_… folders).").to_string()
            } else if trouvees == 0 {
                t("Aucune sauvegarde (progress.sav dans un dossier slot_…) trouvée dans ce dossier.", "No save (progress.sav in a slot_… folder) in this folder.").to_string()
            } else {
                if anglais() { format!("{} slot{} found in this folder.", trouvees, if trouvees > 1 { "s" } else { "" }) } else { format!("{} emplacement{} trouvé{} dans ce dossier.", trouvees, if trouvees > 1 { "s" } else { "" }, if trouvees > 1 { "s" } else { "" }) }
            })
            .size(14.0)
            .color(if trouvees > 0 { theme::SAUGE } else { theme::ATTENUE }),
        );
        if !message.is_empty() {
            ui.label(RichText::new(message).size(14.0).color(theme::MOUTARDE));
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(trouvees > 0, egui::Button::new(t("Utiliser ce dossier", "Use this folder"))).clicked() {
                *a_appliquer = Some(Some(chemin));
                fermer = true;
            }
            if ui.button(t("Détection automatique", "Find it on its own")).clicked() {
                *a_appliquer = Some(None);
                fermer = true;
            }
        });
        });
    });
    if !ouverte || fermer {
        *saisie = None;
    }
}

/// A double progress bar: in front, what is done (profile colour, sage when all is done); behind,
/// longer, what is done or feasible now (mustard, like the dots); the rest of the track, what is not feasible yet.
/// Returns its rectangle.
/// The mark of the area Link is in: a head and shoulders, drawn in `couleur`, `h` px high (no font has one Inter and
/// egui's fallbacks share).
fn tete(ui: &mut egui::Ui, couleur: Color32, h: f32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(h * 0.9, h), egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    p.circle_filled(egui::pos2(c.x, rect.top() + h * 0.3), h * 0.24, couleur);
    let epaules = egui::Rect::from_min_max(
        egui::pos2(c.x - h * 0.42, rect.top() + h * 0.6),
        egui::pos2(c.x + h * 0.42, rect.bottom()),
    );
    p.rect_filled(
        epaules,
        egui::CornerRadius {
            nw: (h * 0.4) as u8,
            ne: (h * 0.4) as u8,
            sw: 1,
            se: 1,
        },
        couleur,
    );
    r
}

fn barre_double(
    ui: &mut egui::Ui,
    faits: usize,
    faisables: usize,
    total: usize,
    hauteur: f32,
) -> egui::Rect {
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), hauteur),
        egui::Sense::hover(),
    );
    let p = ui.painter();
    let arrondi = (hauteur / 2.0).min(6.0);
    let part = |n: usize| {
        egui::Rect::from_min_size(
            r.min,
            egui::vec2(r.width() * n as f32 / total.max(1) as f32, hauteur),
        )
    };
    p.rect_filled(r, arrondi, theme::PUITS);
    if faisables > 0 {
        p.rect_filled(part(faits + faisables), arrondi, theme::MOUTARDE);
    }
    if faits > 0 {
        p.rect_filled(
            part(faits),
            arrondi,
            if faits == total {
                theme::SAUGE
            } else {
                theme::profil()
            },
        );
    }
    r
}

/// The legend of a bar: a swatch and a text per item. Right-aligned in the empty part of the bar (after `fin_utile`, the x
/// where its colours stop) when it fits there, else on a line under the bar, so it never lies across two colours.
fn legende_barre(ui: &mut egui::Ui, r: egui::Rect, fin_utile: f32, items: &[(Color32, String)]) {
    let police = egui::FontId::proportional(13.0);
    let galleys: Vec<_> = items
        .iter()
        .map(|(_, t)| {
            ui.painter()
                .layout_no_wrap(t.clone(), police.clone(), theme::CREME)
        })
        .collect();
    let (pastille, ecart, marge) = (9.0, 22.0, 10.0);
    let largeur: f32 = galleys
        .iter()
        .map(|g| pastille + 5.0 + g.size().x)
        .sum::<f32>()
        + ecart * (items.len() as f32 - 1.0);
    if r.right() - marge - largeur < fin_utile + marge {
        // not enough room in the empty part: one line under the bar
        ui.horizontal(|ui| {
            for (c, texte) in items {
                ui.label(RichText::new("■").size(12.0).color(*c));
                ui.label(RichText::new(texte.as_str()).size(13.0));
                ui.add_space(10.0);
            }
        });
        return;
    }
    let (mut x, cy) = (r.right() - marge - largeur, r.center().y);
    let p = ui.painter();
    for ((c, _), g) in items.iter().zip(galleys) {
        p.rect_filled(
            egui::Rect::from_center_size(
                egui::pos2(x + pastille / 2.0, cy),
                egui::vec2(pastille, pastille),
            ),
            2.0,
            *c,
        );
        x += pastille + 5.0;
        let w = g.size().x;
        p.galley(egui::pos2(x, cy - g.size().y / 2.0), g, theme::CREME);
        x += w + ecart;
    }
}

/// A check box drawn the same whether ticked or not: a rounded square (with a tick inside when ticked) and the text, on the
/// height of the line. The whole row is clickable.
fn case_a_cocher(ui: &mut egui::Ui, coche: &mut bool, texte: &str) {
    let g = ui.painter().layout_no_wrap(
        texte.to_owned(),
        egui::FontId::proportional(15.0),
        theme::CREME,
    );
    let (r, mut reponse) = ui.allocate_exact_size(
        egui::vec2(18.0 + 8.0 + g.size().x, 24.0),
        egui::Sense::click(),
    );
    if reponse.clicked() {
        *coche = !*coche;
        reponse.mark_changed();
    }
    let p = ui.painter();
    if reponse.hovered() {
        p.rect_filled(r.expand2(egui::vec2(4.0, 0.0)), 4.0, theme::CHOISI);
    }
    let c = egui::pos2(r.left() + 9.0, r.center().y);
    let boite = egui::Rect::from_center_size(c, egui::vec2(16.0, 16.0));
    p.rect_stroke(
        boite,
        3.0,
        egui::Stroke::new(1.5, theme::CONTOUR_BOUTON),
        egui::StrokeKind::Inside,
    );
    if *coche {
        p.add(egui::Shape::line(
            vec![
                c + egui::vec2(-4.0, 0.5),
                c + egui::vec2(-1.2, 3.5),
                c + egui::vec2(4.5, -3.5),
            ],
            egui::Stroke::new(2.0, theme::MOUTARDE),
        ));
    }
    p.galley(
        egui::pos2(r.left() + 26.0, r.center().y - g.size().y / 2.0),
        g,
        theme::CREME,
    );
}

/// What a button shows before its text.
enum Marque {
    Rien,
    Coche,
    Rond,
}

/// Paints, centred in a button's rectangle and on its height: an optional mark (drawn, not a font glyph), the text and an
/// optional arrow, as one group.
fn peindre_bouton(ui: &egui::Ui, r: &egui::Response, marque: Marque, texte: &str, fleche: bool) {
    let p = ui.painter();
    let g = p.layout_no_wrap(
        texte.to_owned(),
        egui::FontId::proportional(15.0),
        theme::CREME,
    );
    let m = match &marque {
        Marque::Rien => 0.0,
        Marque::Coche | Marque::Rond => 12.0,
    };
    let avant = if m > 0.0 { m + 6.0 } else { 0.0 };
    let apres = if fleche { 10.0 + 8.0 } else { 0.0 };
    let mut x = r.rect.center().x - (avant + g.size().x + apres) / 2.0;
    let cy = r.rect.center().y;
    let trait_ = egui::Stroke::new(2.0, theme::CREME);
    match marque {
        Marque::Rien => {}
        Marque::Coche => {
            let c = egui::pos2(x + 6.0, cy);
            p.add(egui::Shape::line(
                vec![
                    c + egui::vec2(-5.0, 0.5),
                    c + egui::vec2(-1.5, 4.0),
                    c + egui::vec2(5.5, -4.0),
                ],
                trait_,
            ));
        }
        Marque::Rond => {
            let c = egui::pos2(x + 6.0, cy);
            p.circle_stroke(c, 5.5, egui::Stroke::new(1.6, theme::CREME));
            p.circle_filled(c, 2.0, theme::CREME);
        }
    }
    x += avant;
    let w = g.size().x;
    p.galley(egui::pos2(x, cy - g.size().y / 2.0), g, theme::CREME);
    if fleche {
        let c = egui::pos2(x + w + 10.0 + 4.0, cy);
        p.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(-4.0, -2.0),
                c + egui::vec2(4.0, -2.0),
                c + egui::vec2(0.0, 3.0),
            ],
            theme::CREME,
            egui::Stroke::NONE,
        ));
    }
}

/// A line of the left column, like the launcher's settings menu: brown background when it is chosen, the counts on
/// the right (done/total, then +feasible in mustard), and, when `barre`, a thin double bar below. One mark at most after
/// the title: ✓ when everything is done, else « here » when Link is in this area. `part` = done, feasible not done yet, total.
fn ligne_menu(
    ui: &mut egui::Ui,
    choisi: bool,
    titre: &str,
    part: (usize, usize, usize),
    ici: bool,
    barre: bool,
    alt: bool,
) -> egui::Response {
    let (faits, possibles, total) = part;
    let fini = faits == total && total > 0;
    let fond = if choisi {
        // clearly lighter than the 7 % shading, with the accent edge below
        Color32::from_rgb(0x4d, 0x3a, 0x2b)
    } else if alt {
        // every other area a shade lighter (7 %), as the lines of the list
        Color32::from_white_alpha(18)
    } else {
        Color32::TRANSPARENT
    };
    let r = egui::Frame::new()
        .fill(fond)
        // the edge is always there (transparent when not chosen), so nothing moves when an area is chosen
        .stroke(egui::Stroke::new(
            2.0,
            if choisi {
                theme::profil()
            } else {
                Color32::TRANSPARENT
            },
        ))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // the counts first, on the right; the title takes the rest of the room and is cut (« … ») if too long
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // done (sage) / feasible (mustard) / all, as the bar shows them
                    let police = egui::TextStyle::Body.resolve(ui.style());
                    let mut compte = egui::text::LayoutJob::default();
                    for (bout, couleur) in [
                        (faits.to_string(), theme::SAUGE),
                        ("/".to_string(), theme::ATTENUE),
                        (possibles.to_string(), theme::MOUTARDE),
                        (format!("/{total}"), theme::ATTENUE),
                    ] {
                        compte.append(
                            &bout,
                            0.0,
                            egui::TextFormat::simple(police.clone(), couleur),
                        );
                    }
                    ui.label(compte);
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        // (the head's room on every row, so the names stay aligned)
                        if ici && !fini {
                            tete(ui, theme::MOUTARDE, 14.0)
                                .on_hover_text(t("Link est ici", "Link is here"));
                        } else {
                            ui.add_space(14.0 * 0.9 + ui.spacing().item_spacing.x);
                        }
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            titre,
                            0.0,
                            egui::TextFormat::simple(
                                theme::fort(15.0),
                                if fini { theme::SAUGE } else { theme::CREME },
                            ),
                        );
                        if fini {
                            job.append(
                                "  ✓",
                                0.0,
                                egui::TextFormat::simple(theme::fort(13.0), theme::SAUGE),
                            );
                        }
                        ui.add(egui::Label::new(job).truncate());
                    });
                });
            });
            if barre {
                barre_double(ui, faits, possibles, total, 5.0);
            }
        });
    ui.add_space(2.0);
    ui.interact(
        r.response.rect,
        r.response.id.with("clic"),
        egui::Sense::click(),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One line of the list: the mark (done ✓, feasible ●, not yet a padlock), the name, and under it ONE line of text (what is
/// missing, what it gives, the detail) cut with « … »; opened (`ouvert`), the text wraps in full.
/// Returns (the line was clicked, the click was on the mark of a line that can be ticked in the save).
#[allow(clippy::too_many_arguments)]
fn ligne_objet(
    ui: &mut egui::Ui,
    x: &Element,
    i: usize,
    fait: bool,
    possible: bool,
    ouvert: bool,
    cochable: bool,
    rang: usize,
) -> (bool, bool) {
    let (puce, couleur) = if fait {
        ("✓", theme::SAUGE)
    } else {
        ("●", theme::MOUTARDE)
    };
    let verrou = !fait && !possible;
    // every other line on a lighter ground (like the rows of a spreadsheet)
    let carte = egui::Frame::new()
        .fill(if rang % 2 == 1 {
            theme::RELIEF
        } else {
            theme::FOND
        })
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 4));
    let mut marque = egui::Rect::NOTHING;
    let r = carte.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            marque = if verrou {
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 20.0), egui::Sense::hover());
                cadenas(ui.painter(), r.center(), theme::DISCRET);
                r
            } else {
                ui.add_sized(
                    [16.0, 20.0],
                    egui::Label::new(RichText::new(puce).size(12.0).color(couleur)),
                )
                .rect
            };
            ui.vertical(|ui| {
                // the text stays readable on a wide window: 760 px at most
                ui.set_max_width(ui.available_width().min(760.0));
                let nom = egui::Label::new(RichText::new(x.nom()).font(theme::fort(15.0)).color(
                    if fait {
                        theme::SAUGE
                    } else if possible {
                        theme::CREME
                    } else {
                        theme::ATTENUE
                    },
                ));
                ui.add(if ouvert { nom } else { nom.truncate() });
                let sous = sous_texte(x, fait, possible);
                let mut texte = egui::text::LayoutJob::default();
                let mut ajouter = |t: &str, c: Color32| {
                    if !texte.is_empty() {
                        texte.append(
                            " · ",
                            0.0,
                            egui::TextFormat::simple(theme::fort(14.0), theme::ATTENUE),
                        );
                    }
                    texte.append(
                        t,
                        0.0,
                        egui::TextFormat::simple(egui::FontId::proportional(14.0), c),
                    );
                };
                if let Some(m) = sous.manque {
                    ajouter(
                        &format!("{} {m}", t("Il manque :", "Missing:")),
                        theme::ALERTE,
                    );
                }
                if let Some(d) = sous.donne {
                    ajouter(&format!("{} {d}", t("Donne :", "Gives:")), theme::ATTENUE);
                }
                if !sous.detail.is_empty() {
                    ajouter(&sous.detail, theme::ATTENUE);
                }
                if !texte.is_empty() {
                    let l = egui::Label::new(texte);
                    ui.add(if ouvert { l } else { l.truncate() });
                }
            });
        });
    });
    let reponse = ui
        .interact(
            r.response.rect,
            r.response.id.with(("ligne", i)),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let sur_marque = cochable
        && reponse.clicked()
        && reponse
            .interact_pointer_pos()
            .is_some_and(|p| marque.expand(4.0).contains(p));
    if cochable
        && reponse
            .hover_pos()
            .is_some_and(|p| marque.expand(4.0).contains(p))
    {
        reponse.clone().on_hover_text(t(
            "Cocher dans la sauvegarde : elle reçoit ce que le jeu donne",
            "Tick in the save: it gets what the game gives",
        ));
    }
    (reponse.clicked(), sur_marque)
}

/// A small padlock centred on `c`: a shackle (an arch) over a rounded body.
fn cadenas(p: &egui::Painter, c: egui::Pos2, couleur: Color32) {
    let trait_ = egui::Stroke::new(1.5, couleur);
    let anse: Vec<egui::Pos2> = (0..=8)
        .map(|k| {
            let a = std::f32::consts::PI * (1.0 + k as f32 / 8.0);
            egui::pos2(c.x + 3.2 * a.cos(), c.y - 1.5 + 3.2 * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(anse, trait_));
    p.line_segment(
        [egui::pos2(c.x - 3.2, c.y - 1.5), egui::pos2(c.x - 3.2, c.y)],
        trait_,
    );
    p.line_segment(
        [egui::pos2(c.x + 3.2, c.y - 1.5), egui::pos2(c.x + 3.2, c.y)],
        trait_,
    );
    p.rect_filled(
        egui::Rect::from_center_size(c + egui::vec2(0.0, 2.5), egui::vec2(10.0, 7.5)),
        2.0,
        couleur,
    );
}

/// Run as an AppImage ($APPIMAGE: the file's path), the window's icon on Wayland comes from a menu entry matching its
/// app id, which a bare AppImage does not install: write it (Exec = this AppImage) and the icon in the user's
/// ~/.local/share, again when the AppImage has moved. Nothing elsewhere, nothing on failure.
fn integrer_appimage() {
    let Some(appimage) = std::env::var_os("APPIMAGE").filter(|_| !cfg!(windows)) else {
        return;
    };
    let Some(donnees) = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    else {
        return;
    };
    let chemin = appimage.to_string_lossy();
    let exec = chemin
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$");
    let entree = include_str!("../assets/lenses-of-truth.desktop")
        .lines()
        .map(|l| {
            if l.starts_with("Exec=") {
                format!("Exec=\"{}\"", exec)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let fichiers: [(PathBuf, &[u8]); 2] = [
        (
            donnees.join("applications/lenses-of-truth.desktop"),
            entree.as_bytes(),
        ),
        (
            donnees.join("icons/hicolor/256x256/apps/lenses-of-truth.png"),
            include_bytes!("../assets/icone.png"),
        ),
    ];
    for (f, contenu) in fichiers {
        if std::fs::read(&f).ok().as_deref() != Some(contenu) {
            let _ = f
                .parent()
                .map(std::fs::create_dir_all)
                .and_then(|r| r.ok())
                .map(|_| std::fs::write(&f, contenu));
        }
    }
}

fn main() -> eframe::Result {
    integrer_appimage();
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
    appliquer_langue();
    appliquer_coffres();
    let catalogue_arg = valeur("--catalogue");
    let fixe_arg = valeur("--save");
    let edition = lire_reglage("edition").is_some_and(|v| v == "1");
    let jeton_cli = valeur_str("--token").or_else(|| valeur_str("--jeton"));
    let ecoute_cli = drapeau_opt(&["--serve", "--server"]);
    let connect_cli = valeur_str("--connect");
    let (mut suivi, erreur) = match charger_catalogue(catalogue_arg.clone()) {
        Ok(c) => (Some(Suivi::new(c, fixe_arg.clone())), String::new()),
        Err(e) => (None, e),
    };
    let mut jeton_client = String::new();
    if let (Some(s), Some(addr)) = (suivi.as_mut(), connect_cli.clone()) {
        let j = jeton_cli.clone().unwrap_or_default();
        jeton_client = j.clone();
        s.connecter(Some((addr, j)));
    }
    // A listening socket is only opened when explicitly requested in this session (--serve or Settings)
    let (serveur, erreur_serveur) =
        match (ecoute_cli.filter(|_| connect_cli.is_none()), suivi.as_ref()) {
            (Some(ecoute), Some(s)) => {
                match charger_catalogue(catalogue_arg.clone()).and_then(|c| {
                    reseau::Serveur::demarrer(
                        &ecoute,
                        c,
                        s.dossier.clone(),
                        fixe_arg.clone(),
                        jeton_cli,
                    )
                }) {
                    Ok(srv) => (Some(srv), String::new()),
                    Err(e) => (None, e),
                }
            }
            _ => (None, String::new()),
        };
    let reglages = args.iter().any(|a| a == "--reglages").then(|| {
        SaisieReglages::ouvrir(
            suivi.as_ref().and_then(|s| s.dossier.as_deref()),
            suivi
                .as_ref()
                .and_then(Suivi::distant)
                .map(reseau::Client::adresse),
            &jeton_client,
            serveur.as_ref().map(|srv| srv.adresse().port()),
        )
    });
    let appli = Appli {
        suivi,
        erreur,
        afficher: Afficher::Possible,
        zone: None,
        suivre: true, // Lenses follows a game in progress: the list starts on the area Link is in
        ouvert: None,
        filtre: String::new(),
        relu: None,
        reglages,
        a_appliquer: None,
        a_connecter: None,
        a_servir: None,
        jeton_client,
        slot_choisi: None,
        message: String::new(),
        fenetre: lire_reglage("fenetre").unwrap_or_default(),
        fenetre_bouge: None,
        maj: Arc::new(Mutex::new(EtatMaj::Rien)),
        edition,
        a_cocher: None,
        info: String::new(),
        recompenses: [true; RECOMPENSES.len()],
        serveur,
        erreur_serveur,
        catalogue_arg,
        fixe_arg,
    };
    // after an update, the previous files go; then one look at GitHub, in the background (a failure says nothing)
    lenses_of_truth::maj::nettoyer();
    if lire_reglage("maj").as_deref() != Some("non") {
        let maj = appli.maj.clone();
        std::thread::spawn(move || {
            if let Ok(Some(n)) = lenses_of_truth::maj::chercher() {
                *maj.lock().unwrap() = EtatMaj::Dispo(n);
            }
        });
    }
    // the window comes back where it was (« fenetre=x,y,width,height[,max] » setting), else default size
    let place: Vec<f32> = appli
        .fenetre
        .split(',')
        .filter_map(|v| v.parse().ok())
        .collect();
    let mut vue = egui::ViewportBuilder::default()
        .with_title("Lenses of Truth")
        .with_app_id("lenses-of-truth") // Wayland: ties the window to lenses-of-truth.desktop (its icon)
        .with_inner_size([1150.0, 800.0])
        .with_min_inner_size([640.0, 420.0]);
    if let [x, y, l, h, ..] = place[..] {
        vue = vue
            .with_position([x, y])
            .with_inner_size([l.max(640.0), h.max(420.0)]);
        if place.get(4) == Some(&1.0) {
            vue = vue.with_maximized(true);
        }
    }
    let options = eframe::NativeOptions {
        viewport: vue.with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/icone.png"))
                .unwrap_or_default(),
        ),
        ..Default::default()
    };
    eframe::run_native(
        "Lenses of Truth",
        options,
        Box::new(|cc| {
            theme::appliquer(&cc.egui_ctx, couleur_profil());
            Ok(Box::new(appli))
        }),
    )
}
