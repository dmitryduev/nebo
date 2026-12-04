//! Whole screens as text, pinned: Greenwich, 2026-12-01 22:00 UTC, looking south. Orion is climbing in the
//! south-east, Saturn is past the meridian, and none of it may move by a dot without `cargo insta review`.

mod common;

use nebo::app::App;
use nebo::astro::{Site, jd_from_ymd};
use nebo::export;
use nebo::location::{Location, Source};
use nebo::objects::{search, search_all};
use nebo::render::Palette;
use nebo::traffic::{SatSet, Set, load_rocks};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn app() -> App {
    let greenwich =
        Location { site: Site::from_deg(51.4769, 0.0, 46.0), name: "Greenwich".into(), source: Source::Flags };
    let mut app = App::new(greenwich, jd_from_ymd(2026, 12, 1.0) + 22.0 / 24.0, 0.0, Palette::Mono);
    app.local_time = false; // the machine's time zone is not part of the picture
    app
}

fn frame(app: &mut App, w: u16, h: u16) -> String {
    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
    app.refresh(app.clock.now());
    app.draw(buf.area, &mut buf);
    export::text(&buf)
}

#[test]
fn frame_80x24() {
    insta::assert_snapshot!(frame(&mut app(), 80, 24));
}

#[test]
fn frame_120x40() {
    insta::assert_snapshot!(frame(&mut app(), 120, 40));
}

#[test]
fn frame_200x60() {
    insta::assert_snapshot!(frame(&mut app(), 200, 60));
}

#[test]
fn frame_200x60_everything_on_around_orion() {
    let mut app = app();
    let orion = search("betelgeuse", 1)[0];
    app.selected = Some(orion);
    (app.view.az, app.view.alt) = nebo::astro::az_alt(orion.enu(&app.sky));
    app.view.fov = 50f64.to_radians();
    app.layers.messier = true;
    app.layers.altaz_grid = true;
    app.layers.equatorial_grid = true;
    app.layers.ecliptic = true;
    insta::assert_snapshot!(frame(&mut app, 200, 60));
}

/// La Palma on the evening of 3 December 2026, with the frozen element sets and the week's rocks of the
/// fixtures: Europa Clipper is about to cross the southern sky.
fn traffic_app(name: &str, time_of_day: f64) -> App {
    let la_palma =
        Location { site: Site::from_deg(28.7606, -17.8816, 2396.0), name: "La Palma".into(), source: Source::Flags };
    let mut app = App::new(la_palma, jd_from_ymd(2026, 12, 3.0) + time_of_day / 24.0, 0.0, Palette::Mono);
    app.local_time = false;
    let fixtures = format!("{}/tests/fixtures/traffic", env!("CARGO_MANIFEST_DIR"));
    let elements = std::fs::read_to_string(format!("{fixtures}/gp.csv")).unwrap();
    app.set_sats(Set::Bright, SatSet::new(&[(elements, std::time::SystemTime::UNIX_EPOCH)]));
    let (cache, folder) = common::frozen_cache(name);
    load_rocks(&cache, app.clock.now(), &|_| false, &mut |rocks| app.set_rocks(rocks));
    std::fs::remove_dir_all(folder).unwrap();
    app.refresh(app.clock.now());
    app
}

#[test]
fn frame_200x60_traffic() {
    let mut app = traffic_app("frame-clipper", 20.0 + 12.0 / 60.0);
    let clipper = search_all("clipper", 1, &app.sky)[0];
    app.selected = Some(clipper);
    (app.view.az, app.view.alt) = nebo::astro::az_alt(clipper.enu(&app.sky));
    app.view.fov = 70f64.to_radians();
    insta::assert_snapshot!(frame(&mut app, 200, 60));
}

#[test]
fn frame_120x40_a_satellite_and_the_week() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut app = traffic_app("frame-week", 19.0);
    let iss = search_all("iss", 1, &app.sky)[0];
    app.selected = Some(iss);
    let first = frame(&mut app, 120, 40);
    app.on_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
    insta::assert_snapshot!(format!("{first}\n{}", frame(&mut app, 120, 40)));
}
