//! The four friends of the app (#579), drawn for a terminal (#607).
//!
//! Each is 12×8 pixels, two pixels to a character cell, so a friend is
//! [`COLUMNS`]×[`ROWS`]. The art is constant and nothing is decoded. A friend
//! has two steps and only changes between them while something is running; the
//! caller picks the step from the elapsed time, so no state is kept here.
//!
//! These are the only colours outside the terminal's own sixteen. They are
//! mid-tones that hold on light and dark, and nothing is said by them alone.

use std::time::Duration;

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

use crate::services::one_button_clean::selection::Source;

pub const COLUMNS: usize = 12;
pub const ROWS: usize = 4;
const GUTTER: &str = "  ";

/// How long one step lasts, and so how often a working screen is drawn.
pub const STEP: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crew {
    Dusty,
    Bricks,
    Twig,
    Tally,
}

/// The friend who owns a group in the app.
impl From<Source> for Crew {
    fn from(source: Source) -> Self {
        match source {
            Source::Cache => Self::Dusty,
            Source::Project => Self::Bricks,
            Source::Worktree => Self::Twig,
        }
    }
}

type Picture = [&'static str; ROWS * 2];

// L G O B body · D feet and shade · K eye · W white · Y yellow · R coral ·
// C crate · S leaf
const DUSTY: Picture = [
    ".....LL.....",
    ".R.LLLLL....",
    ".YLLLLLLL...",
    ".YLLLKLKL...",
    ".RLLLLLLLRR.",
    "..LLLLLLL.R.",
    "...LLLLL..YY",
    "...dd.dd....",
];
const BRICKS: Picture = [
    "....YYYY....",
    "...YYYYYY...",
    "..YYYYYYYY..",
    "...OKOOKO...",
    "..OOOOOOOO..",
    "..OCCYYCCO..",
    "...CCYYCC...",
    "...oo..oo...",
];
const TWIG: Picture = [
    "..SSS.SSS...",
    "....SSS.....",
    "...GGGG.....",
    "..GGGGGG....",
    "..GGKGKG....",
    "..GGGGGGGR..",
    "..GGGGGG....",
    "...gg.gg....",
];
const TALLY: Picture = [
    ".....Y......",
    ".....B......",
    "...BBBBBB...",
    "..BBWWWWBB.Y",
    "..BBWKKWBBB.",
    ".BBBWWWWBB..",
    "...BBBBBB...",
    "...bb..bb...",
];

impl Crew {
    fn picture(self) -> Picture {
        match self {
            Self::Dusty => DUSTY,
            Self::Bricks => BRICKS,
            Self::Twig => TWIG,
            Self::Tally => TALLY,
        }
    }

    /// The feet of the second step.
    fn stride(self) -> &'static str {
        match self {
            Self::Dusty => "..dd...dd...",
            Self::Bricks => "..oo....oo..",
            Self::Twig => "..gg...gg...",
            Self::Tally => "..bb....bb..",
        }
    }

    pub fn draw(self, stride: bool, color: bool) -> [Line<'static>; ROWS] {
        let mut picture = self.picture();
        if stride {
            picture[ROWS * 2 - 1] = self.stride();
        }
        std::array::from_fn(|row| {
            let upper = picture[row * 2].bytes();
            let lower = picture[row * 2 + 1].bytes();
            Line::from_iter(upper.zip(lower).map(|(up, down)| cell(up, down, color)))
        })
    }
}

/// Whether `elapsed` falls on the second step.
pub fn is_stride(elapsed: Duration) -> bool {
    (elapsed.as_millis() / STEP.as_millis()) % 2 == 1
}

/// Two pixels as one character. Without colour the eyes are left open, so a
/// friend still has a face.
fn cell(up: u8, down: u8, color: bool) -> Span<'static> {
    let pixel = |code| ink(code).filter(|_| color || code != b'K');
    match (pixel(up), pixel(down)) {
        (None, None) => Span::raw(" "),
        (Some(_), Some(_)) if !color => Span::raw("█"),
        (Some(_), None) if !color => Span::raw("▀"),
        (None, Some(_)) if !color => Span::raw("▄"),
        (Some(up), None) => Span::styled("▀", Style::new().fg(up)),
        (None, Some(down)) => Span::styled("▄", Style::new().fg(down)),
        (Some(up), Some(down)) => Span::styled("▀", Style::new().fg(up).bg(down)),
    }
}

fn ink(code: u8) -> Option<Color> {
    Some(Color::Indexed(match code {
        b'L' => 146,
        b'd' => 103,
        b'O' => 209,
        b'o' => 166,
        b'G' => 114,
        b'g' => 71,
        b'S' => 71,
        b'B' => 69,
        b'b' => 62,
        b'K' => 234,
        b'W' => 255,
        b'Y' => 221,
        b'R' => 203,
        b'C' => 180,
        _ => return None,
    }))
}

/// A friend with up to [`ROWS`] lines of text at their side.
pub fn beside(friend: [Line<'static>; ROWS], text: Vec<Line<'static>>) -> Vec<Line<'static>> {
    let mut text = text.into_iter();
    friend
        .into_iter()
        .map(|mut line| {
            line.push_span(GUTTER);
            if let Some(said) = text.next() {
                line.extend(
                    said.spans
                        .into_iter()
                        .map(|span| span.patch_style(said.style)),
                );
            }
            line
        })
        .collect()
}

/// Columns left for text beside a friend.
pub fn room_beside(columns: usize) -> usize {
    columns.saturating_sub(COLUMNS + GUTTER.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Crew; 4] = [Crew::Dusty, Crew::Bricks, Crew::Twig, Crew::Tally];

    #[test]
    fn every_friend_fills_the_same_box_in_known_colours() {
        for friend in ALL {
            for row in friend.picture().iter().chain([&friend.stride()]) {
                assert_eq!(row.len(), COLUMNS, "{friend:?}: {row}");
                for code in row.bytes() {
                    assert!(code == b'.' || ink(code).is_some(), "{friend:?}: {row}");
                }
            }
            for line in friend.draw(false, true) {
                assert_eq!(line.width(), COLUMNS);
            }
        }
    }

    #[test]
    fn a_step_moves_the_feet_and_nothing_else() {
        for friend in ALL {
            let (still, moved) = (friend.draw(false, true), friend.draw(true, true));
            assert_eq!(still[..ROWS - 1], moved[..ROWS - 1]);
            assert_ne!(still[ROWS - 1], moved[ROWS - 1]);
        }
    }

    #[test]
    fn a_friend_has_a_face_without_colour() {
        for friend in ALL {
            let lines = friend.draw(false, false);
            let coloured = friend.draw(false, true);
            assert!(lines
                .iter()
                .flat_map(|line| &line.spans)
                .all(|span| span.style == Style::new()));
            let holes = lines
                .iter()
                .zip(&coloured)
                .any(|(plain, full)| plain.to_string().contains(['▀', '▄']) && full.width() > 0);
            assert!(holes, "{friend:?}");
        }
    }
}
