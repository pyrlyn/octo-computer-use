// SPDX-License-Identifier: Apache-2.0
//! Pure coordinate preparation for a future Windows adapter. No input is sent.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NormalizedPoint {
    pub x: u16,
    pub y: u16,
    pub virtual_desktop: bool,
}

const NORMALIZED_MAX: f64 = 65535.0;

fn normalize_axis(coordinate: i32, origin: i32, extent: i32) -> u16 {
    // Adapted from vercel-labs/agent-desktop's normalize_axis at 5cea3a7.
    // Changed to integer physical-pixel input and a bounded u16 output.
    if extent <= 1 {
        return 0;
    }
    let relative = f64::from(coordinate) - f64::from(origin);
    let scaled = (relative * NORMALIZED_MAX) / f64::from(extent - 1);
    scaled.round().clamp(0.0, NORMALIZED_MAX) as u16
}

impl PixelRect {
    fn contains(self, p: PixelPoint) -> bool {
        // Use widened arithmetic for negative origins and extreme rectangles.
        let dx = i64::from(p.x) - i64::from(self.left);
        let dy = i64::from(p.y) - i64::from(self.top);
        (0..i64::from(self.width)).contains(&dx) && (0..i64::from(self.height)).contains(&dy)
    }
}

/// Map a point only if it belongs to a real output inside the desktop bounds.
/// The caller must still validate target identity, focus and geometry freshness.
pub fn normalize_point(
    point: PixelPoint,
    primary: PixelRect,
    desktop: PixelRect,
    outputs: &[PixelRect],
) -> Option<NormalizedPoint> {
    if !desktop.contains(point) || !outputs.iter().any(|output| output.contains(point)) {
        return None;
    }
    let on_primary = primary.contains(point);
    let rect = if on_primary { primary } else { desktop };
    Some(NormalizedPoint {
        x: normalize_axis(point.x, rect.left, rect.width),
        y: normalize_axis(point.y, rect.top, rect.height),
        virtual_desktop: !on_primary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: PixelRect = PixelRect {
        left: 0,
        top: 0,
        width: 1920,
        height: 1080,
    };
    const LEFT: PixelRect = PixelRect {
        left: -1280,
        top: 200,
        width: 1280,
        height: 720,
    };
    const DESKTOP: PixelRect = PixelRect {
        left: -1280,
        top: 0,
        width: 3200,
        height: 1080,
    };
    const OUTPUTS: [PixelRect; 2] = [PRIMARY, LEFT];

    #[test]
    fn primary_edges() {
        let map = |x, y| normalize_point(PixelPoint { x, y }, PRIMARY, DESKTOP, &OUTPUTS);
        assert_eq!(
            map(0, 0),
            Some(NormalizedPoint {
                x: 0,
                y: 0,
                virtual_desktop: false
            })
        );
        assert_eq!(
            map(1919, 1079),
            Some(NormalizedPoint {
                x: 65535,
                y: 65535,
                virtual_desktop: false
            })
        );
    }

    #[test]
    fn negative_monitor_origin_maps_to_virtual_desktop() {
        let p =
            normalize_point(PixelPoint { x: -1280, y: 200 }, PRIMARY, DESKTOP, &OUTPUTS).unwrap();
        assert_eq!(p.x, 0);
        assert!(p.y > 0 && p.y < u16::MAX);
        assert!(p.virtual_desktop);
    }

    #[test]
    fn refuses_gaps_offscreen_and_no_outputs() {
        for point in [PixelPoint { x: -1, y: 0 }, PixelPoint { x: 1920, y: 0 }] {
            assert!(normalize_point(point, PRIMARY, DESKTOP, &OUTPUTS).is_none());
        }
        assert!(normalize_point(PixelPoint { x: 0, y: 0 }, PRIMARY, DESKTOP, &[]).is_none());
    }

    #[test]
    fn one_pixel_axis() {
        let rect = PixelRect {
            left: i32::MIN,
            top: 17,
            width: 1,
            height: 1,
        };
        let p = normalize_point(PixelPoint { x: i32::MIN, y: 17 }, rect, rect, &[rect]).unwrap();
        assert_eq!((p.x, p.y), (0, 0));
    }
}
