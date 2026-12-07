//! The program from the outside: its arguments, its one-shot outputs, its errors. Every run gets empty
//! config and cache folders, so nothing here reads this machine's saved location; and a PATH with no `curl`
//! on it, or with one of the test's own that only takes notes, so nothing here can ask the network for
//! anything, `--offline` or not, whatever becomes of the code that is being tested. (That is Unix: Windows
//! finds its curl.exe in System32 whatever the PATH says.)

mod common;

use std::process::{Command, Output};

fn nebo(home: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nebo"))
        .args(args)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("PATH", home.join("no-programs-here"))
        .env_remove("NEBO_OFFLINE") // a developer's own setting is not the tests'
        .env("TZ", "UTC")
        .env_remove("NO_COLOR")
        .env_remove("COLORTERM") // whatever terminal the tests run in, nebo sees a 256-colour one
        .output()
        .unwrap()
}

/// A folder of the test's own, empty, under the build's own temporary folder: a test that fails leaves
/// its folder in `target/`, to be looked at, and not one more in the machine's.
fn home(name: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn stdout(out: &Output) -> String {
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// The number after `"key":` in a line of JSON.
fn field(json: &str, key: &str) -> f64 {
    let rest =
        &json[json.find(&format!("\"{key}\":")).unwrap_or_else(|| panic!("no {key} in {json}")) + key.len() + 3..];
    rest[..rest.find([',', '}']).unwrap()].parse().unwrap()
}

const KITT_PEAK: [&str; 7] = ["--offline", "--lat", "31.9583", "--lon", "-111.5967", "--elev", "2096"];

#[test]
fn info_json_agrees_with_horizons() {
    // a row of tests/fixtures/horizons/jupiter_kittpeak.txt: JD 2461212.4310 = 2026-06-20 22:20:38.4 UTC,
    // astrometric RA 119.836064 Dec +21.045194, airless azimuth 228.450467 elevation 74.355629, magnitude -1.827
    let h = home("info");
    let out = stdout(&nebo(
        &h,
        &[&KITT_PEAK[..], &["info", "jupiter", "--json", "--time", "2026-06-20T22:20:38.4"]].concat(),
    ));
    assert!(
        out.starts_with("{\"name\":\"Jupiter\",\"kind\":\"planet\",\"time_utc\":\"2026-06-20T22:20:38Z\""),
        "{out}"
    );
    assert!(out.contains("\"location_source\":\"as given\""));
    for (key, want, tolerance) in [
        ("ra_j2000_deg", 119.836064, 0.0005),
        ("dec_j2000_deg", 21.045194, 0.0005),
        // 74 degrees up, the azimuth turns 52 arcsec per second of time, and UT1 is not UTC
        ("az_deg", 228.450467, 0.03),
        ("alt_deg", 74.355629, 0.005),
        ("mag", -1.827, 0.1),
        ("lat_deg", 31.9583, 1e-9),
    ] {
        assert!((field(&out, key) - want).abs() < tolerance, "{key}: {} against {want}", field(&out, key));
    }
    assert!(
        out.contains("\"rise_utc\":\"2026-06-2")
            && out.contains("\"always_up\":false")
            && out.trim_end().ends_with('}')
    );
}

#[test]
fn info_text_for_a_star_a_messier_object_and_the_moon() {
    let h = home("text");
    let run = |what: &str| stdout(&nebo(&h, &[&KITT_PEAK[..], &["info", what, "--time", "2026-12-02T05:00"]].concat()));
    let vega = run("alpha lyr");
    assert!(vega.starts_with("Vega: star, α Lyr, 3 Lyr, HR 7001, HIP 91262\n"), "{vega}");
    assert!(
        vega.contains("from      31.96°N 111.60°W (as given)")
            && vega.contains("J2000     RA 18h 36m 56.")
            && vega.contains("magnitude 0.0")
    );
    let m31 = run("andromeda galaxy");
    assert!(m31.starts_with("M31: galaxy, Andromeda Galaxy, NGC 224\n") && m31.contains("Dec +41° 16′"), "{m31}");
    let moon = run("moon");
    assert!(moon.contains(" km   diameter ") && moon.contains("% lit, ") && moon.contains("of the Sun"), "{moon}");
    // Polaris from Kitt Peak, Canopus from Greenwich
    assert!(run("polaris").contains("never sets here"));
    let canopus = stdout(&nebo(&h, &["--offline", "--city", "london, gb", "info", "canopus"]));
    assert!(
        canopus.contains("from      London, GB 51.51°N 0.13°W (city centre)") && canopus.contains("never rises here"),
        "{canopus}"
    );
}

#[test]
fn once_prints_a_frame_in_three_formats() {
    let h = home("once");
    let args = |extra: &[&'static str]| {
        [&KITT_PEAK[..], &["--once", "--utc", "--time", "2026-12-02T05:00", "--size", "100x30"], extra].concat()
    };
    let text = stdout(&nebo(&h, &args(&[])));
    assert_eq!(text.lines().count(), 30);
    assert!(
        text.starts_with(" nebo  2026-12-02 05:00:00 UTC  paused")
            && text.contains("Saturn")
            && text.contains("31.96°N 111.60°W"),
        "{text}"
    );
    assert!(!text.contains('\x1b'), "piped output is plain");
    let ansi = stdout(&nebo(&h, &args(&["--ansi"])));
    assert!(ansi.contains("\x1b[38;5;") && ansi.lines().count() == 30, "256 colours without COLORTERM");
    let svg = stdout(&nebo(
        &h,
        &args(&["--svg", "--at", "m42", "--fov", "30", "--show", "messier,altaz", "--hide", "ground"]),
    ));
    assert!(svg.starts_with("<svg ") && svg.contains(">M42<") && svg.trim_end().ends_with("</svg>"));
}

#[test]
fn a_saved_location_is_used_until_flags_say_otherwise() {
    let h = home("save");
    let saved = nebo(&h, &["--offline", "--lat", "52.8125", "--lon", "6.3961", "--save", "info", "sun", "--json"]);
    assert!(String::from_utf8_lossy(&saved.stderr).starts_with("saved 52.81°N 6.40°E to "), "{saved:?}");
    assert!(stdout(&saved).contains("\"location_source\":\"saved\""));
    let later = stdout(&nebo(&h, &["--offline", "info", "sun", "--json"]));
    assert!(
        (field(&later, "lat_deg") - 52.8125).abs() < 1e-9 && later.contains("\"location_source\":\"saved\""),
        "{later}"
    );
    let elsewhere = stdout(&nebo(&h, &["--offline", "--lat", "-33.9", "--lon", "18.4", "info", "sun", "--json"]));
    assert!((field(&elsewhere, "lat_deg") + 33.9).abs() < 1e-9);
    // with nothing saved and no network, the time zone decides, and says so
    let guess = stdout(&nebo(&home("guess"), &["--offline", "info", "sun", "--json"]));
    assert!(
        guess.contains("\"location_source\":\"guessed from your time zone")
            || guess.contains("\"location_source\":\"no location found"),
        "{guess}"
    );
    std::fs::remove_dir_all(&h).unwrap();
}

#[test]
fn mistakes_are_explained() {
    let h = home("errors");
    for (args, says) in [
        (&["--frobnicate"][..], "unknown option --frobnicate"),
        (&["--lat", "52"], "--lat and --lon come as a pair"),
        (&["--lat", "152", "--lon", "0"], "latitude is -90..90"),
        (&["--lat", "north", "--lon", "0"], "'north' is not a number"),
        (&["--time", "teatime"], "cannot read the time 'teatime'"),
        (&["--city", "Xyzzyville", "--once"], "no city like 'Xyzzyville'"),
        (&["info"], "nebo info WHAT?"),
        (&["--offline", "info", "planet nine"], "nothing called 'planet nine'"),
        (&["--offline", "--once", "--fov", "1"], "--fov: from 2 to 240 degrees"),
        (&["--offline", "--once", "--show", "unicorns"], "no layer called 'unicorns'"),
        (&["--size", "5x5"], "--size: from 20x5 to 1000x500"),
        (&["--lon"], "--lon needs a value"),
        (&["--lat", "nan", "--lon", "0"], "'nan' is not a number"),
        (&["--lat", "0", "--lon", "0", "--elev", "inf"], "'inf' is not a number"),
        (&["--lat", "0", "--lon", "0", "--elev", "40000"], "from -500 to 9000"),
        (&["--offline", "--once", "--look", "nan,10"], "--look: want two numbers"),
        (&["--offline", "--once", "--time", "2026-12-01T22:30+0100x"], "cannot read the time"),
        (&["--offline", "--save", "--once"], "--save: I do not know where you are"),
        (&["sideways"], "unexpected 'sideways'"),
        (&["--offline"], "not a terminal"),
    ] {
        let out = nebo(&h, args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && err.starts_with("nebo: ") && err.contains(says), "{args:?}: {err}");
        assert!(out.stdout.is_empty());
    }
    let help = stdout(&nebo(&h, &["--help"]));
    assert!(help.contains("nebo info OBJECT") && help.contains("--offline"));
    assert_eq!(stdout(&nebo(&h, &["--version"])), format!("nebo {}\n", env!("CARGO_PKG_VERSION")));
    // an argument that is not UTF-8 is refused, not panicked over
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let out = Command::new(env!("CARGO_BIN_EXE_nebo"))
            .arg(std::ffi::OsStr::from_bytes(b"veg\xff"))
            .env("PATH", h.join("no-programs-here"))
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.code() == Some(1) && err.contains("not UTF-8") && !err.contains("panicked"), "{err}");
    }
    // a negative number is a value, not an option; --key=value works too
    assert!(nebo(&h, &["--offline", "--lat=-33.9", "--lon", "-70.6", "info", "sun"]).status.success());
}

#[cfg(unix)]
#[test]
fn a_closed_pipe_ends_it_quietly() {
    // `nebo --once --size 1000x500 | head -1`: the reader leaves after the first line
    use std::io::Read;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Stdio;
    let h = home("pipe");
    let mut child = Command::new(env!("CARGO_BIN_EXE_nebo"))
        .args(["--offline", "--lat", "51.4769", "--lon", "0", "--once", "--text", "--size", "1000x500"])
        .env("XDG_CONFIG_HOME", h.join("config"))
        .env("XDG_CACHE_HOME", h.join("cache"))
        .env("PATH", h.join("no-programs-here"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = [0u8; 16];
    child.stdout.take().unwrap().read_exact(&mut first).unwrap(); // and the pipe closes here
    let out = child.wait_with_output().unwrap();
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.signal(), Some(13), "{:?}", out.status); // SIGPIPE, like any well-behaved filter
}

#[cfg(unix)]
#[test]
fn a_failed_lookup_is_not_repeated() {
    // a `curl` that writes down its calls and fails, first on the PATH: the first run asks both services,
    // saying who is asking; the second, a moment later, asks nobody and does not wait
    use std::os::unix::fs::PermissionsExt;
    let h = home("lookup");
    std::fs::create_dir_all(&h).unwrap();
    let (curl, calls) = (h.join("curl"), h.join("calls"));
    std::fs::write(&curl, format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 7\n", calls.display())).unwrap();
    std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
    for _ in 0..2 {
        let out = nebo_with_curl(&h, &["info", "sun", "--json"]);
        assert!(!stdout(&out).contains("IP address"));
        let asked = asked(&calls);
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert!(asked[0].contains("ipwho.is") && asked[1].contains("geojs.io"), "{asked:?}");
    }
    std::fs::remove_dir_all(&h).unwrap();
}

/// A cache folder holding the frozen traffic of the fixtures, and a `curl` on the PATH that writes down
/// what it is asked for and then fails: (home, the file of its calls).
#[cfg(unix)]
fn traffic_home(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let h = home(name);
    common::lay_out_cache(&h.join("cache/nebo/traffic"));
    let (curl, calls) = (h.join("curl"), h.join("calls"));
    std::fs::write(&curl, format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 7\n", calls.display())).unwrap();
    std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
    (h, calls)
}

#[cfg(unix)]
fn nebo_with_curl(h: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nebo"))
        .args(args)
        .env("XDG_CONFIG_HOME", h.join("config"))
        .env("XDG_CACHE_HOME", h.join("cache"))
        .env("PATH", h)
        .env("TMPDIR", h.join("tmp")) // a temporary file is the test's to find, not the machine's
        .env_remove("NEBO_OFFLINE")
        .env("TZ", "UTC")
        .output()
        .unwrap()
}

/// The URLs in the file of the fake curl's calls; every call having said who was asking, "nebo" and its
/// version, as JPL's fair-use policy wants of a program.
#[cfg(unix)]
fn asked(calls: &std::path::Path) -> Vec<String> {
    let all = std::fs::read_to_string(calls).unwrap_or_default();
    // the whole of what nebo calls itself, contact and all once there is one; the URL is the last word
    let name = format!(" -A {} --max-time ", nebo::store::USER_AGENT);
    for call in all.lines() {
        assert!(call.contains(&name), "anonymous: {call}");
    }
    all.lines().filter_map(|call| call.split_whitespace().last()).map(str::to_string).collect()
}

#[cfg(unix)]
#[test]
fn offline_the_traffic_comes_from_the_cache_and_nothing_is_asked() {
    let (h, calls) = traffic_home("traffic-offline");
    let la_palma = ["--offline", "--lat", "28.7606", "--lon", "-17.8816", "--elev", "2396"];
    let run = |rest: &[&str]| stdout(&nebo_with_curl(&h, &[&la_palma[..], rest].concat()));
    // the station: where it is, and its passes with the ones that can be seen marked
    let iss = run(&["info", "iss", "--time", "2026-12-01T19:00"]);
    assert!(iss.starts_with("ISS: satellite, ISS (ZARYA), no. 25544, 1998-067A"), "{iss}");
    assert!(iss.contains("elements  of 2026-11-30 21:04 UTC, 22 h before this moment"), "{iss}");
    assert!(iss.contains("passes above 10° in the next three days"), "{iss}");
    // thirteen of them, to the evening of the 4th; the three with a star are the three that culminate in
    // sunlight over a dark La Palma, the evening ones (the rest are by day, or in the Earth's shadow)
    let passes: Vec<&str> = iss.lines().skip_while(|l| !l.contains("passes above")).skip(1).collect();
    assert_eq!(passes.len(), 13, "{iss}");
    let starred: Vec<&str> = passes.iter().filter(|l| l.starts_with("  * ")).map(|l| &l[4..14]).collect();
    assert_eq!(starred, ["2026-12-01", "2026-12-02", "2026-12-03"], "{iss}");
    for peak in ["19:20:24", "20:08:47", "19:20:51"] {
        assert!(passes.iter().any(|l| l.starts_with("  * ") && l.contains(&format!("  {peak} at "))), "{peak}: {iss}");
    }
    assert!(passes[12].starts_with("    2026-12-04 18:2"), "{iss}");
    let json = run(&["info", "iss", "--json", "--time", "2026-12-01T19:00"]);
    assert!(json.starts_with("{\"name\":\"ISS\"") && json.contains("\"passes\":[{\"rise_utc\":\"2026-12-0"), "{json}");
    assert_eq!((json.matches("\"visible\":true").count(), json.matches("\"visible\":false").count()), (3, 10));
    assert!((400.0..440.0).contains(&field(&json, "height_km")), "{json}");
    // a geostationary satellite does not pass: it is there, and the list says so (GOES 14 stands over the
    // Indian Ocean now, nearly overhead from the equator at 61 E)
    let under =
        |rest: &[&str]| stdout(&nebo_with_curl(&h, &[&["--offline", "--lat", "0", "--lon", "61"], rest].concat()));
    let goes = under(&["info", "goes 14", "--time", "2026-12-01T19:00"]);
    assert!(goes.contains("up throughout") && !goes.contains("no pass"), "{goes}");
    let goes = under(&["info", "goes 14", "--json", "--time", "2026-12-01T19:00"]);
    assert!(goes.contains("\"passes\":[{\"rise_utc\":null,") && goes.contains("\"set_utc\":null"), "{goes}");
    // Clipper at its closest, 5,700 km from La Palma and 15 degrees up in the south-east
    let clipper = run(&["info", "europa clipper", "--time", "2026-12-03T20:14"]);
    assert!(
        clipper.contains("closest   2026-12-03 20:14 UTC: 9,607 km from the Earth's centre at 14.7 km/s"),
        "{clipper}"
    );
    assert!(clipper.contains("azimuth 150.") && clipper.contains("altitude +15."), "{clipper}");
    // a frame says how many are up and when their orbits were measured
    let frame = run(&["--once", "--text", "--size", "120x40", "--utc", "--time", "2026-12-03T20:14"]);
    assert!(frame.contains("satellites up") && frame.contains("orbits measured 3 d ago"), "{frame}");
    assert!(frame.contains("passing the Earth this week (w)"), "{frame}");
    // two weeks on, the elements are not used: not in the picture, and not for an answer
    let later = run(&["--once", "--text", "--size", "120x40", "--utc", "--time", "2026-12-20T20:00"]);
    assert!(later.contains("the elements are more than two weeks from this date"), "{later}");
    let stale = nebo_with_curl(&h, &[&la_palma[..], &["info", "iss", "--time", "2026-12-20T20:00"]].concat());
    let said = String::from_utf8_lossy(&stale.stderr);
    assert!(!stale.status.success() && said.contains("they no longer say where it is"), "{said}");
    assert!(stale.stdout.is_empty(), "half an answer before the error");
    // near the end of their two weeks the list of passes stops with them, and says so
    let last = run(&["info", "iss", "--time", "2026-12-13T12:00"]);
    assert!(last.contains("passes above 10° until its elements run out on 2026-12-14 21:04 UTC"), "{last}");
    // a satellite that has come down, by its own elements, since they were made (the station's, with the
    // drag of a brick): that is what is said, and not that the elements are old
    let cache = h.join("cache/nebo/traffic");
    let table = std::fs::read_to_string(cache.join("gp-visual.csv")).unwrap();
    let mut brick: Vec<&str> = table.lines().find(|l| l.starts_with("ISS (ZARYA)")).unwrap().split(',').collect();
    (brick[0], brick[3], brick[11], brick[14]) = ("BRICK", "16.45", "99001", ".05"); // name, revs a day, number, B*
    std::fs::write(cache.join("gp-visual.csv"), format!("{}\n{}\n", table.trim_end(), brick.join(","))).unwrap();
    let down = nebo_with_curl(&h, &[&la_palma[..], &["info", "brick", "--time", "2026-12-01T19:00"]].concat());
    let said = String::from_utf8_lossy(&down.stderr);
    assert!(!down.status.success() && said.contains("by them it has come down"), "{said}");
    // one list of the two: the frame says that this is not the whole set
    std::fs::remove_file(cache.join("gp-stations.csv")).unwrap();
    let half = run(&["--once", "--text", "--size", "200x40", "--utc", "--hide", "rocks", "--time", "2026-12-03T20:14"]);
    assert!(half.contains("part of the bright set is missing"), "{half}");
    // a name that is no satellite's here does not become the star that has its letters in it
    let none = nebo_with_curl(&h, &[&la_palma[..], &["info", "starlink-99999"]].concat());
    assert!(String::from_utf8_lossy(&none.stderr).contains("offline: only what is in the cache"));
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    let none = nebo_with_curl(&h, &[&la_palma[..], &["info", "iss"]].concat());
    let said = String::from_utf8_lossy(&none.stderr);
    assert!(
        !none.status.success() && said.contains("nothing called 'iss'") && said.contains("did you mean Meissa?"),
        "{said}"
    );
    // with the layers off, their names are not looked for at all; a star by its own name still is
    assert!(
        stdout(&nebo_with_curl(&h, &["--lat", "0", "--lon", "0", "--hide", "satellites,rocks", "info", "vega"]))
            .starts_with("Vega")
    );
    // none of which touched the network
    assert_eq!(asked(&calls), Vec::<String>::new());
    std::fs::remove_dir_all(&h).unwrap();
}

#[cfg(unix)]
#[test]
fn what_is_asked_of_the_network_says_nothing_about_the_observer() {
    use std::os::unix::fs::PermissionsExt;
    // Online, with an empty cache and a curl that writes every request down. First one that fails; then one
    // that hands out the fixtures for the lists, so that the request for a track is made too.
    let (h, calls) = traffic_home("traffic-online");
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    let site = ["--lat", "12.3456", "--lon", "65.4321", "--name", "Secret Base", "--elev", "777"];
    let run = |rest: &[&str]| nebo_with_curl(&h, &[&site[..], rest].concat());
    // Now, whenever that is (today's elements are only asked for when the date on the screen is near
    // today): the first list of the bright set, and the first of the two weeks of rocks around today. Not
    // the second of either, since the first got no answer; and no track, since no list came.
    let once = ["--once", "--text", "--size", "80x24"];
    assert!(stdout(&run(&once)).contains("Secret Base"));
    let groups = [
        "https://celestrak.org/NORAD/elements/gp.php?GROUP=stations&FORMAT=csv",
        "https://celestrak.org/NORAD/elements/gp.php?GROUP=visual&FORMAT=csv",
    ];
    // a close-approach list is asked for with two dates and nothing else
    let dates = |url: &str| {
        let rest = url.strip_prefix("https://ssd-api.jpl.nasa.gov/cad.api?date-min=")?;
        let (min, max) = rest.strip_suffix("&dist-max=10LD&fullname=true")?.split_once("&date-max=")?;
        let date = |d: &str| d.len() == 10 && d.chars().all(|c| c.is_ascii_digit() || c == '-');
        (date(min) && date(max)).then(|| (min.to_string(), max.to_string()))
    };
    let urls = asked(&calls);
    assert_eq!(urls.len(), 2, "{urls:?}");
    assert!(urls[0] == groups[0] && dates(&urls[1]).is_some(), "{urls:?}");
    // the failures are remembered: a second run asks for nothing
    run(&once);
    assert_eq!(asked(&calls).len(), 2);
    // a date generations away, on a cache that remembers nothing: today's elements say nothing about it,
    // and CelesTrak is not asked for them. The week's rocks are another matter
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    std::fs::remove_file(&calls).unwrap();
    run(&["--time", "2150-06-01T12:00", "--once", "--text", "--size", "80x24"]);
    let far = asked(&calls);
    assert!(far.len() == 1 && dates(&far[0]).is_some_and(|d| d.0.starts_with("2150-05-")), "{far:?}");
    // and a generation back: the past is no nearer to today's elements than the future
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    std::fs::remove_file(&calls).unwrap();
    run(&["--time", "1990-06-01T12:00", "--once", "--text", "--size", "80x24"]);
    let far = asked(&calls);
    assert!(far.len() == 1 && dates(&far[0]).is_some_and(|d| d.0.starts_with("1990-05-")), "{far:?}");

    // a curl that answers: the fixture for whatever list is asked for, nothing for a track
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/traffic");
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> '{calls}'\nwhile [ $# -gt 1 ]; do [ \"$1\" = -o ] && out=$2; shift; done\n\
         case \"$1\" in\n*gp.php*) /bin/cp '{f}/gp.csv' \"$out\";;\n\
         *date-min=2026-11-24*) /bin/cp '{f}/cad-351624.json' \"$out\";;\n\
         *date-min=2026-12-01*) /bin/cp '{f}/cad-351625.json' \"$out\";;\n*) printf 403; exit 0;;\nesac\nprintf 200\n",
        calls = calls.display(),
        f = fixtures.display()
    );
    std::fs::write(h.join("curl"), script).unwrap();
    std::fs::set_permissions(h.join("curl"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    std::fs::remove_file(&calls).unwrap();
    let out = run(&["--time", "2026-12-03T20:14", "--once", "--text", "--size", "120x40", "--at", "europa clipper"]);
    let urls = asked(&calls);
    assert!(stdout(&out).contains("passing the Earth this week"), "{}\n{urls:?}", stdout(&out));
    // the elements are asked for only if the test is run within two weeks of that evening; what goes to JPL
    // does not depend on the day: the two weeks around the flyby, and one track
    let (celestrak, jpl): (Vec<&String>, Vec<&String>) = urls.iter().partition(|u| u.contains("celestrak"));
    assert!(celestrak.is_empty() || celestrak == groups, "{urls:?}");
    assert_eq!(jpl.len(), 3, "{urls:?}");
    assert_eq!(dates(jpl[0]), Some(("2026-11-24".into(), "2026-12-01".into())));
    assert_eq!(dates(jpl[1]), Some(("2026-12-01".into(), "2026-12-08".into())));
    // the track is the one that was asked for by name: what it is, the Earth's centre, and when
    assert!(
        jpl[2].starts_with("https://ssd.jpl.nasa.gov/api/horizons.api?format=text&COMMAND=%27-159%27"),
        "{}",
        jpl[2]
    );
    assert!(jpl[2].contains("CENTER=%27500%40399%27") && jpl[2].contains("&TLIST=%272461"), "{}", jpl[2]);
    for secret in ["12.3", "65.4", "Secret", "777", "lat", "lon", "elev", "SITE", "COORD"] {
        assert!(!urls.concat().contains(secret), "{secret} in {urls:?}");
    }
    // the refusal of the track (HTTP 403) is remembered for a day, the lists are fresh: nothing more
    run(&["--time", "2026-12-03T20:14", "--once", "--text", "--at", "europa clipper"]);
    assert_eq!(asked(&calls).len(), urls.len());

    // a question about a satellite is CelesTrak's to answer: JPL is not asked for the week's rocks as well
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    std::fs::remove_file(&calls).unwrap();
    run(&["info", "iss"]);
    assert_eq!(asked(&calls), groups);
    std::fs::remove_dir_all(&h).unwrap();
}

#[cfg(unix)]
#[test]
fn nebo_offline_in_the_environment_keeps_it_off_the_network() {
    // No place given and nothing in the cache: left to itself nebo asks where it is, and for the traffic.
    let (h, calls) = traffic_home("env-offline");
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    let once = |offline: Option<&str>| {
        let mut nebo = Command::new(env!("CARGO_BIN_EXE_nebo"));
        nebo.args(["--once", "--text", "--size", "80x24"])
            .env("XDG_CONFIG_HOME", h.join("config"))
            .env("XDG_CACHE_HOME", h.join("cache"))
            .env("PATH", &h)
            .env("TZ", "UTC")
            .env_remove("NEBO_OFFLINE");
        if let Some(value) = offline {
            nebo.env("NEBO_OFFLINE", value);
        }
        nebo.output().unwrap()
    };
    // with the variable saying no, or not there: the two location services, a list of satellites, a week of rocks
    for no in [None, Some("false"), Some("0"), Some("")] {
        let _ = std::fs::remove_dir_all(h.join("cache"));
        let _ = std::fs::remove_file(&calls);
        assert!(once(no).status.success());
        let urls = asked(&calls);
        assert_eq!(urls.len(), 4, "{no:?}: {urls:?}");
        assert!(urls[0].contains("ipwho.is") && urls[2].contains("celestrak.org") && urls[3].contains("cad.api"));
    }
    // with it saying yes, in either spelling: nothing at all, and the frame is drawn all the same
    let _ = std::fs::remove_dir_all(h.join("cache"));
    std::fs::remove_file(&calls).unwrap();
    for yes in ["true", "1", " TRUE "] {
        let out = once(Some(yes));
        assert!(stdout(&out).contains(" nebo  "), "{yes}");
    }
    assert_eq!(asked(&calls), Vec::<String>::new());
    // a value that is neither is not taken for a no
    let out = once(Some("yes"));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("NEBO_OFFLINE is 'yes'"), "{said}");
    assert_eq!(asked(&calls), Vec::<String>::new());
    std::fs::remove_dir_all(&h).unwrap();
}

/// What is nebo's own about `nebo update` (tests/update.rs has the rest): it will not ask when told to stay
/// offline, it reads its command line, and its news ends quietly when nobody is left to read it.
#[cfg(unix)]
#[test]
fn update_keeps_to_the_rules_of_the_house() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::ExitStatusExt;
    // a receipt that makes this build the installer's own, and a curl that writes down what it is asked
    // and answers as GitHub would, with a release far ahead
    let h = home("update");
    std::fs::create_dir_all(h.join("config/nebo")).unwrap();
    let here = std::path::Path::new(env!("CARGO_BIN_EXE_nebo")).parent().unwrap().display();
    std::fs::write(h.join("config/nebo/nebo-receipt.json"), format!(r#"{{"install_prefix":"{here}"}}"#)).unwrap();
    let calls = h.join("calls");
    let curl = format!(
        "#!/bin/sh\necho \"$@\" >> '{}'\n\
         printf 'HTTP/2 302 \\r\\nlocation: https://github.com/dmitryduev/nebo/releases/tag/v99.0.0\\r\\n\\r\\n'\n",
        calls.display()
    );
    std::fs::write(h.join("curl"), curl).unwrap();
    std::fs::set_permissions(h.join("curl"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let said = |out: &Output| String::from_utf8_lossy(&out.stderr).into_owned();
    // offline, by the flag or by the environment: it refuses, and nobody is asked
    let out = nebo_with_curl(&h, &["--offline", "update"]);
    assert!(!out.status.success() && said(&out).contains("this nebo is offline"), "{}", said(&out));
    let mut nebo = Command::new(env!("CARGO_BIN_EXE_nebo"));
    nebo.args(["update", "--check"]).env("XDG_CONFIG_HOME", h.join("config")).env("PATH", &h);
    let out = nebo.env("NEBO_OFFLINE", "1").output().unwrap();
    assert!(!out.status.success() && said(&out).contains("this nebo is offline"), "{}", said(&out));
    assert!(!calls.exists());
    // a nebo that is not the installer's is told that first, offline or not
    let other = nebo_with_curl(&h.join("nowhere"), &["--offline", "update"]);
    assert!(said(&other).contains("was not put there by its installer"), "{}", said(&other));
    // mistakes on the command line
    for (args, says) in
        [(&["update", "now"][..], "takes nothing but --check"), (&["--check"], "--check goes with update")]
    {
        let out = nebo_with_curl(&h, args);
        assert!(!out.status.success() && said(&out).contains(says), "{}", said(&out));
    }
    assert!(!calls.exists());
    // online, the one question goes out, saying who asks
    assert!(stdout(&nebo_with_curl(&h, &["update", "--check"])).contains("nebo v99.0.0 is out"));
    let notes = std::fs::read_to_string(&calls).unwrap();
    assert!(notes.ends_with(" --head https://github.com/dmitryduev/nebo/releases/latest\n"), "{notes}");
    let name = format!(" --user-agent {} ", nebo::store::USER_AGENT);
    assert!(notes.lines().count() == 1 && notes.contains(&name), "{notes}");
    // `nebo update --check | true`: the reader is gone before the news is printed. nebo ends as `cat` would,
    // by the signal, and not with a panic about a broken pipe
    let mut child = Command::new(env!("CARGO_BIN_EXE_nebo"))
        .args(["update", "--check"])
        .env("XDG_CONFIG_HOME", h.join("config"))
        .env("PATH", &h)
        .env_remove("NEBO_OFFLINE")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!((out.status.signal(), said(&out).as_str()), (Some(13), ""), "{:?}", out.status);
    std::fs::remove_dir_all(&h).unwrap();
}

/// The Python tools that ask JPL and CelesTrak for the fixtures say who they are in the same words: they
/// read the two lines of Cargo.toml that the constant is made of.
#[test]
fn the_tools_name_themselves_as_nebo_does() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let value = |key: &str| {
        let line = manifest.lines().find(|l| l.starts_with(&format!("{key} = \""))).unwrap();
        line.split('"').nth(1).unwrap().to_string()
    };
    assert_eq!(nebo::store::USER_AGENT, format!("nebo/{} (+{})", value("version"), value("repository")));
    let how = r#"USER_AGENT = "nebo/{} (+{})".format(*re.search(r'^version = "(.+?)"[\s\S]*?^repository = "(.+?)"'"#;
    for tool in ["tools/fetch_horizons.py", "tools/sat_oracle.py"] {
        let source = std::fs::read_to_string(root.join(tool)).unwrap();
        assert!(source.contains(how) && source.contains("\"-A\", USER_AGENT"), "{tool}");
    }
}

#[cfg(unix)]
#[test]
fn a_cache_that_cannot_be_written_is_not_fetched_into() {
    // the attempt could not be remembered, so it would be made again on every run: it is not made at all
    let (h, calls) = traffic_home("traffic-readonly");
    std::fs::remove_dir_all(h.join("cache")).unwrap();
    std::fs::write(h.join("cache"), "a file where the folder should be").unwrap();
    for _ in 0..2 {
        let out = nebo_with_curl(&h, &["--lat", "51.4769", "--lon", "0", "--once", "--text", "--size", "80x24"]);
        assert!(stdout(&out).contains("51.48°N"));
    }
    assert_eq!(asked(&calls), Vec::<String>::new());
    std::fs::remove_dir_all(&h).unwrap();
}
