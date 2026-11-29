//! Updates from GitHub: the latest release's SHA256SUMS.txt names its files, hence its version. The Windows program and
//! the AppImage replace themselves (checksum checked) and start again; elsewhere (.deb, .rpm, a build) the window only
//! says a new version is out, with a link to its page.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const DEPOT: &str = "https://github.com/neotoxicfr/lenses-of-truth/releases";

/// How this copy can be brought up to date.
#[derive(Clone, Debug, PartialEq)]
pub enum Moyen {
    /// Replace these files by these release files: (file on disk, release file name, its SHA-256).
    Remplacer(Vec<(PathBuf, String, String)>),
    /// Only point to the release page (the package manager, or the user, installs it).
    Avis,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nouvelle {
    pub version: String,
    pub page: String,
    pub moyen: Moyen,
}

/// « 0.1.2 » -> (0, 1, 2); anything else -> None.
fn numero(v: &str) -> Option<(u32, u32, u32)> {
    let mut p = v.split('.').map(|n| n.parse().ok());
    Some((p.next()??, p.next()??, p.next()??))
}

/// The release's version and its files (name -> SHA-256), from SHA256SUMS.txt (« hash  name » lines).
fn lire_sommes(texte: &str) -> Option<(String, Vec<(String, String)>)> {
    let fichiers: Vec<(String, String)> = texte
        .lines()
        .filter_map(|l| {
            let (h, n) = l.split_once(char::is_whitespace)?;
            Some((
                n.trim().trim_start_matches('*').to_string(),
                h.to_lowercase(),
            ))
        })
        .collect();
    let version = fichiers.iter().find_map(|(n, _)| {
        let apres = n.strip_prefix("lenses-of-truth-v")?;
        Some(apres[..apres.find('-')?].to_string())
    })?;
    Some((version, fichiers))
}

/// What to replace on this system, and with which release file: the window program (and the text version next to it)
/// on Windows, the AppImage ($APPIMAGE) on Linux; nothing elsewhere.
fn cibles(version: &str, fichiers: &[(String, String)]) -> Moyen {
    let somme = |nom: &str| {
        fichiers
            .iter()
            .find(|(n, _)| n == nom)
            .map(|(_, h)| h.clone())
    };
    let mut out = vec![];
    if cfg!(windows) {
        let Ok(exe) = std::env::current_exe() else {
            return Moyen::Avis;
        };
        let nom = format!("lenses-of-truth-v{}-windows-x86_64.exe", version);
        let Some(h) = somme(&nom) else {
            return Moyen::Avis;
        };
        out.push((exe.clone(), nom, h));
        let console = exe.with_file_name("lenses-of-truth-console.exe");
        let nom = format!("lenses-of-truth-console-v{}-windows-x86_64.exe", version);
        if let (true, Some(h)) = (console.is_file(), somme(&nom)) {
            out.push((console, nom, h));
        }
    } else if let Some(a) = std::env::var_os("APPIMAGE") {
        let nom = format!("lenses-of-truth-v{}-linux-x86_64.AppImage", version);
        let Some(h) = somme(&nom) else {
            return Moyen::Avis;
        };
        out.push((PathBuf::from(a), nom, h));
    }
    if out.is_empty() {
        Moyen::Avis
    } else {
        Moyen::Remplacer(out)
    }
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .build()
        .into()
}

fn telecharger(url: &str) -> Result<Vec<u8>, String> {
    agent()
        .get(url)
        .header(
            "User-Agent",
            concat!("lenses-of-truth/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

/// A newer release than this program, if there is one (one request to GitHub).
pub fn chercher() -> Result<Option<Nouvelle>, String> {
    chercher_depuis(env!("CARGO_PKG_VERSION"))
}

fn chercher_depuis(actuelle: &str) -> Result<Option<Nouvelle>, String> {
    let sommes = telecharger(&format!("{}/latest/download/SHA256SUMS.txt", DEPOT))?;
    let (version, fichiers) =
        lire_sommes(&String::from_utf8_lossy(&sommes)).ok_or("SHA256SUMS.txt illisible")?;
    if numero(&version) <= numero(actuelle) {
        return Ok(None);
    }
    Ok(Some(Nouvelle {
        page: format!("{}/tag/v{}", DEPOT, version),
        moyen: cibles(&version, &fichiers),
        version,
    }))
}

/// Downloads the release files, checks their SHA-256, and puts them in place of the running ones (the running file is
/// renamed first: Windows does not let it be overwritten). Then the caller starts the new program and quits.
pub fn appliquer(n: &Nouvelle) -> Result<PathBuf, String> {
    let Moyen::Remplacer(fichiers) = &n.moyen else {
        return Err("rien à remplacer ici".into());
    };
    let mut prets = vec![];
    for (cible, nom, somme) in fichiers {
        let octets = telecharger(&format!("{}/download/v{}/{}", DEPOT, n.version, nom))?;
        let calcul = format!("{:x}", Sha256::digest(&octets));
        if &calcul != somme {
            return Err(format!(
                "{} : empreinte différente, rien n'est remplacé",
                nom
            ));
        }
        let neuf = suffixe(cible, ".new");
        std::fs::write(&neuf, &octets).map_err(|e| format!("{} : {}", neuf.display(), e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&neuf, std::fs::Permissions::from_mode(0o755));
        }
        prets.push((cible.clone(), neuf));
    }
    for (cible, neuf) in &prets {
        let vieux = suffixe(cible, ".old");
        let _ = std::fs::remove_file(&vieux);
        std::fs::rename(cible, &vieux).map_err(|e| format!("{} : {}", cible.display(), e))?;
        if let Err(e) = std::fs::rename(neuf, cible) {
            let _ = std::fs::rename(&vieux, cible);
            return Err(format!("{} : {}", cible.display(), e));
        }
    }
    Ok(fichiers[0].0.clone())
}

fn suffixe(p: &Path, s: &str) -> PathBuf {
    let mut n = p.as_os_str().to_owned();
    n.push(s);
    PathBuf::from(n)
}

/// After an update: the previous files (« .old ») are removed at the next start.
pub fn nettoyer() {
    let mut fichiers = vec![std::env::current_exe().ok()];
    fichiers.push(std::env::var_os("APPIMAGE").map(PathBuf::from));
    for f in fichiers.into_iter().flatten() {
        let _ = std::fs::remove_file(suffixe(&f, ".old"));
        if let Some(c) = cfg!(windows).then(|| f.with_file_name("lenses-of-truth-console.exe")) {
            let _ = std::fs::remove_file(suffixe(&c, ".old"));
        }
    }
}

/// Opens a page in the default browser.
pub fn ouvrir(url: &str) {
    let _ = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The version comes from the release's file names; only a higher one is news.
    #[test]
    fn la_version_vient_des_noms_de_fichiers() {
        let s = "aa11  lenses-of-truth-console-v0.2.0-windows-x86_64.exe\n\
                 BB22  lenses-of-truth-v0.2.0-linux-x86_64.AppImage\n";
        let (v, f) = lire_sommes(s).unwrap();
        assert_eq!(v, "0.2.0");
        assert_eq!(
            f[1],
            (
                "lenses-of-truth-v0.2.0-linux-x86_64.AppImage".into(),
                "bb22".into()
            )
        );
        assert!(numero("0.10.0") > numero("0.9.9") && numero("0.1.1") == numero("0.1.1"));
        assert!(numero("x").is_none());
    }

    /// Against GitHub (network, run by hand: `cargo test -- --ignored`): an old version sees the latest release, and on
    /// Windows the files to replace with their checksums.
    #[test]
    #[ignore]
    fn github_annonce_la_derniere_version() {
        let n = chercher_depuis("0.0.1")
            .unwrap()
            .expect("a release newer than 0.0.1");
        assert!(numero(&n.version) > numero("0.0.1"));
        if cfg!(windows) {
            assert!(
                matches!(&n.moyen, Moyen::Remplacer(f) if f[0].2.len() == 64),
                "{:?}",
                n.moyen
            );
        }
        assert_eq!(chercher_depuis("999.0.0").unwrap(), None);
    }
}
