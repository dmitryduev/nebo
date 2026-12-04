//! A drawn frame as plain text, as text with ANSI colours, or as an SVG picture.

use ratatui::buffer::Buffer;
use ratatui::style::Color;
use std::fmt::Write;

/// The characters alone, one line per row, trailing blanks dropped: what the snapshot tests compare.
pub fn text(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in buf.area.top()..buf.area.bottom() {
        // a wide character (a CJK place name) owns the cell after it: skip that cell
        let mut skip = false;
        let row: String = (buf.area.left()..buf.area.right())
            .filter_map(|x| {
                let symbol = buf[(x, y)].symbol();
                let wide = unicode_width::UnicodeWidthStr::width(symbol) > 1;
                (!std::mem::replace(&mut skip, wide)).then_some(symbol)
            })
            .collect();
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

/// The frame with its colours as SGR escape sequences, for printing to a terminal.
pub fn ansi(buf: &Buffer) -> String {
    let sgr = |c: Color, base: u8| match c {
        Color::Rgb(r, g, b) => format!("{};2;{r};{g};{b}", base + 8),
        Color::Indexed(i) => format!("{};5;{i}", base + 8),
        _ => format!("{}", base + 9),
    };
    let mut out = String::new();
    for y in buf.area.top()..buf.area.bottom() {
        let mut last = None;
        let mut skip = false;
        for x in buf.area.left()..buf.area.right() {
            let c = &buf[(x, y)];
            if std::mem::replace(&mut skip, unicode_width::UnicodeWidthStr::width(c.symbol()) > 1) {
                continue;
            }
            if last != Some((c.fg, c.bg)) {
                let _ = write!(out, "\x1b[{};{}m", sgr(c.fg, 30), sgr(c.bg, 40));
                last = Some((c.fg, c.bg));
            }
            out.push_str(c.symbol());
        }
        out.push_str("\x1b[0m\n");
    }
    out
}

fn rgb(c: Color, default: [u8; 3]) -> [u8; 3] {
    match c {
        Color::Rgb(r, g, b) => [r, g, b],
        Color::Indexed(i) if i >= 232 => [8 + 10 * (i - 232); 3],
        Color::Indexed(i) if i >= 16 => {
            let v = |l: u8| if l == 0 { 0 } else { 55 + 40 * l };
            [v((i - 16) / 36), v((i - 16) / 6 % 6), v((i - 16) % 6)]
        }
        _ => default,
    }
}

/// The frame as an SVG. Braille dots are drawn as dots, not as font glyphs, so the star field looks the
/// same whatever fonts the viewer has; everything else is monospace text.
pub fn svg(buf: &Buffer) -> String {
    const CW: f64 = 9.0; // cell width and height in px: the 1:2 box of a terminal cell
    const CH: f64 = 18.0;
    let (cols, rows) = (buf.area.width as usize, buf.area.height as usize);
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let (w, h) = (cols as f64 * CW, rows as f64 * CH);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" \
         font-family=\"'SF Mono',Menlo,Consolas,'DejaVu Sans Mono',monospace\" font-size=\"15\">\n"
    );
    let _ = writeln!(out, "<rect width=\"{w}\" height=\"{h}\" fill=\"#06090f\"/>");
    // backgrounds: one rectangle per run of equal colour in a row
    let cell = |x: usize, y: usize| &buf[(buf.area.x + x as u16, buf.area.y + y as u16)];
    for y in 0..rows {
        let mut x = 0;
        while x < cols {
            let bg = cell(x, y).bg;
            let start = x;
            while x < cols && cell(x, y).bg == bg {
                x += 1;
            }
            let _ = writeln!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
                start as f64 * CW,
                y as f64 * CH,
                (x - start) as f64 * CW + 0.5,
                CH + 0.5,
                hex(rgb(bg, [6, 9, 15]))
            );
        }
    }
    // braille dots, one path per colour
    let mut dots: std::collections::BTreeMap<[u8; 3], String> = Default::default();
    let (mut texts, mut blocks) = (String::new(), String::new());
    for y in 0..rows {
        let mut x = 0;
        while x < cols {
            let c = cell(x, y);
            let ch = c.symbol().chars().next().unwrap_or(' ');
            if ('\u{2800}'..='\u{28ff}').contains(&ch) {
                let bits = ch as u32 - 0x2800;
                let path = dots.entry(rgb(c.fg, [200, 205, 214])).or_default();
                for (bit, dx, dy) in [
                    (0x01, 0, 0),
                    (0x02, 0, 1),
                    (0x04, 0, 2),
                    (0x40, 0, 3),
                    (0x08, 1, 0),
                    (0x10, 1, 1),
                    (0x20, 1, 2),
                    (0x80, 1, 3),
                ] {
                    if bits & bit != 0 {
                        // a dot of 2.8 px on a 4.5 px pitch, as an octagon: about what a terminal font draws
                        let (px, py) = (x as f64 * CW + 0.85 + 4.5 * dx as f64, y as f64 * CH + 0.85 + 4.5 * dy as f64);
                        let _ = write!(path, "M{} {py}h1.2l.8 .8v1.2l-.8 .8h-1.2l-.8 -.8v-1.2z", px + 0.8);
                    }
                }
                x += 1;
            } else if ('\u{2581}'..='\u{258f}').contains(&ch) {
                // eighth blocks, lower then left: rectangles, so that no font leaves gaps between them
                let n = ch as u32 - 0x2580;
                let (bw, bh) = if n <= 8 { (CW, CH * n as f64 / 8.0) } else { (CW * (16 - n) as f64 / 8.0, CH) };
                let _ = writeln!(
                    blocks,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
                    x as f64 * CW,
                    (y + 1) as f64 * CH - bh,
                    bw + 0.5,
                    bh + 0.5,
                    hex(rgb(c.fg, [200, 205, 214]))
                );
                x += 1;
            } else if ch == ' ' {
                x += 1;
            } else {
                // a run of text of one colour
                let (start, fg) = (x, c.fg);
                let mut run = String::new();
                while x < cols {
                    let c = cell(x, y);
                    let ch = c.symbol().chars().next().unwrap_or(' ');
                    if c.fg != fg
                        || ch == ' '
                        || ('\u{2800}'..='\u{28ff}').contains(&ch)
                        || ('\u{2581}'..='\u{258f}').contains(&ch)
                    {
                        break;
                    }
                    match ch {
                        '<' => run.push_str("&lt;"),
                        '>' => run.push_str("&gt;"),
                        '&' => run.push_str("&amp;"),
                        _ => run.push(ch),
                    }
                    x += 1;
                }
                let _ = writeln!(
                    texts,
                    "<text x=\"{}\" y=\"{}\" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\" fill=\"{}\">{run}</text>",
                    start as f64 * CW,
                    y as f64 * CH + 13.5,
                    (x - start) as f64 * CW,
                    hex(rgb(fg, [200, 205, 214]))
                );
            }
        }
    }
    out.push_str(&blocks);
    for (color, path) in dots {
        let _ = writeln!(out, "<path fill=\"{}\" d=\"{path}\"/>", hex(color));
    }
    out.push_str(&texts);
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    #[test]
    fn a_small_frame_exports_three_ways() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 2));
        buf[(0, 0)].set_char('⠁').set_fg(Color::Rgb(255, 0, 0));
        buf[(1, 0)].set_char('a').set_fg(Color::Indexed(196));
        buf[(2, 1)].set_char('<');
        buf[(3, 1)].set_char('▃').set_fg(Color::Rgb(0, 255, 0));
        assert_eq!(text(&buf), "⠁a\n  <▃\n");
        let a = ansi(&buf);
        assert!(a.starts_with("\x1b[38;2;255;0;0;49m⠁\x1b[38;5;196;49ma\x1b[39;49m  \x1b[0m\n"), "{a:?}");
        let s = svg(&buf);
        assert!(s.contains("<path fill=\"#ff0000\" d=\"M1.65 0.85h1.2l.8 .8v1.2l-.8 .8h-1.2l-.8 -.8v-1.2z\"/>"));
        assert!(s.contains("fill=\"#ff0000\">a</text>") && s.contains("&lt;</text>"));
        // the lower three eighths of the cell at column 3, row 1
        assert!(s.contains("<rect x=\"27\" y=\"29.25\" width=\"9.5\" height=\"7.25\" fill=\"#00ff00\"/>"), "{s}");
        assert!(s.starts_with("<svg") && s.ends_with("</svg>\n"));
    }
}
