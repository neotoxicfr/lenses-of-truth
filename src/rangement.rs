//! How the window files the catalogue: the next story steps first, then one group per area (the area Link is in first),
//! filtered by « Possible / Reste / Tout ». Pure logic, no drawing (same rules as the Longshot launcher's Progress page).

use crate::{Catalogue, Element};

/// What the list shows: what can be done now, what is left up to the current chapter, or the whole game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Afficher {
    Possible,
    Reste,
    Tout,
}

/// One area: its counters (over the lines in scope) and the catalogue indexes of the lines to show, in display order.
pub struct Zone<'a> {
    pub cle: &'a str,
    pub faits: usize,
    pub possibles: usize,
    pub total: usize,
    pub lignes: Vec<usize>,
}

pub struct Rangement<'a> {
    /// At most `HISTOIRE_MAX` story lines not done yet, the feasible ones first.
    pub histoire: Vec<usize>,
    /// Every area with a line in scope: Link's first, then those with something possible, then in story order.
    pub zones: Vec<Zone<'a>>,
}

/// The reward filter's choices: (catalogue key, French, English), in the order the menu lists them.
pub const RECOMPENSES: &[(&str, &str, &str)] = &[
    ("item", "Objets uniques", "One-off items"),
    (
        "heart",
        "Fragments et réceptacles",
        "Pieces of Heart and containers",
    ),
    ("skulltula", "Skulltulas d'or", "Gold Skulltulas"),
    ("fairy", "Dons des fées", "Great Fairy gifts"),
    ("rupees", "Rubis", "Rupees"),
    (
        "dungeon",
        "Clés et objets de donjon",
        "Keys and dungeon items",
    ),
    ("upgrade", "Munitions et améliorations", "Ammo and upgrades"),
    ("other", "Le reste", "Everything else"),
];

/// Which entry of `RECOMPENSES` a line belongs to (an empty or unknown reward is « other »).
fn rang_recompense(x: &Element) -> usize {
    RECOMPENSES
        .iter()
        .position(|r| r.0 == x.recompense)
        .unwrap_or(RECOMPENSES.len() - 1)
}

pub const HISTOIRE_MAX: usize = 2;

/// The areas in the order the story leads to them (an unknown area goes last).
const ORDRE_ZONES: &[&str] = &[
    "KokiriForest",
    "InsideTheDekuTree",
    "LostWood",
    "SacredForestMeadow",
    "HyruleField",
    "LonLonRanch",
    "Market",
    "HyruleCastle",
    "KakarikoVillage",
    "Graveyard",
    "DeathMountainTrail",
    "GoronCity",
    "DodongoCavern",
    "DeathMountainCrater",
    "ZoraRiver",
    "ZoraDomain",
    "ZoraFountain",
    "InsideJabuJabuBelly",
    "LakeHylia",
    "TimeTemple",
    "ForestTemple",
    "BossRush",
    "FireTemple",
    "IceCavern",
    "WaterTemple",
    "BottomOfTheWell",
    "ShadowTemple",
    "GerudoValley",
    "GerudoFortress",
    "GerudoTrainingGround",
    "HountedWasteland",
    "DesertColossus",
    "SpiritTemple",
    "GanonCastle",
    "InsideGanonCastle",
];

/// Files the catalogue. `faits`: done; `possibles`: not done and feasible (one per catalogue line); `en_cours`: the
/// current chapter (lines of a later one are out of scope unless `Tout`); `ici`: the area Link is in; `recompenses`: one
/// flag per entry of `RECOMPENSES`, the reward types to list (the counters and the story steps ignore it).
#[allow(clippy::too_many_arguments)]
pub fn ranger<'a>(
    cat: &'a Catalogue,
    faits: &[bool],
    possibles: &[bool],
    en_cours: usize,
    ici: Option<&str>,
    afficher: Afficher,
    cherche: &str,
    recompenses: &[bool],
) -> Rangement<'a> {
    let cherche = cherche.to_lowercase();
    // what is feasible now is in scope whatever its chapter (so an area's count and its list agree); what is left
    // stops at the current chapter
    let dans_la_portee = |i: usize| {
        afficher == Afficher::Tout
            || cat.elements[i].chapitre <= en_cours
            || (afficher == Afficher::Possible && possibles[i] && !faits[i])
    };
    let montre = |i: usize| match afficher {
        Afficher::Tout => true,
        Afficher::Reste => !faits[i],
        Afficher::Possible => possibles[i],
    };
    let trouve = |x: &Element| {
        cherche.is_empty()
            || [x.nom(), x.parties()[2], cat.nom_lieu(&x.zone)]
                .iter()
                .any(|t| t.to_lowercase().contains(&cherche))
    };
    let mut histoire: Vec<usize> = (0..cat.elements.len())
        .filter(|&i| {
            let x = &cat.elements[i];
            x.lieu == "Story" && dans_la_portee(i) && !faits[i] && trouve(x)
        })
        .collect();
    histoire.sort_by_key(|&i| (!possibles[i], cat.elements[i].chapitre));
    histoire.truncate(HISTOIRE_MAX);

    let mut zones: Vec<Zone> = vec![];
    for (i, x) in cat.elements.iter().enumerate() {
        if x.lieu == "Story" {
            continue;
        }
        let k = match zones.iter().position(|z| z.cle == x.zone) {
            Some(k) => k,
            None => {
                zones.push(Zone {
                    cle: &x.zone,
                    faits: 0,
                    possibles: 0,
                    total: 0,
                    lignes: vec![],
                });
                zones.len() - 1
            }
        };
        let z = &mut zones[k];
        z.faits += faits[i] as usize;
        z.possibles += possibles[i] as usize;
        z.total += 1;
        if dans_la_portee(i)
            && montre(i)
            && trouve(x)
            && recompenses.get(rang_recompense(x)).copied().unwrap_or(true)
        {
            z.lignes.push(i);
        }
    }
    for z in &mut zones {
        // by kind, then done or feasible first, then chapter (a stable sort: catalogue order after that)
        z.lignes.sort_by_key(|&i| {
            let x = &cat.elements[i];
            (x.rang_genre(), !(faits[i] || possibles[i]), x.chapitre)
        });
    }
    zones.sort_by_key(|z| {
        (
            Some(z.cle) != ici,
            z.possibles == 0,
            ORDRE_ZONES
                .iter()
                .position(|k| *k == z.cle)
                .unwrap_or(usize::MAX),
        )
    });
    Rangement { histoire, zones }
}

/// What a line says under its name (one line of text): what is missing when it cannot be done yet, what it gives when
/// its name does not already say it, then the detail.
pub struct Sous {
    pub manque: Option<String>,
    pub donne: Option<String>,
    pub detail: String,
}

/// `s` with its first letter in capital (« saphir zora » : « Saphir zora »).
pub fn majuscule(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|p| p.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Each condition of a line's needs with a capital, as Progress shows them (its `conditions`): the first, each after
/// « , » or « · », the word after an « ou » / « or » that starts one; nothing inside brackets
/// (« bombes (ou masse des Titans) · ou adulte » : « Bombes (ou masse des Titans) · ou Adulte »).
pub fn chaque_condition(s: &str) -> String {
    let mut sortie = String::with_capacity(s.len());
    let (mut i, mut premier) = (0, true);
    while i < s.len() {
        // a bracket closed later is copied as written; one never closed is text like the rest
        let fin_parenthese = s[i..].starts_with('(').then(|| s[i..].find(')')).flatten();
        if let Some(f) = fin_parenthese {
            sortie.push_str(&s[i..=i + f]);
            i += f + 1;
        } else {
            // past the first character, which may be a « ( » never closed
            let d = i + s[i..].chars().next().map_or(1, char::len_utf8);
            let f = s[d..].find('(').map_or(s.len(), |f| d + f);
            sortie.push_str(&majuscules_hors_parentheses(&s[i..f], premier));
            i = f;
        }
        premier = false;
    }
    sortie
}

fn majuscules_hors_parentheses(morceau: &str, premier: bool) -> String {
    let mut debuts: Vec<usize> = if premier { vec![0] } else { vec![] };
    for sep in [", ", " · "] {
        debuts.extend(morceau.match_indices(sep).map(|(k, _)| k + sep.len()));
    }
    debuts.sort_unstable();
    let (mut sortie, mut copie) = (String::with_capacity(morceau.len()), 0);
    for p in debuts {
        let reste = &morceau[p..];
        let apres_ou = ["ou ", "or "]
            .iter()
            .find(|m| reste.starts_with(**m) && reste[m.len()..].starts_with(char::is_lowercase))
            .map_or(p, |m| p + m.len());
        if let Some(c) = morceau[apres_ou..]
            .chars()
            .next()
            .filter(|c| c.is_lowercase())
        {
            sortie.push_str(&morceau[copie..apres_ou]);
            sortie.extend(c.to_uppercase());
            copie = apres_ou + c.len_utf8();
        }
    }
    sortie.push_str(&morceau[copie..]);
    sortie
}

/// A part of the note that starts the text shown has a capital (« Il manque : Arc des fées », « Ça… »); after « Donne : »
/// the reward is left as the catalogue writes it.
pub fn sous_texte(x: &Element, fait: bool, possible: bool) -> Sous {
    let [recompense, conditions, detail] = x.parties();
    // the kinds whose name already says what they give
    let nomme = matches!(
        x.genre.as_str(),
        "coeur" | "skulltula" | "fee" | "haricot" | "spectre"
    );
    let redondante = nomme || x.nom().to_lowercase().contains(&recompense.to_lowercase());
    let manque =
        (!fait && !possible && !conditions.is_empty()).then(|| chaque_condition(conditions));
    let donne = (!recompense.is_empty() && !redondante).then(|| recompense.to_string());
    Sous {
        // a capital only when the detail starts the text shown (after « Il manque : » or « Donne : » it runs on)
        detail: if manque.is_none() && donne.is_none() {
            majuscule(detail)
        } else {
            detail.to_string()
        },
        manque,
        donne,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lire_catalogue;

    // chapter, place, name, note (reward║conditions║detail), test, requirement, name EN, note EN, area, kind
    fn cat() -> Catalogue {
        let l = |c: u32, lieu: &str, nom: &str, note: &str, req: &str, zone: &str, genre: &str| {
            format!("{c}\t{lieu}\t{nom}\t{note}\tbool 1 0\t{req}\t\t\t{zone}\t{genre}\n")
        };
        let mut t = String::from(
            "#chapter\t0\tUn\tOne\n#chapter\t1\tDeux\tTwo\n#chapter\t2\tTrois\tThree\n",
        );
        t += &l(0, "Story", "S0a", "║║s0a", "", "KokiriForest", "story"); // 0
        t += &l(0, "Story", "S0b", "║║s0b", "", "KokiriForest", "story"); // 1
        t += &l(1, "Story", "S1a", "║║s1a", "", "HyruleField", "story"); // 2
        t += &l(2, "Story", "S2", "║║s2", "", "Market", "story"); // 3
        t += &l(
            0,
            "KokiriForest",
            "Coffre forêt",
            "║║c",
            "",
            "KokiriForest",
            "chest",
        ); // 4
        t += &l(
            0,
            "KokiriForest",
            "Fait forêt",
            "║║c",
            "",
            "KokiriForest",
            "chest",
        ); // 5
        t += &l(
            0,
            "KokiriForest",
            "Quête forêt",
            "║║q",
            "",
            "KokiriForest",
            "quest",
        ); // 6
        t += &l(
            1,
            "HyruleField",
            "Champ pas encore",
            "║il faut X║c",
            "",
            "HyruleField",
            "chest",
        ); // 7
        t += &l(
            1,
            "HyruleField",
            "Champ possible",
            "║║c",
            "",
            "HyruleField",
            "chest",
        ); // 8
        t += &l(2, "Market", "Marché futur", "║║c", "", "Market", "chest"); // 9
        t += &l(
            0,
            "LostWood",
            "Bois pas encore",
            "║║c",
            "",
            "LostWood",
            "chest",
        ); // 10
        lire_catalogue(&t, "test").unwrap()
    }

    // chapter 1 is the current one; done: 0 and 5; not feasible yet: 7 and 10; everything else is possible
    fn etat(c: &Catalogue) -> (Vec<bool>, Vec<bool>) {
        let faits: Vec<bool> = (0..c.elements.len()).map(|i| i == 0 || i == 5).collect();
        let possibles = (0..c.elements.len())
            .map(|i| !faits[i] && ![7, 10].contains(&i))
            .collect();
        (faits, possibles)
    }

    fn lancer<'a>(c: &'a Catalogue, ici: Option<&str>, a: Afficher, q: &str) -> Rangement<'a> {
        let (f, p) = etat(c);
        ranger(c, &f, &p, 1, ici, a, q, &[true; 8])
    }
    fn cles<'a>(r: &Rangement<'a>) -> Vec<&'a str> {
        r.zones.iter().map(|z| z.cle).collect()
    }
    fn lignes(r: &Rangement, cle: &str) -> Vec<usize> {
        r.zones
            .iter()
            .find(|z| z.cle == cle)
            .unwrap()
            .lignes
            .clone()
    }

    #[test]
    fn possible_cache_le_fait_le_pas_encore_et_les_chapitres_suivants() {
        let c = cat();
        let r = lancer(&c, None, Afficher::Possible, "");
        assert_eq!(lignes(&r, "KokiriForest"), vec![6, 4]);
        assert_eq!(lignes(&r, "HyruleField"), vec![8]);
        assert!(lignes(&r, "LostWood").is_empty());
        // what is feasible shows whatever its chapter, and the area's count agrees with its list
        assert_eq!(lignes(&r, "Market"), vec![9]);
        let m = r.zones.iter().find(|z| z.cle == "Market").unwrap();
        assert_eq!((m.possibles, m.lignes.len()), (1, 1));
        // the same counts under every filter
        for a in [Afficher::Reste, Afficher::Tout] {
            let r2 = lancer(&c, None, a, "");
            let m2 = r2.zones.iter().find(|z| z.cle == "Market").unwrap();
            assert_eq!(
                (m2.faits, m2.possibles, m2.total),
                (m.faits, m.possibles, m.total)
            );
        }
    }

    #[test]
    fn reste_garde_le_pas_encore_faisable_et_cache_le_fait() {
        let c = cat();
        let r = lancer(&c, None, Afficher::Reste, "");
        assert_eq!(lignes(&r, "HyruleField"), vec![8, 7]);
        assert_eq!(lignes(&r, "LostWood"), vec![10]);
        assert_eq!(lignes(&r, "KokiriForest"), vec![6, 4]);
        // the area's counts cover all its lines, filter and chapter apart; its list stays filtered
        let m = r.zones.iter().find(|z| z.cle == "Market").unwrap();
        assert_eq!(
            (m.faits, m.possibles, m.total, m.lignes.len()),
            (0, 1, 1, 0)
        );
        let h = r.zones.iter().find(|z| z.cle == "HyruleField").unwrap();
        assert_eq!((h.faits, h.possibles, h.total), (0, 1, 2));
    }

    #[test]
    fn tout_montre_le_jeu_entier_fait_compris() {
        let c = cat();
        let r = lancer(&c, None, Afficher::Tout, "");
        // kinds in their order (quest before chest), done or feasible first inside a kind
        assert_eq!(lignes(&r, "KokiriForest"), vec![6, 4, 5]);
        assert_eq!(lignes(&r, "Market"), vec![9]);
        assert_eq!(lignes(&r, "HyruleField"), vec![8, 7]);
        let z = r.zones.iter().find(|z| z.cle == "KokiriForest").unwrap();
        assert_eq!((z.faits, z.possibles, z.total), (1, 2, 3));
    }

    #[test]
    fn la_zone_de_link_d_abord_puis_les_possibles_puis_l_histoire() {
        let c = cat();
        // nobody there: Kokiri, Hyrule and Market (something possible, story order), then Lost Wood (nothing possible)
        assert_eq!(
            cles(&lancer(&c, None, Afficher::Possible, "")),
            ["KokiriForest", "HyruleField", "Market", "LostWood"]
        );
        // Link in the Lost Wood, which has nothing possible: it still comes first
        assert_eq!(
            cles(&lancer(&c, Some("LostWood"), Afficher::Possible, "")),
            ["LostWood", "KokiriForest", "HyruleField", "Market"]
        );
        assert_eq!(
            cles(&lancer(&c, Some("HyruleField"), Afficher::Tout, ""))[0],
            "HyruleField"
        );
    }

    #[test]
    fn l_histoire_en_tete_deux_lignes_les_faisables_d_abord_et_hors_des_zones() {
        let c = cat();
        let r = lancer(&c, None, Afficher::Possible, "");
        // S0a is done; S0b and S1a are not and in scope; S2 is a later chapter (feasible, but only two are kept)
        assert_eq!(r.histoire, vec![1, 2]);
        assert!(
            r.zones
                .iter()
                .all(|z| z.lignes.iter().all(|&i| c.elements[i].lieu != "Story"))
        );
        // a feasible one goes first, and only two are kept
        let (f, mut p) = etat(&c);
        p[1] = false;
        p[3] = true;
        let r = ranger(&c, &f, &p, 2, None, Afficher::Possible, "", &[true; 8]);
        assert_eq!(r.histoire, vec![2, 3]);
    }

    #[test]
    fn le_filtre_de_recompense_ne_garde_que_les_types_coches() {
        let mut c = cat();
        c.elements[4].recompense = "heart".into();
        c.elements[6].recompense = "rupees".into();
        // 5 has no reward type: « other »
        let (f, p) = etat(&c);
        let avec = |coches: &[bool]| {
            let r = ranger(&c, &f, &p, 1, None, Afficher::Tout, "", coches);
            let z = r.zones.iter().find(|z| z.cle == "KokiriForest").unwrap();
            (z.lignes.clone(), z.total)
        };
        let mut coches = [true; 8];
        assert_eq!(avec(&coches).0, vec![6, 4, 5]);
        coches[1] = false; // hearts off
        assert_eq!(avec(&coches).0, vec![6, 5]);
        coches = [false; 8];
        coches[7] = true; // everything else only
        assert_eq!(avec(&coches), (vec![5], 3)); // the area's counters do not change
    }

    #[test]
    fn la_recherche_porte_sur_le_nom_le_detail_et_le_nom_de_zone() {
        let c = cat();
        let r = lancer(&c, None, Afficher::Tout, "quête");
        assert_eq!(
            r.zones
                .iter()
                .flat_map(|z| z.lignes.clone())
                .collect::<Vec<_>>(),
            vec![6]
        );
        let r = lancer(&c, None, Afficher::Tout, "s1a"); // the detail of a story line
        assert_eq!(r.histoire, vec![2]);
        let mut c2 = cat();
        c2.lieux.insert("LostWood".into(), "Bois Perdus".into());
        let r = lancer(&c2, None, Afficher::Tout, "perdus");
        assert_eq!(
            r.zones
                .iter()
                .flat_map(|z| z.lignes.clone())
                .collect::<Vec<_>>(),
            vec![10]
        );
    }

    #[test]
    fn il_manque_pour_le_pas_encore_faisable_et_recompense_masquee_si_redondante() {
        let mut c = cat();
        let s = sous_texte(&c.elements[7], false, false);
        assert_eq!(
            (s.manque, s.donne, s.detail),
            (Some("Il faut X".to_string()), None, "c".to_string())
        );
        // feasible, or done: nothing missing
        assert!(sous_texte(&c.elements[7], false, true).manque.is_none());
        assert!(sous_texte(&c.elements[7], true, false).manque.is_none());
        // a reward is shown unless the name already says it (case ignored) or the kind says it
        c.elements[8].note = "Épée║║d".into();
        assert_eq!(
            sous_texte(&c.elements[8], false, true).donne,
            Some("Épée".to_string())
        );
        // a capital where a part starts the text (« Arc des fées »), none after « Donne : » or in a detail that follows
        c.elements[8].note = "saphir zora║arc des fées║ça".into();
        let s = sous_texte(&c.elements[8], false, false);
        assert_eq!(
            (s.donne, s.manque, s.detail),
            (
                Some("saphir zora".to_string()),
                Some("Arc des fées".to_string()),
                "ça".to_string()
            )
        );
        // alone, the detail starts the text: capital
        c.elements[8].note = "║║ça".into();
        assert_eq!(sous_texte(&c.elements[8], false, true).detail, "Ça");
        assert_eq!(majuscule(""), "");
        // each condition of the needs, as Progress's test « each condition of a line's needs starts with a capital »
        for (brut, vu) in [
            (
                "nocturne de l'ombre, lunettes de vérité, grappin",
                "Nocturne de l'ombre, Lunettes de vérité, Grappin",
            ),
            (
                "bombes (ou masse des titans) · ou adulte",
                "Bombes (ou masse des titans) · ou Adulte",
            ),
            ("Hookshot · adult", "Hookshot · Adult"),
            ("épée (enfant), bouclier", "Épée (enfant), Bouclier"),
            ("arc (jamais fermé, ou pas", "Arc (jamais fermé, ou Pas"),
            ("", ""),
        ] {
            assert_eq!(chaque_condition(brut), vu, "{brut}");
        }
        c.elements[8].note = "Épée║║d".into();
        c.elements[8].libelle = "Coffre de l'épée".into();
        assert_eq!(sous_texte(&c.elements[8], false, true).donne, None);
        c.elements[8].libelle = "Autre".into();
        c.elements[8].genre = "coeur".into();
        assert_eq!(sous_texte(&c.elements[8], false, true).donne, None);
    }
}
