//! The cache of what nebo fetches while it runs: element sets, the close-approach list, tracks.
//!
//! The design is doppio's data store cut down to this job: files in a cache folder, each with a maximum
//! age; a download goes to a temporary sibling and is renamed into place only if it is what it should be
//! (a server in trouble answers with a page of prose); offline, the network is never touched and what is
//! cached is used however old. A fetch that failed for want of a network is not tried again for a quarter
//! of an hour; one that the server refused, not until the file would have been stale anyway. Both of the
//! services ask as much of a program: CelesTrak's usage policy (one download per update, compressed, and
//! no more questions after an error) and JPL's fair-use policy (cache, back off, say who is asking).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// One file from the network: where it comes from, where it is kept, how long it stays fresh.
pub struct Resource {
    pub url: String,
    /// File name in the cache folder.
    pub file: String,
    pub max_age: Duration,
    /// Whether a text is what this file should be.
    pub valid: fn(&str) -> bool,
}

/// A cached file: its text and when it was fetched.
pub struct Copy {
    pub text: String,
    pub fetched: SystemTime,
}

#[derive(Clone)]
pub struct Store {
    /// `~/.cache/nebo/traffic`; None where there is no home: then nothing is kept, and nothing is fetched.
    pub root: Option<PathBuf>,
    pub offline: bool,
    /// Seconds a download may take.
    pub timeout: u32,
    /// The program that fetches: `curl`. The tests name one that does not exist, so that nothing they do
    /// can reach the network whatever becomes of the rules below.
    pub curl: &'static str,
}

/// What nebo calls itself to every server it asks: its name, its version, and where to find whoever is
/// behind it, which is what JPL's fair-use policy wants of a program ("product name, version, and contact
/// information") and what any server may fairly expect. `tools/fetch_horizons.py` and
/// `tools/sat_oracle.py` build the same string from the same two lines of Cargo.toml.
pub const USER_AGENT: &str = concat!("nebo/", env!("CARGO_PKG_VERSION"), " (+", env!("CARGO_PKG_REPOSITORY"), ")");

const RETRY: Duration = Duration::from_secs(15 * 60);

fn age(path: &Path) -> Option<Duration> {
    Some(path.metadata().ok()?.modified().ok()?.elapsed().unwrap_or_default())
}

impl Store {
    pub fn open(offline: bool) -> Store {
        Store {
            root: crate::location::base_dir("XDG_CACHE_HOME", ".cache").map(|d| d.join("traffic")),
            offline,
            timeout: 60,
            curl: "curl",
        }
    }

    /// The cached copy, whatever its age; no network.
    pub fn cached(&self, r: &Resource) -> Option<Copy> {
        let path = self.root.as_ref()?.join(&r.file);
        let text = std::fs::read_to_string(&path).ok().filter(|t| (r.valid)(t))?;
        Some(Copy { text, fetched: path.metadata().ok()?.modified().ok()? })
    }

    /// Whether `get` would go to the network for this one.
    pub fn stale(&self, r: &Resource) -> bool {
        let Some(root) = &self.root else { return false };
        if self.offline || age(&root.join(&r.file)).is_some_and(|a| a < r.max_age) {
            return false;
        }
        // The last attempt failed, and the note of it says how (the HTTP status, or nothing if there was no
        // answer). A refusal, 4xx, holds as long as the file would have: CelesTrak gives a set out once in
        // two hours, and asking sooner only gets "403" again. So does being sent elsewhere, 3xx: the address
        // has changed, and the same question will get the same answer. An answer that was not what it should
        // be holds two hours at most. No answer at all, or a server in trouble, a quarter of an hour.
        let tried = root.join(format!("{}.tried", r.file));
        let hold = match std::fs::read_to_string(&tried).unwrap_or_default().as_str() {
            status if status.starts_with('4') || status.starts_with('3') => r.max_age,
            "200" => r.max_age.min(Duration::from_secs(7200)),
            _ => RETRY,
        };
        age(&tried).is_none_or(|a| a >= hold)
    }

    /// How the last attempt at this one ended, if it failed: the HTTP status, or nothing if no answer came.
    pub fn failure(&self, r: &Resource) -> Option<String> {
        std::fs::read_to_string(self.root.as_ref()?.join(format!("{}.tried", r.file))).ok()
    }

    /// Whether the last attempt at this one found its server silent, in trouble (5xx) or asking for
    /// patience (429): the moment to ask that server for nothing else.
    pub fn unwell(&self, r: &Resource) -> bool {
        self.failure(r).is_some_and(|status| status.is_empty() || status.starts_with('5') || status == "429")
    }

    /// The copy to use: the cached one while it is fresh, else a new download, else the old one after all.
    /// One GET through `curl`, which sends the URL, nebo's name and version, and nothing else about this
    /// machine but the address it asks from.
    pub fn get(&self, r: &Resource) -> Option<Copy> {
        if !self.stale(r) {
            return self.cached(r);
        }
        let root = self.root.as_ref()?;
        let (path, part) = (root.join(&r.file), root.join(format!("{}.part{}", r.file, std::process::id())));
        let _ = std::fs::create_dir_all(root);
        if self.adopt(r, root, &path) {
            return self.cached(r);
        }
        // a folder that cannot be written to could not remember the attempt either: ask for nothing
        if std::fs::write(&part, "").is_err() {
            return self.cached(r);
        }
        // ponytail: curl, as for the location, instead of an HTTP and TLS stack in the binary. It is asked
        // for the HTTP status rather than trusted to fail on one (its --fail reports a refusal over HTTP/2
        // as a broken connection).
        let ask = |compressed: &[&str]| {
            std::process::Command::new(self.curl)
                .args(["-sS", "-A", USER_AGENT, "--max-time", &self.timeout.to_string(), "-w", "%{http_code}", "-o"])
                .arg(&part)
                .args(compressed)
                .arg(&r.url)
                .stderr(std::process::Stdio::null())
                .output()
                .ok()
        };
        // Compressed, as CelesTrak asks: its lists shrink to a third. A curl built without that (the one
        // that comes with Windows may be: not checked) says so with exit code 2 before it has asked anybody,
        // and is asked again without.
        let status = ask(&["--compressed"])
            .filter(|out| out.status.code() != Some(2))
            .or_else(|| ask(&[]))
            .filter(|out| out.status.success())
            .map_or(String::new(), |out| String::from_utf8_lossy(&out.stdout).trim().to_string());
        let tried = root.join(format!("{}.tried", r.file));
        if status == "200" && std::fs::read_to_string(&part).is_ok_and(|t| (r.valid)(&t)) {
            let _ = std::fs::rename(&part, &path);
            let _ = std::fs::remove_file(tried); // an earlier failure is history
        } else {
            let _ = std::fs::remove_file(&part);
            let _ = std::fs::write(tried, status);
        }
        self.cached(r)
    }

    /// A download that an earlier nebo left behind when it was closed: `curl` went on without it and the
    /// file is whole. Taken into the cache if so (asking again would be refused); thrown away if it is old
    /// and is not.
    fn adopt(&self, r: &Resource, root: &Path, path: &Path) -> bool {
        let prefix = format!("{}.part", r.file);
        let parts = std::fs::read_dir(root).into_iter().flatten().flatten().map(|f| f.path());
        for part in parts.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix))) {
            // one that was written to in the last two minutes may still be growing
            if age(&part).is_none_or(|a| a <= Duration::from_secs(120)) {
                continue;
            }
            let whole = |t: &String| (r.valid)(t) && t.trim_end().len() < t.len(); // the last line has its end
            let young = age(&part).is_some_and(|a| a < r.max_age);
            if young && std::fs::read_to_string(&part).ok().filter(whole).is_some() {
                return std::fs::rename(&part, path).is_ok();
            }
            let _ = std::fs::remove_file(&part);
        }
        false
    }

    /// Throws away what has been in the cache folder, unused, for a month: tracks of rocks long gone, notes
    /// of failed attempts. Only files of nebo's own naming, only in its own folder.
    pub fn tidy(&self) {
        let Some(root) = &self.root else { return };
        for file in std::fs::read_dir(root).into_iter().flatten().flatten().map(|f| f.path()) {
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let ours = ["gp-", "cad-", "track-"].iter().any(|p| name.starts_with(p));
            if ours && file.is_file() && age(&file).is_some_and(|a| a > Duration::from_secs(30 * 86_400)) {
                let _ = std::fs::remove_file(&file);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No such program: a test that would fetch gets no answer instead.
    const NO_CURL: &str = "nebo-tests-do-not-fetch";

    fn table(text: &str) -> bool {
        text.starts_with("OBJECT_NAME")
    }

    fn resource(max_age: u64) -> Resource {
        Resource {
            url: "https://example.invalid/never-asked".into(),
            file: "gp.csv".into(),
            max_age: Duration::from_secs(max_age),
            valid: table,
        }
    }

    /// An empty folder of its own, and a way to make a file in it look `minutes` old.
    fn folder(name: &str) -> (PathBuf, impl Fn(&str, u64)) {
        let root = std::env::temp_dir().join(format!("nebo-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let dir = root.clone();
        let aged = move |file: &str, minutes: u64| {
            let then = SystemTime::now() - Duration::from_secs(60 * minutes);
            std::fs::File::options().write(true).open(dir.join(file)).unwrap().set_modified(then).unwrap();
        };
        (root, aged)
    }

    #[test]
    fn offline_uses_what_is_there_and_asks_for_nothing() {
        let (root, _) = folder("offline");
        let offline = Store { root: Some(root.clone()), offline: true, timeout: 5, curl: NO_CURL };
        assert!(offline.get(&resource(7200)).is_none() && !offline.stale(&resource(7200)));
        std::fs::write(root.join("gp.csv"), "OBJECT_NAME,OBJECT_ID\n").unwrap();
        // old as it may be, offline it is the copy; online it would be asked for again
        assert!(offline.get(&resource(0)).is_some_and(|c| c.text.starts_with("OBJECT_NAME")));
        let online = Store { offline: false, ..offline.clone() };
        assert!(online.stale(&resource(0)) && !online.stale(&resource(7200)));
        // a page of prose under the right name is not a copy
        std::fs::write(root.join("gp.csv"), "GP data has not updated since your last successful download").unwrap();
        assert!(offline.get(&resource(7200)).is_none());
        // nowhere to keep anything: nothing is fetched at all
        assert!(Store { root: None, ..online }.get(&resource(0)).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_failure_is_remembered_and_a_refusal_for_longer() {
        let (root, aged) = folder("tried");
        let online = Store { root: Some(root.clone()), offline: false, timeout: 5, curl: NO_CURL };
        assert!(online.stale(&resource(7200)));
        // no answer (the note is empty), or a server in trouble: not again for a quarter of an hour
        for status in ["", "503"] {
            std::fs::write(root.join("gp.csv.tried"), status).unwrap();
            assert!(!online.stale(&resource(7200)), "{status}");
            aged("gp.csv.tried", 20);
            assert!(online.stale(&resource(7200)), "{status}");
        }
        // the server said no (403: CelesTrak will not give the same set twice in two hours), or go elsewhere
        // (301), or something that was not the table: not again until the set would have been stale anyway
        for status in ["403", "301", "200"] {
            std::fs::write(root.join("gp.csv.tried"), status).unwrap();
            aged("gp.csv.tried", 20);
            assert!(!online.stale(&resource(7200)), "{status}");
            aged("gp.csv.tried", 125);
            assert!(online.stale(&resource(7200)), "{status}");
        }
        // a track that Horizons refused is not asked for again for its day; one that came back as prose, in two hours
        std::fs::write(root.join("gp.csv.tried"), "400").unwrap();
        aged("gp.csv.tried", 600);
        assert!(!online.stale(&resource(86_400)));
        std::fs::write(root.join("gp.csv.tried"), "200").unwrap();
        aged("gp.csv.tried", 125);
        assert!(online.stale(&resource(86_400)));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_download_left_behind_is_taken_in_if_it_is_whole() {
        // nebo was closed while curl was fetching; curl finished on its own. No request is made here: the
        // URL does not resolve, and `get` returns before it would be asked.
        let (root, aged) = folder("adopt");
        let online = Store { root: Some(root.clone()), offline: false, timeout: 1, curl: NO_CURL };
        std::fs::write(root.join("gp.csv.part4242"), "OBJECT_NAME,OBJECT_ID\nISS (ZARYA),1998-067A\n").unwrap();
        aged("gp.csv.part4242", 5);
        let copy = online.get(&resource(7200)).expect("the finished download was not taken in");
        assert!(copy.text.ends_with("1998-067A\n") && !root.join("gp.csv.part4242").exists());
        assert!(!online.stale(&resource(7200))); // it is as old as the download, not as the adoption
        // one that stops in the middle of a line, or is older than the set would be allowed to be, is thrown away
        std::fs::remove_file(root.join("gp.csv")).unwrap();
        std::fs::write(root.join("gp.csv.tried"), "403").unwrap(); // so that nothing is asked for below
        for (text, minutes) in [("OBJECT_NAME,OBJECT_ID\nISS (ZAR", 5), ("OBJECT_NAME,OBJECT_ID\nISS\n", 300)] {
            std::fs::write(root.join("gp.csv.part4242"), text).unwrap();
            aged("gp.csv.part4242", minutes);
            assert!(!online.adopt(&resource(7200), &root, &root.join("gp.csv")));
            assert!(!root.join("gp.csv.part4242").exists() && !root.join("gp.csv").exists());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A server on this machine that answers each connection in turn with the next of `replies`
    /// (status line, body): its address, and what it was sent.
    fn server(replies: Vec<(&'static str, &'static str)>) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/gp.php?GROUP=stations&FORMAT=csv", listener.local_addr().unwrap());
        let (heard, requests) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in replies {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = [0; 2048];
                let n = stream.read(&mut request).unwrap_or(0);
                let _ = heard.send(String::from_utf8_lossy(&request[..n]).into_owned());
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(format!("{head}{body}").as_bytes());
            }
        });
        (url, requests)
    }

    #[test]
    fn the_real_curl_against_a_server_that_gives_refuses_and_goes_away() {
        if std::process::Command::new("curl").arg("--version").output().is_err() {
            return; // no curl here: nebo would fetch nothing either
        }
        let (root, aged) = folder("curl");
        let online = Store { root: Some(root.clone()), offline: false, timeout: 5, curl: "curl" };
        let refusal = "GP data has not updated since your last successful\ndownload of GROUP=stations";
        let (url, requests) = server(vec![
            ("200 OK", "OBJECT_NAME,OBJECT_ID\nISS (ZARYA),1998-067A\n"),
            ("403 Forbidden", refusal),
            ("200 OK", "<html>We are down for maintenance</html>"),
            ("200 OK", "OBJECT_NAME,OBJECT_ID\nISS (ZARYA),1998-067A\n"),
        ]);
        let at = |max_age| Resource { url: url.clone(), ..resource(max_age) };
        // given: kept, and fresh
        assert!(online.get(&at(7200)).is_some_and(|c| c.text.contains("ISS (ZARYA)")));
        assert!(!online.stale(&at(7200)) && !root.join("gp.csv.tried").exists());
        // two hours on it is asked for again and refused: the old copy serves, the refusal is noted as what
        // it was, and nothing is asked for until the copy would be stale again
        aged("gp.csv", 125);
        assert!(online.get(&at(7200)).is_some_and(|c| c.text.contains("ISS (ZARYA)")));
        assert_eq!(std::fs::read_to_string(root.join("gp.csv.tried")).unwrap(), "403");
        assert!(!online.stale(&at(7200)));
        aged("gp.csv.tried", 20);
        assert!(!online.stale(&at(7200)), "a refusal was forgotten after a quarter of an hour");
        // later the server says something that is not the table: the old copy still serves
        aged("gp.csv.tried", 125);
        assert!(online.get(&at(7200)).is_some_and(|c| c.text.contains("ISS (ZARYA)")));
        assert_eq!(std::fs::read_to_string(root.join("gp.csv.tried")).unwrap(), "200");
        assert_eq!(online.failure(&at(7200)).as_deref(), Some("200"));
        assert!(!online.unwell(&at(7200))); // it answered: something else may be asked of it
        // then it gives again, and the failures are forgotten
        aged("gp.csv.tried", 125);
        assert!(online.get(&at(7200)).is_some() && !online.stale(&at(7200)));
        assert_eq!(online.failure(&at(7200)), None);
        // and then the server is gone (the listener has answered its four): no answer, a quarter of an hour
        aged("gp.csv", 125);
        assert!(online.get(&at(7200)).is_some());
        assert_eq!(online.failure(&at(7200)).as_deref(), Some(""));
        assert!(online.unwell(&at(7200)) && !online.stale(&at(7200)));
        aged("gp.csv.tried", 20);
        assert!(online.stale(&at(7200)));
        // nothing was left lying about
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert_eq!(left.len(), 2, "{left:?}");
        // every request said who was asking: the program and its version, as JPL's fair-use policy wants
        let heads: Vec<String> = requests.try_iter().collect();
        assert_eq!(heads.len(), 4);
        for head in heads {
            let whole = format!("nebo/{} (+https://github.com/dmitryduev/nebo)", env!("CARGO_PKG_VERSION"));
            assert_eq!(USER_AGENT, whole);
            assert!(head.contains(&format!("User-Agent: {USER_AGENT}\r\n")), "{head}");
            // and that the answer may come compressed, as CelesTrak asks
            assert!(head.to_lowercase().contains("accept-encoding: ") && head.contains("gzip"), "{head}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_old_files_of_its_own_are_tidied_away() {
        let (root, aged) = folder("tidy");
        for file in ["track-old.txt", "track-new.txt", "gp-stations.csv.tried", "notes.txt"] {
            std::fs::write(root.join(file), "x").unwrap();
        }
        for file in ["track-old.txt", "gp-stations.csv.tried", "notes.txt"] {
            aged(file, 60 * 24 * 40);
        }
        Store { root: Some(root.clone()), offline: true, timeout: 1, curl: NO_CURL }.tidy();
        let left = |file: &str| root.join(file).exists();
        assert!(!left("track-old.txt") && !left("gp-stations.csv.tried") && left("track-new.txt") && left("notes.txt"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
