//! 1:1 port of `packages/app/src/shell/navigation/glyphs.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationGlyphs {
    pub home: &'static str,
    pub pin: &'static str,
    pub activity: &'static str,
}

pub const NAVIGATION_GLYPHS: NavigationGlyphs = NavigationGlyphs {
    home: "M2.5 7 8 2.5 13.5 7v6.5h-4V10h-3v3.5h-4V7Z",
    pin: "M5.5 2.5h5M6.5 2.5v3.5L4.5 9h7l-2-3V2.5M8 9v4.5",
    activity: "M1.5 8.5h2.75L6 4l4 8 1.75-3.5h2.75",
};
