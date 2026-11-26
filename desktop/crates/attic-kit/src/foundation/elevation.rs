//! The two elevation pairs from DESIGN.md, drawn as epaint shadows under a shape.
//!
//! No surface changes colour by elevation. Nothing else in the kit casts a shadow.

use egui::epaint::Shadow;
use egui::{CornerRadius, Painter, Rect};

/// The levels a surface can be lifted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    /// No shadow. All ordinary surfaces use this.
    Level0,
    /// Menus, pop-overs and tooltips.
    Level2,
    /// A lifted row, the FAB and extended FAB, the snackbar and dialogs.
    Level3,
    /// Defined for completeness; no component uses it in this version.
    Level1,
    /// Defined for completeness; no component uses it in this version.
    Level4,
    /// Defined for completeness; no component uses it in this version.
    Level5,
}

/// The shadows of a level, in paint order. Levels 0, 1, 4 and 5 are empty in this version: the
/// design names only levels 2 and 3 as pairs.
pub fn elevation_shadows(level: Elevation) -> &'static [Shadow] {
    const LEVEL_0: &[Shadow] = &[];
    const LEVEL_1: &[Shadow] = &[];
    const LEVEL_2: &[Shadow] = &[
        Shadow {
            offset: [1, 2],
            blur: 2,
            spread: 0,
            color: egui::Color32::from_black_alpha(77),
        },
        Shadow {
            offset: [2, 6],
            blur: 6,
            spread: 2,
            color: egui::Color32::from_black_alpha(38),
        },
    ];
    const LEVEL_3: &[Shadow] = &[
        Shadow {
            offset: [1, 3],
            blur: 3,
            spread: 0,
            color: egui::Color32::from_black_alpha(77),
        },
        Shadow {
            offset: [4, 8],
            blur: 8,
            spread: 3,
            color: egui::Color32::from_black_alpha(38),
        },
    ];
    const LEVEL_4: &[Shadow] = &[];
    const LEVEL_5: &[Shadow] = &[];
    match level {
        Elevation::Level0 => LEVEL_0,
        Elevation::Level1 => LEVEL_1,
        Elevation::Level2 => LEVEL_2,
        Elevation::Level3 => LEVEL_3,
        Elevation::Level4 => LEVEL_4,
        Elevation::Level5 => LEVEL_5,
    }
}

/// Paint a level's shadows under a rounded rectangle.
pub fn paint_elevation(
    painter: &Painter,
    rect: Rect,
    corner_radius: impl Into<CornerRadius>,
    level: Elevation,
) {
    let corner_radius = corner_radius.into();
    for shadow in elevation_shadows(level) {
        painter.add(shadow.as_shape(rect, corner_radius));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_two_and_three_are_the_documented_pairs() {
        let two = elevation_shadows(Elevation::Level2);
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].offset, [1, 2]);
        assert_eq!((two[0].blur, two[0].spread), (2, 0));
        assert_eq!(two[1].offset, [2, 6]);
        assert_eq!((two[1].blur, two[1].spread), (6, 2));
        assert_eq!(two[0].color.a(), 77);
        assert_eq!(two[1].color.a(), 38);
        let three = elevation_shadows(Elevation::Level3);
        assert_eq!(three.len(), 2);
        assert_eq!(three[0].offset, [1, 3]);
        assert_eq!((three[0].blur, three[0].spread), (3, 0));
        assert_eq!(three[1].offset, [4, 8]);
        assert_eq!((three[1].blur, three[1].spread), (8, 3));
        assert!(elevation_shadows(Elevation::Level0).is_empty());
    }
}
