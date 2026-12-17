use super::{
    compat,
    grid::Align,
    icons::{self, LabelSize, Spacing},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    Square,
    Small,
    Medium,
    #[default]
    Round,
    Large,
    Larger,
}

impl Corner {
    pub const ALL: [Corner; 6] = [Corner::Square, Corner::Small, Corner::Medium, Corner::Round, Corner::Large, Corner::Larger];

    pub fn px(self) -> i32 {
        match self {
            Corner::Square => 0,
            Corner::Small => 4,
            Corner::Medium => 6,
            Corner::Round => 8,
            Corner::Large => 12,
            Corner::Larger => 16,
        }
    }

    pub fn label(self, square: &str) -> String {
        if self == Corner::Square { square.to_string() } else { format!("{} px", self.px()) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub color: u32,
    pub alpha: u8,
    pub icon: i32,
    pub tint: Option<u32>,
    pub chameleon: bool,
    pub auto_height: bool,
    pub labels: bool,
    #[serde(deserialize_with = "compat::or_default")]
    pub align: Align,
    #[serde(deserialize_with = "compat::or_default")]
    pub label_size: LabelSize,
    pub label_color: Option<u32>,
    #[serde(deserialize_with = "compat::or_default")]
    pub spacing: Spacing,
    pub browse: bool,
    #[serde(deserialize_with = "compat::or_default")]
    pub title_align: Align,
    #[serde(deserialize_with = "compat::or_default")]
    pub title_size: LabelSize,
    pub bar_color: Option<u32>,
    pub bar_hover: bool,
    pub wallpaper: bool,
    pub thumbs: bool,
    #[serde(deserialize_with = "compat::or_default")]
    pub corner: Corner,
    pub home: bool,
    pub list: bool,
    pub glass: bool,
    pub borderless: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            color: super::theme::DARK,
            alpha: 217,
            icon: icons::DEFAULT,
            tint: None,
            chameleon: false,
            auto_height: true,
            labels: true,
            align: Align::Left,
            label_size: LabelSize::Normal,
            label_color: None,
            spacing: Spacing::Normal,
            browse: true,
            title_align: Align::Center,
            title_size: LabelSize::Normal,
            bar_color: None,
            bar_hover: false,
            wallpaper: false,
            thumbs: true,
            corner: Corner::Round,
            home: false,
            list: false,
            glass: false,
            borderless: false,
        }
    }
}

impl Look {
    pub fn bar(&self) -> u32 {
        self.bar_color.unwrap_or(self.color)
    }

    pub const PERCENTS: [u32; 10] = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
    pub const MIN: u8 = 25;

    pub fn percent(&self) -> u32 {
        (self.alpha as u32 * 100 + 127) / 255
    }

    pub fn label(pct: u32) -> String {
        format!("{pct}%")
    }

    pub fn alpha_for(pct: u32) -> u8 {
        (pct.min(100) * 255 / 100) as u8
    }

    pub(super) fn sanitized(mut self) -> Self {
        self.alpha = self.alpha.max(Self::MIN);
        self.color &= 0xFF_FFFF;
        self.icon = icons::nearest(self.icon);
        self.tint = self.tint.map(|t| t & 0xFF_FFFF);
        self.label_color = self.label_color.map(|t| t & 0xFF_FFFF);
        self.bar_color = self.bar_color.map(|t| t & 0xFF_FFFF);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_steps() {
        assert_eq!((Look::alpha_for(30), Look::alpha_for(100), Look::alpha_for(500)), (76, 255, 255));
        assert_eq!(Look { alpha: Look::alpha_for(70), ..Look::default() }.percent(), 70);
        assert_eq!((Look::alpha_for(10), Look { alpha: Look::MIN, ..Look::default() }.percent()), (Look::MIN, 10));
        assert_eq!(Look::PERCENTS.map(|p| Look { alpha: Look::alpha_for(p), ..Look::default() }.percent()), Look::PERCENTS);
    }

    #[test]
    fn low_opacity_is_kept_as_written() {
        assert_eq!(
            (Look { alpha: 50, ..Look::default() }.sanitized().alpha, Look { alpha: 3, ..Look::default() }.sanitized().alpha),
            (50, 25)
        );
    }

    #[test]
    fn colors_lose_their_alpha_byte_and_labels_read_well() {
        let l =
            Look { label_color: Some(0xFF12_3456), bar_color: Some(0x8001_0203), tint: Some(0xFF00_0001), ..Look::default() }.sanitized();
        assert_eq!((l.label_color, l.bar_color, l.tint), (Some(0x12_3456), Some(0x01_0203), Some(1)));
        assert_eq!(Look::label(50), "50%");
    }

    #[test]
    fn corners_default_to_the_old_radius_and_survive_unknown_values() {
        assert_eq!(Corner::ALL.map(Corner::px), [0, 4, 6, 8, 12, 16]);
        assert_eq!(Look::default().corner.px(), 8);
        assert_eq!((Corner::Square.label("Square"), Corner::Medium.label("Square")), ("Square".into(), "6 px".into()));
        let l: Look = serde_json::from_str(r#"{"corner": "Pill"}"#).unwrap();
        assert_eq!(l.corner, Corner::Round);
        let l: Look = serde_json::from_str(r#"{"corner": "Square"}"#).unwrap();
        assert_eq!(l.corner, Corner::Square);
    }
}
